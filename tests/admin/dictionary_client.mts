// 对同一字典轮换修订号。另一进程复核停用后的表单，防止误用固定选项。
import {client,header} from './session.mts'

const root = '/dashboard/dictionaries'
const item = '/dashboard/dictionaries/{record}'
const params = (record:number) => ({header,path:{record}})
const remove = (record:number,revision:number) => client.DELETE(item,{params:params(record),body:{revision}})
const entry = {value:'web',label:'网页',enabled:true}
const draft = {code:'channels',label:'渠道',enabled:true}
const post = (entries:typeof entry[]) => client.POST(root,{params:{header},body:{...draft,entries}})
if ((await post([entry,entry])).response.status!==422) throw Error('重复键未被拒绝')
const created = (await post([entry])).data?.data
if (!created || created.revision!==1 || (await post([])).response.status!==409 ||
    (await remove(created.id,1)).response.status!==409) throw Error('字典创建或非空保护失败')
const clear = () => client.PUT(item,{params:params(created.id),body:{...draft,revision:1,entries:[]}})
if ((await clear()).data?.data.revision!==2 || (await clear()).response.status!==409 ||
    (await remove(created.id,1)).response.status!==409 || (await remove(created.id,2)).response.status!==204)
    throw Error('字典修订冲突或清空删除失败')

const code = 'forum_kind'
const form = {code,label:'主题类型',enabled:true}
const saved = (await client.POST(root,{params:{header},body:form})).data?.data
const list = (await client.GET(root)).data?.data
const bound = list?.bindings[code]
const row = list?.items.find(d=>d.code===code)
if (!saved || !row || row.id!==saved.id || bound?.references.join(',')!=='forum-topics.kind' ||
    bound.options?.map(([v])=>v).join(',')!=='question,discussion' ||
    row.entries.map(e=>e.value).join(',')!=='question,discussion') throw Error('固定字典绑定缺失')
const update = (entries:typeof row.entries) => client.PUT(item,{params:params(saved.id),body:{...form,entries,revision:1}})
if ((await update(row.entries.slice(1))).response.status!==422 ||
    (await remove(row.id,1)).response.status!==409) throw Error('允许破坏固定选项')
const changed = row.entries.reverse()
changed[0].en = 'Community'
changed[1].enabled = false
changed[1].hant = '問答'
changed[1].color = '#006688'
if ((await update(changed)).data?.data.revision!==2) throw Error('重排失败')
console.log('Typed dictionary bindings, order, revisions and delete PASS')
