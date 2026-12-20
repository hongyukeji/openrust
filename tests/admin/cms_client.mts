import { client, header } from './session.mts'

declare const process: {argv: string[]}
const path = {record: Number(process.argv[2])}
const params = {header, path}
const read = async () => (await client.GET('/cms-models/{record}', {params: {path}})).data?.data
const model = await read()
if (!model || model.handle !== 'news' || model.revision !== 1 ||
    model.attributes?.map(f => f.kind).join(',') !== 'text,integer,datetime') {
    throw Error('无法按顺序读取网页创建的模型')
}
const [title, weight, starts] = model.attributes
if (!title.id || !weight.id || !starts.id || title.handle !== 'title' ||
    weight.handle !== 'weight' || starts.handle !== 'starts') throw Error('字段标识不一致')
const versions = {[path.record]: model.revision}
const patch = '/cms-models/{record}'
const lost = await client.PATCH(patch, {params, body: {versions, title: 'Invalid', attributes: []}})
if (lost.response.status !== 422 || !lost.error?.errors?.attributes?.[0]) throw Error('误删字段未被拒绝')
const illegal = await client.PATCH(patch, {params, body: {versions, attributes: [
    {id:title.id, handle:'title', kind:'integer', label:'Title'},
    {id:weight.id, handle:'weight', kind:'integer', label:'Weight'},
    {id:starts.id, handle:'starts', kind:'datetime', label:'Start date'},
]}})
if (illegal.response.status !== 422 || !illegal.error?.errors?.['attributes.0.kind']?.[0])
    throw Error('改型错误没有定位到字段')
const saved = await client.PATCH(patch, {params, body: {versions, title:'Newsroom', attributes: [
    {id:starts.id, handle:'starts', kind:'datetime', label:'Start date'},
    {id:title.id, handle:'title', kind:'text', label:'Headline'},
    {id:weight.id, handle:'weight', kind:'integer', label:'Weight'},
    {handle:'source', kind:'text', label:'Source'},
]}})
if (saved.response.status !== 200) throw Error('原位排序失败')
const stale = await client.PATCH(patch, {params, body: {versions, title:'Old copy'}})
if (stale.response.status !== 409) throw Error('旧版本覆盖了新顺序')
const updated = await read()
if (updated?.revision !== 2 || updated.title !== 'Newsroom' || updated.attributes?.length !== 4 ||
    updated.attributes[0].id !== starts.id || updated.attributes[1].id !== title.id ||
    updated.attributes[2].id !== weight.id || updated.attributes[3].handle !== 'source')
    throw Error('模型版本或字段身份不一致')
console.log('CMS model field order and concurrent edit protection PASS')
