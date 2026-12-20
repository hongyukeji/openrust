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
const members = '/roles/members'
const lookup = (login:string) => client.POST('/roles/members/lookup',{params:{header},body:{login}})
const unassigned = async () => {
    const list = await client.GET(members,{params:{query:{status:'unassigned',search:'Peer',page:1,per_page:10}}})
    const row = list.data?.data.items[0]
    if (list.data?.meta.total!==1 || row?.id!==peer?.id || row?.status!=='unassigned' || 'email' in row ||
        row.role_ids.length || (await lookup('peer@example.test')).data?.meta.total!==0) throw Error('未授权账户暴露登录标识')
}
await unassigned()
async function verifyGroups(user:number) {
    const groups = '/roles/groups'
    const item = '/roles/groups/{record}'
    const membership = '/roles/groups/{record}/members'
    const transfer = '/roles/groups/{record}/transfer/{destination}'
    const group = {name:'Review',code:'review_team',enabled:true}
    const create = (body:typeof group) => client.POST(groups,{params:{header},body})
    const record = (await create(group)).data?.data.id
    const destination = (await create({...group,name:'Target',code:'target'})).data?.data.id
    if (!record || !destination || (await create(group)).response.status!==409) throw Error('分组创建或去重失败')
    const path = {record}
    const params = {header,path}
    const edit = {params,body:{...group,name:'Edited',original:group}}
    if ((await client.PUT(item,edit)).data?.data.id!==record || (await client.PUT(item,edit)).response.status!==409)
        throw Error('分组过期快照未被拒绝')
    const options = (await client.GET(groups,{params:{query:{search:'review_team',enabled:'1'}}})).data
    if (!options || options.meta || options.data.length!==1 || options.data[0].name!=='Edited') throw Error('分组选项列表错误')
    const candidates = await client.GET('/roles/groups/{record}/candidates',{params:{path,query:{search:'Peer'}}})
    if (candidates.data?.meta.total!==1 || candidates.data.data[0].id!==user) throw Error('候选人错误')
    const select = (record:number) => ({params:{header,path:{record}},body:{ids:[user]}})
    const source = select(record)
    const target = select(destination)
    const move = () => client.POST(transfer,{params:{header,path:{record,destination}},body:source.body})
    const count = async (record:number) => {
        const page = (await client.GET(membership,{params:{path:{record},query:{page:1,per_page:1}}})).data
        if (!page || (page.meta.total && page.data[0]?.id!==user)) throw Error('成员列表错误')
        return page.meta.total
    }
    if ((await client.PUT(membership,source)).response.status!==204 ||
        (await client.DELETE(item,{params})).response.status!==409) throw Error('非空分组可删除')
    await unassigned()
    if ((await client.PUT(membership,target)).response.status!==204 || (await move()).response.status!==409 ||
        await count(record)!==1 || await count(destination)!==1) throw Error('冲突转移改变了成员归属')
    if ((await client.DELETE(membership,target)).response.status!==204 || (await move()).response.status!==204 ||
        await count(record)!==0 || await count(destination)!==1) throw Error('转移后成员归属错误')
    const page = (await client.GET(groups,{params:{query:{member_id:user,page:1,per_page:1}}})).data
    if (page?.meta?.total!==1 || page.data[0]?.id!==destination || page.data[0].members!==1) throw Error('成员筛选或统计错误')
    if ((await client.DELETE(membership,target)).response.status!==204 ||
        (await client.DELETE(item,{params})).response.status!==204 ||
        (await client.DELETE(item,{params:target.params})).response.status!==204) throw Error('移出或删除分组失败')
    console.log('Typed groups, snapshots, membership isolation and transfer PASS')
}
await verifyGroups(peer.id)
const target={params:{header,path:{role,user:peer.id}}}
for(let i=0;i<2;i++){
    if((await client.PUT('/roles/{role}/users/{user}',target)).response.status!==204) throw Error('授权失败')
}
const granted = (await lookup('peer@example.test')).data
if (granted?.meta.total!==1 || granted.data.items[0]?.email!=='peer@example.test' ||
    !granted.data.initial_roles.includes(role)) throw Error('已授权账户缺少可维护的标识')
const suspend = '/roles/members/{user}/suspension'
const selected = {params:{header,path:{user:peer.id}}}
if ((await client.PUT(suspend,selected)).response.status!==204) throw Error('停用失败')
const paused=await client.GET(members,{params:{query:{status:'suspended',role}}})
if (paused.data?.data.items[0]?.id!==peer.id || !paused.data.data.items[0].suspended) throw Error('停用状态未更新')
if ((await client.DELETE(suspend,selected)).response.status!==204) throw Error('恢复失败')
const batch = '/roles/members/suspensions'
const group = {params:{header},body:{ids:[peer.id]}}
if ((await client.PUT(batch,{...group,body:{ids:[peer.id,1]}})).response.status!==403) throw Error('未拒绝批量停用自己')
if ((await lookup('peer@example.test')).data?.data.items[0]?.suspended!==false) throw Error('失败批次修改了部分成员')
if ((await client.PUT(batch,group)).response.status!==204 || (await client.DELETE(batch,group)).response.status!==204)
    throw Error('批量停用或恢复失败')
const exported = await client.POST('/roles/members/export',{...group,parseAs:'arrayBuffer'})
if (!exported.data || new DataView(exported.data).getUint16(0)!==0x504b) throw Error('未收到 XLSX 文件')
const users=await client.GET('/roles/{role}/users',{params:{path}})
if (users.data?.meta.total!==1 || users.data.data[0]?.id!==peer.id) throw Error('重复授权或成员不符')
if ((await client.DELETE('/roles/{role}',{params})).response.status!==409) throw Error('仍有成员的角色不应被删除')
if ((await client.DELETE('/roles/{role}/users/{user}',target)).response.status!==204) throw Error('撤权失败')
console.log('Typed permission sync, stale rejection, candidates, idempotent grants and revocation PASS')
await unassigned()
const create = {params:{header},body:{role_id:role,name:'Temporary',email:'added@example.test',
    password:'admin-session-fixture',password_confirmation:'admin-session-fixture'}}
const created = await client.POST(members,create)
if (!created.data?.data.id || (await client.POST(members,create)).response.status!==409)
    throw Error('创建成员或防重复错误')
const rename = await client.PATCH('/roles/members/{user}',{
    params:{header,path:{user:created.data.data.id}},body:{name:'Added'},
})
if (rename.response.status!==204 || (await lookup('added@example.test')).data?.data.items[0]?.name!=='Added')
    throw Error('修改成员后精确查找失败')
console.log('Typed member visibility, suspension, XLSX, creation and update PASS')
