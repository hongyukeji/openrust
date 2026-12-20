// 两个实际进程共用隔离数据库。在另一进程写入下线能力后重新获取清理预览。
import {client,header} from './session.mts'
const directory = (await client.GET('/permissions')).data?.data
const preview = directory?.stale.find(item => item.name === 'Review desk')
if (!preview || preview.inactive.join(',') !== 'old.review') throw Error('失效权限预览不符')
const {role,...body} = preview
const path = {role}
const params = {path, header}
const sync = '/roles/{role}/permissions/sync'
const stale = await client.POST(sync, {params,body:{...body, original:body.inactive}})
if (stale.response.status !== 409) throw Error('不完整快照未被拒绝')
const cleaned = await client.POST(sync,{params,body})
if (cleaned.data?.data.removed !== 1) throw Error('只应移除一个失效权限')
if ((await client.POST(sync,{params,body})).response.status !== 409) throw Error('失效快照被复用')
const filtered = await client.GET('/roles',{params:{query:{kind:'custom',search:'Review desk'}}})
if (filtered.data?.data.length!==1 || filtered.data.data[0].id!==role || !filtered.data.data[0].editable) throw Error('未恢复自定义角色编辑')
const assignable = await client.GET('/assignable-roles')
if (!assignable.data?.data.some(row=>row.id===role)) throw Error('角色未恢复可分配')
const candidates = await client.GET('/roles/{role}/candidates',{params:{path,query:{search:'Peer',page:1,per_page:10}}})
const peer = candidates.data?.data[0]
if (!peer || peer.name !== 'Peer' || candidates.data?.meta.total!==1) throw Error('候选成员不符')
const target={params:{header,path:{role,user:peer.id}}}
for(let i=0;i<2;i++){
    if((await client.PUT('/roles/{role}/users/{user}',target)).response.status!==204) throw Error('授权失败')
}
const users=await client.GET('/roles/{role}/users',{params:{path}})
if (users.data?.meta.total!==1 || users.data.data[0]?.id!==peer.id) throw Error('重复授权或成员不符')
if ((await client.DELETE('/roles/{role}',{params})).response.status!==409) throw Error('仍有成员的角色不应被删除')
if ((await client.DELETE('/roles/{role}/users/{user}',target)).response.status!==204) throw Error('撤权失败')
console.log('Typed permission sync, stale rejection, candidates, idempotent grants and revocation PASS')
