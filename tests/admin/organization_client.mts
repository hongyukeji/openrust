// 不借用界面状态，以组织、部门和岗位主键区分同名节点。
import {client,header} from './session.mts'

const root = '/organization'
const index = async (user?:number) => (await client.GET(root,{params:{query:{user}}})).data?.data
const first = (await index())?.companies.find(row=>row.is_default)
const person = (await client.GET('/organization/users',{params:{query:{search:'Peer'}}})).data?.data[0]
if (!first || !person || person.name!=='Peer') throw Error('缺省组织或候选账号缺失')
const user = person.id
type Kind = 'companies'|'departments'|'positions'
const node = '/organization/{kind}/{record}'
const create = async (kind:Kind,name:string,fields:{organization_id?:number,department_id?:number,parent_id?:number}={}) => {
    const response = await client.POST('/organization/{kind}',{params:{path:{kind},header},body:{name,...fields}})
    if (!response.data?.data.id) throw Error('节点创建失败 '+kind)
    return response.data.data.id
}
const company = await create('companies','News')
const choose = (record:number,original:number) => client.PUT('/organization/companies/{record}/default',{
    params:{header,path:{record}},body:{original},
})
if ((await choose(company,first.id)).response.status!==204 || (await choose(company,first.id)).response.status!==409)
    throw Error('默认组织过期写入未被拒绝')
const department = await create('departments','Desk')
const other = await create('departments','Desk',{organization_id:first.id})
if ((await choose(first.id,company)).response.status!==204) throw Error('无法恢复默认组织')
const params = (kind:Kind,record:number)=>({header,path:{kind,record}})
const edit = await client.PUT(node,{params:params('departments',department),body:{name:'Desk',sort_order:31}})
if (edit.data?.data.id!==department) throw Error('部门调整失败')
const remove = (kind:Kind,record:number)=>client.DELETE(node,{params:params(kind,record)})
const branch = await create('departments','Branch',{organization_id:company,parent_id:department})
const duplicate = await client.POST('/organization/{kind}',{params:{header,path:{kind:'departments'}},
    body:{name:'Branch',organization_id:company,parent_id:department}})
if (duplicate.response.status!==409) throw Error('同一父节点下重复部门未被拒绝')
for(const parent_id of [department,branch]) {
    const cycle = await client.PUT(node,{params:params('departments',department),body:{name:'Desk',parent_id}})
    if(cycle.response.status!==422) throw Error('未拒绝部门自指或循环')
}
if((await remove('companies',company)).response.status!==409 ||
    (await remove('departments',department)).response.status!==409) throw Error('允许删除有下级的节点')
const position = await create('positions','Writer',{department_id:department})
const otherPosition = await create('positions','Writer',{department_id:other})
const next = await create('positions','Editor',{department_id:department})
const set = (enabled:boolean)=>client.PUT('/organization/{kind}/{record}/status',{
    params:params('positions',position),body:{enabled},
})
const link = '/organization/members/{user}/{department}/{position}'
const job = (position:number)=>({params:{header,path:{user,department,position}}})
if ((await client.PUT(link,job(otherPosition))).response.status!==422 ||
    (await index(user))?.assignments.length!==0) throw Error('其他部门同名岗位错误写入任职')
if ((await set(false)).response.status!==204 || (await client.PUT(link,job(position))).response.status!==409 ||
    (await set(true)).response.status!==204 || (await client.PUT(link,job(position))).response.status!==204 ||
    (await client.PUT(link,job(next))).response.status!==204) throw Error('启停或兼任校验错误')
if ((await choose(company,first.id)).response.status!==204 ||
    (await index(user))?.assignments.length!==2 ||
    (await choose(first.id,company)).response.status!==204) throw Error('切换默认组织后任职丢失')
const primary = () => client.PUT('/organization/users/{user}/primary',{
    params:{header,path:{user}},body:{original:null,primary:{department,position}},
})
if ((await primary()).response.status!==204 || (await primary()).response.status!==409)
    throw Error('主岗更新未防止过期写入')
const leader = async (assign:boolean) => {
    const body = assign?{leader_id:user,original:0}:{leader_id:0,original:user}
    for(const [route,record] of [['/organization/companies/{record}/leader',company],
        ['/organization/departments/{record}/leader',department]] as const){
        if ((await client.PUT(route,{params:{header,path:{record}},body})).response.status!==204)
            throw Error('负责人设置失败')
    }
}
await leader(true)
const snapshot = await index(user)
const desk = snapshot?.departments.find(row=>row.id===department)
if (!desk || desk.leader_name!=='Peer' || desk.members!==1 || desk.sort_order!==31 ||
    desk.organization_id!==company || snapshot?.assignments.length!==2) throw Error('兼岗去重或负责人展示错误')
const roster = await client.GET('/organization/{kind}/{record}/members',{
    params:{path:{kind:'companies',record:company},query:{page:1,per_page:10}},
})
if (roster.data?.meta.total!==1 || roster.data.data[0].id!==user) throw Error('名册重复或遗漏')
const search = (id:number)=>client.GET('/organization/users',{
    params:{query:{assignment:'departments:'+id,with_assignments:'1'}},
})
if ((await search(other)).data?.meta.total!==0 ||
    (await search(department)).data?.data[0]?.assignments?.length!==2) throw Error('同名部门范围混淆')
if ((await client.DELETE(link,job(next))).response.status!==204 ||
    (await client.DELETE(link,job(position))).response.status!==409) throw Error('负责人任职保护失效')
const move = () => client.PATCH(link,{...job(position),body:{organization:company,department,position:next}})
if ((await move()).response.status!==204 || (await move()).response.status!==409 ||
    (await index(user))?.assignments[0]?.position!==next) throw Error('调岗丢失或重复执行')
await leader(false)
if ((await client.DELETE(link,job(next))).response.status!==204) throw Error('解除任职失败')
for (const [kind,id] of [['positions',otherPosition],['departments',branch],['positions',position],['positions',next],['departments',department],
    ['departments',other],['companies',company]] as const) {
    if ((await remove(kind,id)).response.status!==204) throw Error('节点清理失败 '+kind)
}
console.log('Typed organization hierarchy, leaders, primary job and transfer PASS')
