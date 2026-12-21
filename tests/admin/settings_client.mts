// 从实际会话契约生成类型，验证整组快照、过期修改及单项恢复。
import {client,header} from './session.mts'

const path='/settings/website'
const catalog=(await client.GET('/settings')).data?.data
if (!catalog?.some(row=>row.group==='website'&&row.editable) ||
    !catalog.some(row=>row.group==='ui_uploads'&&row.switches?.includes('pdf'))) throw Error('未发现站点设置或可编辑开关')
const current=async()=>{
    const detail=(await client.GET(path)).data?.data
    if (!detail || !detail.resettable || detail.parameters.name.locked) throw Error('缺少可编辑的站点资料')
    return detail
}
const start=await current()
const save=async(name:string)=>client.PATCH(path,{params:{header},body:{
    original:start.values, revision:start.revision, values:{name}
}})
if ((await save('')).response.status!==422) throw Error('空站点名通过了校验')
if ((await save('Site via client')).response.status!==204) throw Error('站点更新失败')
const edited=await current()
if (edited.values.name!=='Site via client' || !edited.parameters.name.overridden ||
    edited.revision===start.revision || edited.values.locale!==start.values.locale) throw Error('更新未正确保存')
if ((await save('Stale')).response.status!==409) throw Error('过期修改未被拒绝')
const reset=await client.POST('/settings/website/reset/{parameter}',{
    params:{header,path:{parameter:'name'}}, body:{original:edited.values,revision:edited.revision},
})
const end=await current()
if(reset.response.status!==204 || end.values.name!==start.values.name || end.parameters.name.overridden)
    throw Error('单项恢复失败')
const history=(await client.GET('/audit',{params:{query:{event:'admin.api.settings.website.update'}}})).data?.data
if (!history?.items.some(row=>row.status===204)) throw Error('缺少站点更新审计')
const system=(await client.GET('/dashboard/system')).data?.data
if (system?.health.database.status!=='ok'||system.health.database.ms<0||!system.framework)
    throw Error('未取得实际数据库检查结果')
console.log('Website revision, validation, reset, audit and service health PASS')
