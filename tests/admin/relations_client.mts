import {client,header} from './session.mts'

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
const fieldMessages: string[] | undefined = invalid.error?.errors?.['references.0.url']
if (invalid.response.status !== 422 || invalid.error?.success !== false ||
    invalid.error.code !== 'validation_failed' || !invalid.error.message || !fieldMessages?.[0])
    throw Error('未返回具体子项的网址校验错误')
const missing = await client.GET('/blog-articles/{record}',{params:{path:{record:10001}}})
if (missing.response.status !== 404 || missing.error?.code !== 'not_found' || !missing.error.message)
    throw Error('缺失记录错误契约不一致')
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
// 通过变量传递额外属性，检验服务端同样拒绝未声明的写入。
const forged = { title:'Forged owner', content:'Draft', author_id:2 }
const deniedCreate = await client.POST('/blog-articles',{params:{header},body:forged})
if (deniedCreate.response.status!==422 || !deniedCreate.error?.code || deniedCreate.error.success!==false)
    throw Error('创建时未拒绝指定文章所有者')
for (const extra of [{author_id:2},{author:'Someone'},{id:path.record+1},{unexpected:'value'}]) {
    const body = {versions:{[path.record]:1}, title:'Invalid update', ...extra}
    const deniedWrite = await client.PATCH('/blog-articles/{record}',{params:{path,header},body})
    if (deniedWrite.response.status!==422 || !deniedWrite.error?.message || deniedWrite.error.success!==false)
        throw Error('更新时未拒绝只读或未声明字段 '+JSON.stringify(extra))
}
const articleDetail=(await client.GET('/blog-articles/{record}',{params:{path}})).data?.data
if (!articleDetail || articleDetail.revision!==1 || articleDetail.title!=='Typed client' ||
    !articleDetail.author || articleDetail.content!=='Draft' || 'author_id' in articleDetail)
    throw Error('文章详情泄露内部字段或拒绝写入后原文发生变化')
const secondArticle=await client.POST('/blog-articles',{params:{header},body:{title:'Typed second',content:'Body'}})
if (!secondArticle.data) throw Error('分页样本创建失败')
for (const [page, expectedId] of [[1,secondArticle.data.data.id],[2,path.record]]) {
    const listing=await client.GET('/blog-articles',{params:{query:{
        'min[id]':path.record, search:'Typed', sort:'-title', page, per_page:1,
    }}})
    const row=listing.data?.data[0]
    if (!row || listing.data?.meta.total!==2 || listing.data.data.length!==1 || row.id!==expectedId ||
        'content' in row || 'author_id' in row || row.author!==articleDetail.author)
        throw Error('文章列表字段、排序或分页错误')
}
// 生成的类型已限定排序列，模拟收到未通过客户端类型检查的查询字符串。
for (const query of ['sort=author_id','sort=summary','page=0','per_page=0']) {
    const invalidPage=await client.GET('/blog-articles',{params:{query:{}},querySerializer:()=>query})
    if (invalidPage.response.status!==422 || !invalidPage.error?.code ||
        invalidPage.error.success!==false || !invalidPage.error.message)
        throw Error('列表非法参数错误契约不一致 '+JSON.stringify(query))
}
console.log('Article field permissions, paging, sorting and invalid parameters PASS')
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
    versions:{[path.record]:1}, summary:'Updated',tag_ids:[],category_id:null,references:[{id:reference.id,title:'Manual',kind:'book'}],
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
if (!deleted.response.ok || (await client.GET('/blog-articles/{record}',{params:{path}})).response.status!==404) throw Error('删除失败')
const trash=await client.GET('/blog-articles/trash',{params:{query:{search:'Typed client','match[title]':'Typed'}}})
if(trash.data?.data[0]?.revision!==3||trash.data.data[0].id!==path.record)throw Error('回收站版本不一致')
const restored=await client.POST('/blog-articles/{record}/restore',{params,body:{versions:{[path.record]:3}}})
if(!restored.response.ok)throw Error('恢复失败')
const read=await client.GET('/blog-articles/{record}',{params:{path}})
if(read.data?.data.references?.[0].title!=='Manual'||read.data.data.references[0].id!==reference.id||read.data.data.revision!==4)throw Error('恢复丢失子项')
if(read.data.data.summary!=='Updated')throw Error('更新后的摘要未保留')
const restoreDraft=(revision:number,source:number)=>client.POST('/blog-articles/{record}/actions/restore',{
    params,body:{versions:{[path.record]:revision},source_revision:source},
})
if((await restoreDraft(4,4)).response.status!==422)throw Error('不能用当前版本还原自身')
const action=await restoreDraft(4,1)
if(action.response.status!==200)throw Error('独立客户端还原草稿失败')
if((await restoreDraft(4,1)).response.status!==409)throw Error('动作重复提交未报告版本冲突')
const revised=(await client.GET('/blog-articles/{record}',{params:{path}})).data?.data
if(revised?.revision!==5||revised.summary!=='Overview'||revised.category_id!==null||
    revised.tag_ids?.length!==0||revised.references?.length!==1||
    revised.references[0].id!==reference.id||revised.references[0].title!=='Manual')
    throw Error('还原草稿必须只恢复正文并保留现有关联')
