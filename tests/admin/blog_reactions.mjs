// 同一读者在两台副本的两个独立会话重复操作，其他读者看不到私人收藏。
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
    const {send,page}=await signIn(browser,errors,origin,'admin@example.test',390)
    const second=await signIn(browser,errors,replica,'admin@example.test',1280)
    const role=(await send('POST','roles',{name:'Reviewer',abilities:['admin.access','blog.review.view_any','blog.review.publish','blog.review.withdraw']},201)).data.id
    await send('PUT','roles/'+role+'/users/2',{},204)
    const editor=await signIn(browser,errors,replica,'m2@example.test',390)
    const article=(await send('POST','blog-articles',{title:'Public post',content:'Reading'},201)).data.id
    const path='/blog/'+article
    const saved='/blog/reading/bookmarks'
    const guest=await browser.newPage({javaScriptEnabled:false,locale:'en-US'})
    const read=async(view,site,path,status=200)=>{
        const r=await view.goto(site+path+(path.includes('?')?'&':'?')+'locale=en')
        assert.equal(r.status(),status,'GET '+path+' '+(await view.locator('body').innerText()).slice(0,150))
        if(status===200)assert.match(r.headers()['cache-control'],/no-store/)
    }
    async function change(view,site,kind,enabled,status,csrf=true){
        const form={kind,enabled}
        if(csrf)form._token=(await (await view.request.get(site+'/api/admin/v1/session')).json()).data.csrf_token
        const r=await view.request.post(site+path+'/reactions',{form,headers:{Accept:'application/json'},maxRedirects:0})
        assert.equal(r.status(),status,kind+' '+(await r.text()).slice(0,200))
        if(status===303)assert.equal(new URL(r.headers().location,site).pathname,path)
    }
    await change(page,origin,'like','1',404)
    await send('POST','blog-articles/'+article+'/actions/submit',{versions:{[article]:1}},200)
    const entry=(await editor.send('GET','blog-reviews',undefined,200)).data[0]
    const base='blog-reviews/'+entry.id+'/actions/'
    await editor.send('POST',base+'publish',{versions:{[entry.id]:entry.review_version}},200)
    await read(guest,origin,path)
    assert.equal(await guest.locator('.reactions button').count(),0)
    assert.equal((await guest.request.get(origin+saved,{headers:{Accept:'application/json'}})).status(),401)
    await change(guest,origin,'bookmark','1',401)
    await change(page,origin,'bookmark','1',403,false)
    await change(page,origin,'other','1',422)
    await change(page,origin,'like','2',422)
    await read(page,origin,path)
    const click=async(name)=>{
        const response=page.waitForResponse(r=>r.request().method()==='POST'&&r.url().endsWith('/reactions'))
        await page.getByRole('button',{name,exact:true}).click()
        assert.equal((await response).status(),303)
        await page.waitForLoadState()
    }
    await click('Bookmark')
    await read(second.page,replica,saved)
    assert.equal(await second.page.locator('article h2').innerText(),'Public post')
    await read(editor.page,replica,saved)
    assert.equal(await editor.page.locator('article').count(),0)
    await read(page,origin,path)
    await click('Remove bookmark')
    await read(second.page,replica,saved)
    assert.equal(await second.page.locator('article').count(),0)
    for(const kind of ['like','bookmark']){
        await Promise.all([change(page,origin,kind,'1',303),change(second.page,replica,kind,'1',303)])
    }
    await read(guest,replica,path)
    assert.equal(await guest.locator('.reactions span').innerText(),'Likes 1')
    await change(editor.page,replica,'like','1',303)
    await read(page,origin,path)
    assert.equal(await page.locator('.reactions span').innerText(),'Likes 2')
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    await click('Unlike')
    await change(page,origin,'like','0',303)
    await read(guest,replica,path)
    assert.equal(await guest.locator('.reactions span').innerText(),'Likes 1')
    await send('PATCH','blog-articles/'+article,{title:'Private draft',versions:{[article]:2}},200)
    await read(second.page,replica,saved+'?search=Public')
    assert.equal(await second.page.locator('article h2').innerText(),'Public post')
    await editor.send('POST',base+'withdraw',{versions:{[entry.id]:entry.review_version+1}},200)
    await read(page,origin,saved)
    assert.equal(await page.locator('article').count(),0)
    await read(guest,origin,path,404)
    await change(second.page,replica,'like','1',404)
    await send('DELETE','blog-articles/50',{versions:{50:1}},200)
    await send('DELETE','blog-articles/50/force',{versions:{50:2}},200)
    assert.deepEqual(errors,[])
    console.log('Private bookmarks, visible like counts, concurrent replay, draft isolation and withdrawal PASS')
}finally{await browser.close()}
