// 验证标签的归属、状态、权限、修订保护和跨进程合并回滚。
import {signIn} from './blog_session.mjs'
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,replica]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
assert.equal(new URL(replica).hostname,'127.0.0.1')

const browser=await chromium.launch()
const errors=[]
try {
    const {send,page}=await signIn(browser,errors,origin,'admin@example.test',1280)
    const remote=await signIn(browser,errors,replica,'admin@example.test',390)
    const tags='blog-tags', articles='blog-articles'
    const create=async (resource,data)=>(await send('POST',resource,data,201)).data.id
    const read=async (resource,id)=>(await remote.send('GET',resource+'/'+id,undefined,200)).data
    const src=await create(tags,{name:'Previous',slug:'old',description:'Saved description'})
    const dest=await create(tags,{name:'Modern',slug:'dest'})
    const active=await create(tags,{name:'Draft only'})
    const pending=await create(tags,{name:'Submitted'})
    const article=(title,tag_ids)=>create(articles,{title,content:'Private',tag_ids})
    await send('POST',tags,{name:'Conflict',slug:'old'},409)
    await send('POST',tags,{name:'Invalid',slug:'../q'},422)
    const a=await article('One',[src,dest]), b=await article('Two',[src])
    const c=await article('Other',[pending]),d=await article('Review',[pending])
    const body=(id,target)=>({target_id:target,target_revision:1,versions:{[id]:1}})
    const merge=id=>tags+'/'+id+'/actions/merge'
    const disable=(id,version,status)=>send('PATCH',tags+'/'+id,{status,versions:{[id]:version}},200)
    await send('PATCH',tags+'/'+src,{status:'disabled',versions:{[src]:1}},409)
    await disable(active,1,'disabled')
    const options=()=>remote.send('GET',articles+'/options/tag_ids?search=Draft',undefined,200)
    assert.deepEqual((await options()).data,[])
    await send('POST',articles,{title:'No',content:'Body',tag_ids:[active]},422)
    await send('POST',merge(src),{...body(src,active),target_revision:2},409)
    await disable(active,2,'active')
    assert.equal((await options()).data[0].id,active)
    await send('POST',merge(src),body(src,src),422)
    await send('POST',merge(src),{...body(src,dest),target_revision:5},409)
    await send('POST',articles+'/'+d+'/actions/submit',{versions:{[d]:1}},200)
    // 第二篇在审核中，首篇的关联及修订和两个标签的版本均必须回滚。
    await send('POST',merge(pending),body(pending,dest),409)
    assert.deepEqual((await read(articles,c)).tag_ids,[pending])
    assert.deepEqual((await read(articles,d)).tag_ids,[pending])
    assert.equal((await read(tags,pending)).revision,1)
    assert.equal((await read(tags,dest)).revision,1)
    const role=await create('roles',{name:'Tag editor',abilities:['admin.access','blog.tag.create','blog.tag.view','blog.tag.view_any','blog.tag.update','blog.tag.merge']})
    await send('PUT','roles/'+role+'/users/2',{},204)
    const user=await signIn(browser,errors,replica,'m2@example.test',390)
    const own=(await user.send('POST',tags,{name:'Another',slug:'dest'},201)).data.id
    await user.send('GET',tags+'/'+src+'?blocks=1',undefined,404)
    assert.deepEqual((await user.send('GET',tags+'/'+own+'?blocks=1',undefined,200)).blocks,[])
    const limited=(await user.send('GET','schemas/blog-tags',undefined,200)).data
    assert(!limited.custom.some(a=>a.name==='merge'))
    await user.send('POST',merge(own),body(own,dest),403)
    await send('POST',merge(src),body(src,own),404)
    // 已发布版本保留两项历史标签，只有新草稿切换为目标标签。
    await send('POST',articles+'/'+a+'/actions/submit',{versions:{[a]:1}},200)
    const reviewer=await create('roles',{name:'Publisher',abilities:['admin.access','blog.review.view_any','blog.review.publish']})
    await send('PUT','roles/'+reviewer+'/users/3',{},204)
    const editor=await signIn(browser,errors,replica,'m3@example.test',390)
    const review=(await editor.send('GET','blog-reviews',undefined,200)).data.find(item=>item.article_id===a)
    await editor.send('POST','blog-reviews/'+review.id+'/actions/publish',{versions:{[review.id]:review.review_version}},200)
    const live=async()=>{
        const result=await page.request.get(replica+'/api/v1/articles/'+a)
        assert.equal(result.status(),200)
        assert.deepEqual((await result.json()).data.tags,['Previous','Modern'])
    }
    await live()
    const detail=async id=>(await remote.send('GET',tags+'/'+id+'?blocks=1',undefined,200)).blocks
    assert.equal((await detail(src))[0].value,'2')
    assert.deepEqual((await detail(src))[1].items,[['#'+b,'Two'],['#'+a,'One']])
    await remote.page.goto(replica+'/admin/blog-tags?locale=en&record='+src)
    await remote.page.locator('[data-slot="record"]').getByText('Two',{exact:true}).waitFor()
    await page.goto(origin+'/admin/blog-tags?locale=en&search=Previous')
    await page.locator('tr[data-row-key="'+src+'"]').getByRole('button',{name:'Merge tags'}).click()
    const dialog=page.getByRole('dialog')
    await dialog.locator('#target_id').fill(String(dest))
    await dialog.locator('#target_revision').fill('1')
    const done=page.waitForResponse(r=>new URL(r.url()).pathname.endsWith('/'+merge(src)))
    await dialog.locator('button[type=submit]').click()
    assert.equal((await done).status(),200)
    await dialog.waitFor({state:'hidden'})
    await live()
    assert.equal((await read(tags,src)).description,'Saved description')
    assert.equal((await read(tags,src)).status,'disabled')
    assert.equal((await read(tags,dest)).revision,2)
    for(const id of [a,b])assert.deepEqual((await read(articles,id)).tag_ids,[dest])
    assert.equal((await detail(dest))[0].value,'2')
    assert.equal((await detail(src))[0].value,'0')
    assert.deepEqual((await remote.send('GET',tags+'?filter[status]=disabled',undefined,200)).data.map(row=>row.id),[src])
    await remote.send('POST',merge(src),body(src,dest),409)
    await remote.send('PATCH',articles+'/'+a,{title:'Stale',versions:{[a]:2}},409)
    await send('POST',merge(src),{target_id:dest,target_revision:2,versions:{[src]:2}},404)
    assert.equal((await read(tags,dest)).revision,2)
    assert.deepEqual(errors,[])
    console.log('Owned tag identifiers, reference access, merge, de-duplication and second-row rollback PASS')
}finally{await browser.close()}