console.log('Admin typed single record action, version conflict and preserved relations PASS')
const again=await client.DELETE('/blog-articles/{record}',{params,body:{versions:{[path.record]:5}}})
if(!again.response.ok)throw Error('再次移入回收站失败')
const purged=await client.DELETE('/blog-articles/{record}/force',{params,body:{versions:{[path.record]:6}}})
if(!purged.response.ok)throw Error('永久删除失败')
console.log('Admin typed relation and trash client PASS')

async function verifyBulkTrash() {
    const ids:number[]=[]
    for(const title of ['Backup A','Backup B']){
        const r=await client.POST('/blog-articles',{params:{header},body:{title,content:'Draft'}})
        if(!r.data?.data.id)throw Error('批量删除夹具创建失败')
        ids.push(r.data.data.id)
    }
    const move=(last:number)=>client.POST('/blog-articles/bulk/delete',{params:{header},
        body:{ids,versions:{[ids[0]]:1,[ids[1]]:last}}})
    if((await move(2)).response.status!==409)throw Error('未拒绝旧版本')
    const moved=await move(1)
    if(moved.data?.data.ids.join(',')!==ids.join(','))throw Error('批量删除未完整回滚或回执不符')
    for(const record of ids){
        const r=await client.DELETE('/blog-articles/{record}/force',{params:{header,path:{record}},body:{versions:{[record]:2}}})
        if(!r.response.ok)throw Error('批量移入回收站后的版本不符')
    }
    console.log('Typed bulk trash, rollback and versioned purge PASS')
}
await verifyBulkTrash()

