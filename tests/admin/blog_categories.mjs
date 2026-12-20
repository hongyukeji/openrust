// 两个后台副本共用数据库，限定草稿、分类和标签的当前作者。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,replica]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
assert.equal(new URL(replica).hostname,'127.0.0.1')

const browser=await chromium.launch()
const errors=[]
try {
    async function signIn(email,width){
        const api=(width===390?replica:origin)+'/api/admin/v1/'
        const ctx=await browser.newContext({locale:'en-US',viewport:{width,height:850}})
        const token=(await (await ctx.request.get(api+'session')).json()).data.csrf_token
        const response=await ctx.request.post(api+'login',{headers:{'X-CSRF-TOKEN':token},data:{email,password:'admin-session-fixture'}})
        assert.equal(response.status(),200)
        const headers={'X-CSRF-TOKEN':(await response.json()).data.csrf_token}
        const page=await ctx.newPage()
        page.on('pageerror',e=>errors.push(e.message))
        page.setDefaultTimeout(12000)
        async function send(method,path,data,status){
            const r=await ctx.request.fetch(api+path,{method,headers,data})
            assert.equal(r.status(),status,method+' '+path+' '+(r.status()===status?'':(await r.text()).slice(0,220)))
            if(status===200||status===201)return await r.json()
        }
        return {page,send}
    }
    const root=await signIn('admin@example.test',1280)
    const articles='blog-articles', categories='blog-categories', tags='blog-tags'
    const {page,send}=root
    const create=async (path,data)=>(await send('POST',path,data,201)).data.id
    const detail=async id=>(await send('GET',articles+'/'+id,undefined,200)).data
    const parent=await create(categories,{name:'Guides'})
    const child=await create(categories,{name:'Tutorials',parent_id:parent})
    const dest=await create(categories,{name:'Destination',parent_id:child})
    const original=await create(categories,{name:'Original'})
    const tag=await create(tags,{name:'Reliable'})
    const options=articles+'/options/'
    for(const [field,search] of [['category_id','Private'],['tag_ids','Secret']]){
        assert.deepEqual((await send('GET',options+field+'?search='+search,undefined,200)).data,[])
    }
    await page.goto(origin+'/admin/'+categories+'?locale=en&search=Destination')
    const row=id=>page.locator('tr[data-row-key="'+id+'"]')
    for(const id of [parent,child,dest])await row(id).first().waitFor()
    assert.equal(await row(original).count(),0)
    const make=title=>create(articles,{title,content:'## Internal preview',category_id:original,tag_ids:[tag],references:[{kind:'book',title:'Original source'}]})
    const a=await make('Batch A'), b=await make('Batch B')
    const before=await detail(a)
    const drop=(resource,id,status)=>send('DELETE',resource+'/'+id,{versions:{[id]:1}},status)
    await drop(categories,parent,409)
    await drop(categories,original,409)
    await drop(tags,tag,409)
    await drop(tags,1,404)
    await page.goto(origin+'/admin/'+articles+'?locale=en&record='+a)
    await page.getByRole('dialog').locator('article.markdown').getByRole('heading',{name:'Internal preview'}).waitFor()
    const visitor=await browser.newPage({viewport:{width:390,height:844},javaScriptEnabled:false})
    visitor.setDefaultTimeout(8000)
    assert.equal((await visitor.goto(replica+'/blog/'+a)).status(),404)
    const path=articles+'/bulk/move_category'
    await send('POST',path,{ids:[a,b],versions:{[a]:1,[b]:1}},422)
    const valid={ids:[a,b],versions:{[a]:1,[b]:1},category_id:dest}
    for(const [body,status] of [[{category_id:1},422],[{category_id:null},422],[{versions:{[a]:1,[b]:6}},409],[{title:'Illicit'},422]]){
        await send('POST',path,{...valid,...body},status)
        assert.deepEqual(await detail(a),before)
    }
    await send('POST','roles',{name:'Limited',abilities:['admin.access','blog.article.view','blog.article.create','blog.article.move_category']},201)
    await send('PUT','roles/2/users/2',{},204)
    const second=await signIn('m2@example.test',390)
    await second.send('GET',articles+'/'+a,undefined,404)
    await second.send('POST',path,valid,403)
    const own=(await second.send('POST',articles,{title:'Another author',content:'Private'},201)).data.id
    await send('POST',path,{...valid,ids:[a,own],versions:{[a]:1,[own]:1}},404)
    assert.deepEqual(await detail(a),before)
    await page.goto(origin+'/admin/'+articles+'?locale=en&search=Batch')
    for(const id of [a,b])await row(id).getByRole('checkbox').check()
    // 操作列不能盖住标题调整手柄。使用真实命中测试，检查鼠标事件能否到达。
    await page.getByRole('separator',{name:'Title',exact:true}).hover({trial:true})
    await page.getByRole('button',{name:'Selected records'}).click()
    await page.getByRole('menuitem',{name:'Move to category'}).click()
    const drawer=page.getByRole('dialog')
    await drawer.locator('.relation-lookup .ant-select').click()
    for(const label of ['Guides','Tutorials'])await page.getByRole('button',{name:label+' ›'}).click()
    await page.locator('.ant-select-item-option:visible').filter({hasText:'Destination'}).click()
    const finished=page.waitForResponse(r=>r.url().endsWith('/'+path))
    await drawer.locator('button[type=submit]').click()
    const response=await finished
    assert.equal(response.status(),200,(await response.text()).slice(0,150))
    assert.deepEqual(response.request().postDataJSON(),valid)
    for(const id of [a,b]){
        const current=await detail(id)
        assert.equal(current.category_id,dest)
        assert.equal(current.revision,2)
        assert.deepEqual(current.tag_ids,[tag])
        assert.equal(current.references[0].title,'Original source')
    }
    await send('POST',path,valid,409)
    await drop(categories,dest,409)
    const review=await make('Review')
    await send('POST',articles+'/'+review+'/actions/submit',{versions:{[review]:1}},200)
    await send('POST',path,{ids:[a,review],versions:{[a]:2,[review]:2},category_id:original},409)
    assert.equal((await detail(a)).category_id,dest)
    // 隔离的编辑账号在另一副本审核。访客不登录、不加载后台脚本。
    await send('PUT','roles/1/users/3',{},403)
    await send('POST','roles',{name:'Editors',abilities:['admin.access','blog.review.view_any','blog.review.publish','blog.review.withdraw']},201)
    await send('PUT','roles/3/users/3',{},204)
    const editor=await signIn('m3@example.test',390)
    const reviews=(await editor.send('GET','blog-reviews',undefined,200)).data
    assert.equal(reviews.length,1)
    const entry=reviews[0]
    assert.equal(entry.article_id,review)
    const base='blog-reviews/'+entry.id+'/actions/'
    const versions={[entry.id]:entry.review_version}
    await send('POST',base+'publish',{versions},404)
    assert.equal((await visitor.goto(origin+'/blog/'+review)).status(),404)
    await editor.send('POST',base+'publish',{versions},200)
    const index=await visitor.goto(origin+'/blog')
    assert.equal(index.status(),200)
    assert.deepEqual(index.headers()['cache-control'].split(',').map(s=>s.trim()).sort(),['no-store','private'])
    assert.equal(await visitor.locator('article').count(),1)
    await visitor.getByRole('link',{name:'Review',exact:true}).click()
    assert.equal(new URL(visitor.url()).pathname,'/blog/'+review)
    assert.equal(await visitor.locator('h1').textContent(),'Review')
    const article=await visitor.locator('article').textContent()
    for(const part of ['Original','Reliable','Internal preview'])assert(article.includes(part))
    assert(await visitor.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    async function searchCount(total){
        const response=await visitor.request.get(replica+'/api/v1/articles?search=internal')
        assert.equal(response.status(),200)
        const listing=await response.json()
        assert.equal(listing.meta.total,total)
        assert.deepEqual(listing.data.map(item=>item.id),total?[review]:[])
        assert.match(response.headers()['cache-control'],/no-store/)
    }
    await searchCount(1)
    await editor.send('POST',base+'withdraw',{versions:{[entry.id]:entry.review_version+1}},200)
    await searchCount(0)
    assert.equal((await visitor.reload()).status(),404)
    await visitor.goto(replica+'/blog')
    assert.equal(await visitor.locator('article').count(),0)
    console.log('Cross-process review, script-free mobile reading and withdrawal PASS')
    assert.deepEqual(errors,[])
    console.log('Blog tree search, protected categories and tags, preview, scoped batch move, revisions and rollback PASS')
}finally{await browser.close()}
