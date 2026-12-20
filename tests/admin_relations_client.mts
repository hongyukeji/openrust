// 仅连接本地隔离站点，用 Artisan 导出的契约完成编辑，不读取界面 Schema。
import createClient from 'openapi-fetch'
import type { paths } from './schema.js'

const baseUrl = 'http://localhost:' + '18754' + '/api/admin/v1'
const guest = await fetch(baseUrl + '/session')
const session = await guest.json()
const login = await fetch(baseUrl + '/login', {
    method: 'POST',
    headers: {
        'Content-Type': 'application/json', Accept: 'application/json',
        Cookie: guest.headers.getSetCookie().map(c => c.split(';')[0]).join('; '),
        'X-CSRF-TOKEN': session.data.csrf_token,
    },
    body: JSON.stringify({email: 'admin@example.test', password: 'admin-session-fixture'}),
})
if (!login.ok) throw Error('登录失败')
const header = {'X-CSRF-TOKEN': (await login.json()).data.csrf_token as string}
const client = createClient<paths>({baseUrl, headers: {
    Accept: 'application/json', Cookie: login.headers.getSetCookie().map(c => c.split(';')[0]).join('; '),
}})
const tag=await client.POST('/blog-tags',{params:{header},body:{name:'Manuals'}})
const topic=await client.POST('/blog-categories',{params:{header},body:{name:'Reviews'}})
const roots=await client.GET('/blog-articles/options/category_id',{params:{query:{parent:0}}})
if(roots.data?.data.find(row=>row.id===topic.data?.data.id)?.has_children!==false) throw Error('分类层级不一致')
const tags=await client.GET('/blog-articles/options/tag_ids',{params:{query:{search:'Manuals'}}})
const choice=tags.data?.data[0]
if(!topic.data||!tag.data||!choice||choice.id!==tag.data.data.id) throw Error('候选列表不一致')
const invalid=await client.POST('/blog-articles',{params:{header},body:{
    title:'Invalid',content:'Body',references:[{title:'Unsafe',kind:'web',url:'javascript:alert(1)'}],
}})
if(invalid.response.status!==422) throw Error('网址校验未生效')
// 可选的两个编号来自另一个进程内的浏览器创建操作。
declare const process: {argv: string[]}
if(process.argv.length>2) {
    const [article,forum]=process.argv.slice(2).map(Number)
    const path={record:article}
    const before=(await client.GET('/blog-articles/{record}',{params:{path}})).data?.data
    const source=before?.references?.[1]
    if(!before||before.author!=='Fixture'||before.title!=='Published by peer'||!source||source.title!=='Handbook')throw Error('独立进程未读到页面创建的记录')
    const params={header,path}
    const changes={
        versions:{[article]:before.revision},title:'Remote article',category_id:topic.data.data.id,
        tag_ids:[choice.id],references:[{id:source.id,title:'Remote handbook',kind:'book' as const}],
    }
    const updated=await client.PATCH('/blog-articles/{record}',{params,body:changes})
    if(!updated.response.ok)throw Error('关联整单提交失败')
    const stale=await client.PATCH('/blog-articles/{record}',{params,body:{...changes,title:'Stale',tag_ids:[],references:[]}})
    if(stale.response.status!==409)throw Error('旧版本未被拒绝')
    const after=(await client.GET('/blog-articles/{record}',{params:{path}})).data?.data
    if(after?.references?.length!==1||after.references[0].id!==source.id||after.revision!==before.revision+1)
        throw Error('子表身份或版本不一致')
    const record={record:forum}
    const original=(await client.GET('/forum-topics/{record}',{params:{path:record}})).data?.data
    if(!original||original.author!=='Fixture'||original.title!=='Responsive topic'||original.kind!=='discussion')throw Error('论坛主题读取失败')
    const changed=await client.PATCH('/forum-topics/{record}',{params:{header,path:record},body:{
        versions:{[forum]:original.revision},title:'Remote topic',kind:'question',content:'Reply from external editor',
    }})
    if(!changed.response.ok)throw Error('论坛主题更新失败')
    console.log('UI records edited over independent API and stale write rejected PASS')
}
const hidden=await client.POST('/blog-articles',{params:{header},body:{
    title:'Invalid',content:'Body',references:[{title:'Book',kind:'book',url:'https://example.test/'}],
}})
if(hidden.response.status!==422)throw Error('非网页来源不应保留网址')
const result = await client.POST('/blog-articles', {params:{header}, body:{
    category_id:topic.data.data.id,tag_ids:[choice.id],title:'Typed client',summary:'Overview', content:'Draft', references:[{title:'Guide',kind:'book'}],
}})
if (!result.data) throw Error('创建失败')
const path = {record:result.data.data.id}
const lookup=await client.GET('/blog-articles/options/tag_ids',{params:{query:{id:choice.id,filter:1}}})
if(lookup.data?.data[0]?.label!=='Manuals')throw Error('未能恢复已选标签')
const exact=await client.GET('/blog-articles',{params:{query:{search:'Typed','related[category_id]':topic.data.data.id,'related[tag_ids]':choice.id,'match[title]':'client','match[summary]':'over','min[id]':path.record,'max[id]':path.record}}})
if(exact.data?.data.length!==1 || exact.data.data[0].id!==path.record) throw Error('范围与关键词筛选不一致')
const either=await client.GET('/blog-articles',{params:{query:{'match[title]':'not in title','match[summary]':'over',match_mode:'any','min[id]':path.record,'max[id]':path.record}}})
if(either.data?.data.length!==1||either.data.data[0].id!==path.record) throw Error('逐列关键词并集不一致')
const other=await client.GET('/blog-articles',{params:{query:{'match[title]':'Overview'}}})
if(other.data?.data.some(row=>row.id===path.record) !== false)throw Error('指定标题列不应匹配摘要')
const params = {header,path}
const detail = await client.GET('/blog-articles/{record}',{params:{path}})
if(detail.data?.related?.tag_ids?.[0].label!=='Manuals'||detail.data.data.category_id!==topic.data.data.id) throw Error('详情缺少关联')
const history=await client.GET('/blog-articles/{record}',{params:{path,query:{blocks:1}}})
if(history.data?.blocks?.[0]?.type!=='timeline'||history.data.blocks[0].items?.[0]?.[0]!=='#1')throw Error('缺少文章的初始版本')
const reference = detail.data?.data.references?.[0]
if (!reference?.id || reference.title!=='Guide') throw Error('读取子项失败')
const updated = await client.PATCH('/blog-articles/{record}',{params,body:{
    versions:{[path.record]:1}, tag_ids:[],category_id:null,references:[{id:reference.id,title:'Manual',kind:'book'}],
}})
if (!updated.response.ok) throw Error('更新失败')
const saved = await client.GET('/blog-articles/{record}',{params:{path}})
if (saved.data?.data.references?.[0].title!=='Manual' || saved.data.data.revision!==2) throw Error('读取更新失败')
if(saved.data?.data.tag_ids?.length!==0||saved.data.data.category_id!==null) throw Error('未解除关联')
const detached=await client.GET('/blog-articles',{params:{query:{'related[tag_ids]':choice.id}}})
// 双进程夹具中，浏览器创建的文章仍引用同一个标签。
const remaining=detached.data?.data.map(row=>row.id)
const expected=process.argv.length>2?[Number(process.argv[2])]:[]
if(!remaining||remaining.length!==expected.length||remaining.some((id,i)=>id!==expected[i]))
    throw Error('解绑后关联筛选未准确保留其他文章')
const deleted = await client.DELETE('/blog-articles/{record}',{params,body:{versions:{[path.record]:2}}})
if (!deleted.response.ok) throw Error('删除失败')
const trash=await client.GET('/blog-articles/trash',{params:{query:{search:'Typed client','match[title]':'Typed'}}})
if(trash.data?.data[0]?.revision!==3)throw Error('回收站版本不一致')
const restored=await client.POST('/blog-articles/{record}/restore',{params,body:{versions:{[path.record]:3}}})
if(!restored.response.ok)throw Error('恢复失败')
const read=await client.GET('/blog-articles/{record}',{params:{path}})
if(read.data?.data.references?.[0].title!=='Manual'||read.data.data.revision!==4)throw Error('恢复丢失子项')
const again=await client.DELETE('/blog-articles/{record}',{params,body:{versions:{[path.record]:4}}})
if(!again.response.ok)throw Error('再次移入回收站失败')
const purged=await client.DELETE('/blog-articles/{record}/force',{params,body:{versions:{[path.record]:5}}})
if(!purged.response.ok)throw Error('永久删除失败')
console.log('Admin typed relation and trash client PASS')