// 按生成的 multipart 类型传文件名，序列化时附带对应的文件内容。
const policy = (await client.GET('/media/policy')).data?.data
if (!policy?.extensions.includes('png') || !policy.max_kib) throw Error('上传策略缺失')
const source = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='), char => char.charCodeAt(0))
const upload = await client.POST('/media', {
    params: {header, query: {folder_id: 0}},
    body: {file: 'typed-client.png'},
    bodySerializer({file}) {
        const form = new FormData()
        form.set('file', new Blob([source], {type: 'image/png'}), file)
        return form
    },
})
if (!upload.data?.data.id) throw Error('附件上传失败 ' + upload.response.status)
const media = {path:{record: upload.data.data.id}}
const files = await client.GET('/media', {params: {query: {type: 'image', search: 'typed-client', usage: 'unused'}}})
const found = files.data?.data.find(item => item.id === media.path.record)
if (!found || found.bytes !== source.length || found.references.length || found.name !== 'typed-client.png') throw Error('附件列表异常')
const original = await client.GET('/media/{record}', {params: media, parseAs: 'arrayBuffer'})
const bytes = new Uint8Array(original.data ?? new ArrayBuffer(0))
if (bytes.length !== source.length || !bytes.every((v,i) => v === source[i])) throw Error('附件内容不一致')
const thumbnail = await client.GET('/media/{record}/thumbnail', {params: media, parseAs: 'arrayBuffer'})
if (!thumbnail.data?.byteLength || thumbnail.response.headers.get('content-type') !== 'image/png') throw Error('缩略图缺失')
const link = await client.POST('/media/{record}/link', {params:{...media, header},body:{minutes:5}})
if (!link.data?.data.expires_at) throw Error('签名链接缺失')
const query = new URL(link.data.data.url, 'http://localhost').searchParams
const signed = await client.GET('/media/{record}/temporary', {params:{...media,query:{
    signature:query.get('signature') ?? '', expires:Number(query.get('expires')),
}},parseAs:'arrayBuffer'})
if (signed.data?.byteLength !== source.length) throw Error('签名下载失败')
const cropped = await client.POST('/media/{record}/crop',{params:{...media,header},body:{x:0,y:0,width:1,height:1}})
if (!cropped.data?.data.id || cropped.data.data.id === media.path.record) throw Error('裁剪副本缺失')
const del = await client.DELETE('/media',{params:{header},body:{ids:[media.path.record,cropped.data.data.id]}})
if (del.response.status!==204 || (await client.GET('/media/cleanup')).data?.data.length!==0) throw Error('批量清理异常')
if ((await client.GET('/media/{record}',{params:media,parseAs:'arrayBuffer'})).response.status!==404) throw Error('删除后仍能下载')
console.log('Typed media policy, upload, list, download, thumbnail, signed link, crop and removal PASS')

const readMenus = async () => (await client.GET('/menus')).data?.data
const menus = await readMenus()
const blog = menus?.find(item => item.resource === 'blog-articles')
if (!blog || !menus?.some(item => item.resource === 'forum-topics')) throw Error('缺少业务菜单')
const moved = {...blog, group:'Publishing',subgroups:['Teams','Drafts'],label:'Editorial'}
const change = {params:{header},body:{items:[moved], original:[blog]}}
if ((await client.PUT('/menus',change)).response.status !== 204) throw Error('保存菜单失败')
const conflict = await client.PUT('/menus',change)
if (conflict.response.status !== 409 || conflict.error?.code !== 'conflict' || !conflict.error.message) throw Error('旧版菜单未被拒绝')
const current = (await readMenus())?.find(item=>item.resource === blog.resource)
if (current?.subgroups?.[1] !== 'Drafts' || current.group !== 'Publishing') throw Error('菜单层级丢失')
if ((await client.PUT('/menus',{params:{header},body:{items:[blog],original:[current]}})).response.status!==204) throw Error('还原菜单失败')
const pages = (await client.GET('/dashboard/pages')).data?.data
const target = pages?.find(item=>item.target === 'forum-topics')
if (!target?.connected) throw Error('页面未关联论坛')
const info = (await client.GET('/dashboard/pages/{page}',{params:{path:{page:target.id}}})).data?.data
if (info?.tab!==target.tab || info?.name.length!==3) throw Error('目录详情与路由不匹配')
console.log('Typed navigation, partial move, conflict, restore and catalog PASS')

async function verifyRoles() {
    const directory = (await client.GET('/permissions')).data?.data
    if (!directory?.abilities.includes('admin.access')) throw Error('缺少可分配能力')
    const role = await client.POST('/roles',{params:{header},body:{name:'Typed role',abilities:['admin.access']}})
    if (!role.data?.data.id) throw Error('创建角色失败')
    const rolePath = {role:role.data.data.id}
    const roleParams = {path:rolePath,header}
    const roles = (await client.GET('/roles')).data?.data
    const saved = roles?.find(r=>r.id===rolePath.role)
    if (!saved?.editable || saved.members!==0) throw Error('新增角色状态错误')
    const original = {name:saved.name,code:saved.code,description:saved.description,abilities:saved.abilities}
    const clone = await client.POST('/roles/{role}/copy',{params:roleParams,body:{name:'Typed copy',original}})
    if (!clone.data?.data.id) throw Error('角色复制失败')
    const update = {params:roleParams,body:{original, name:'Typed updated',abilities:original.abilities}}
    if ((await client.PUT('/roles/{role}',update)).data?.data.id !== rolePath.role) throw Error('角色更新失败')
    if ((await client.PUT('/roles/{role}',update)).response.status!==409) throw Error('角色快照冲突未拦截')
    if ((await client.GET('/roles/{role}/users',{params:{path:rolePath}})).data?.meta.total!==0) throw Error('角色成员错误')
    if ((await client.PUT('/roles/{role}/users/{user}',{params:{path:{...rolePath,user:1},header}})).response.status!==403) throw Error('未拒绝自我授权')
    for (const role of [clone.data.data.id,rolePath.role]){
        if ((await client.DELETE('/roles/{role}',{params:{header,path:{role}}})).response.status!==204) throw Error('角色删除失败')
    }
    console.log('Typed grants, role create, copy, conflict, self-grant denial and deletion PASS')
}
await verifyRoles()

async function sheets(){
    const params={header,query:{format:'csv' as const}}
    const template=await client.POST('/blog-articles/import/template',{params,parseAs:'text'})
    if (!template.data?.includes('"title"') || template.data.includes('"author_id"')) throw Error('导入模板字段错误')
    const upload=(rows:string)=>({params:{header},body:{file:'draft.csv'},bodySerializer({file}:{file:string}){
        const form=new FormData()
        form.set('file',new Blob(['title,content\r\n'+rows],{type:'text/csv'}),file)
        return form
    }})
    const preview=await client.POST('/blog-articles/import/preview',upload('Private title,\r\n'))
    if (preview.data?.data.failures[0]?.row!==2 || JSON.stringify(preview.data).includes('Private title'))
        throw Error('预检没有正确定位并隐藏错误内容')
    const report=await client.POST('/blog-articles/import/failures',{...upload('Private title,\r\n'),params,parseAs:'text'})
    if (report.data!=='"row","fields"\r\n"2","content"\r\n') throw Error('错误清单必须仅包含逻辑记录号和字段')
    const valid=upload('"Typed,CSV",body\r\n')
    const checked=await client.POST('/blog-articles/import/preview',valid)
    const list=()=>client.GET('/blog-articles',{params:{query:{search:'Typed,CSV'}}})
    if (checked.data?.data.total!==1 || checked.data.data.failures.length || (await list()).data?.meta.total!==0)
        throw Error('预检不应创建记录')
    const saved=await client.POST('/blog-articles/import',valid)
    const record=saved.data?.data.ids[0]
    if (!record || (await list()).data?.data[0]?.revision!==1) throw Error('草稿导入失败')
    const csv=await client.POST('/blog-articles/export',{params:{header,query:{...params.query,search:'Typed,CSV'}},parseAs:'text'})
    if (!csv.data?.includes('"Typed,CSV"')) throw Error('筛选导出失败')
    const target={header,path:{record}}
    if ((await client.DELETE('/blog-articles/{record}',{params:target,body:{versions:{[record]:1}}})).response.status!==200 ||
        (await client.DELETE('/blog-articles/{record}/force',{params:target,body:{versions:{[record]:2}}})).response.status!==200)
        throw Error('草稿清理失败')
    console.log('Typed template, preview, draft commit and filtered CSV export PASS')
}
await sheets()


const invalidLogout = await client.POST('/logout', {params: {header: {'X-CSRF-TOKEN': 'invalid'}}})
if (invalidLogout.response.status !== 403 || invalidLogout.error?.code !== 'csrf_token_mismatch') throw Error('未拒绝错误令牌')
console.log('Typed nested validation, missing record, menu conflict and CSRF errors PASS')
const logout = await client.POST('/logout', {params: {header}})
if (logout.response.status !== 204) throw Error('退出失败')
const signedOut = await client.GET('/session')
if (!signedOut.data || signedOut.data.data.authenticated || signedOut.data.data.allowed) throw Error('旧会话仍可用')
console.log('Typed session, login, permissions, CSRF and logout PASS')
