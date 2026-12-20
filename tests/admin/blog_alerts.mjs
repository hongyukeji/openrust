// 两个进程同时通过同一条评论，订阅偏好和站内信读状态共享。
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
    const role=(await send('POST','roles',{name:'Readers',abilities:['admin.access']},201)).data.id
    for(const user of [2,3])await send('PUT','roles/'+role+'/users/'+user,{},204)
    const reader=await signIn(browser,errors,replica,'m2@example.test',390)
    const author=await signIn(browser,errors,origin,'m3@example.test',390)
    const alerts='/blog/reading/notifications'
    const go=async(view,site,path)=>{
        const r=await view.goto(site+path+'?locale=en')
        assert.equal(r.status(),200,(await view.locator('body').innerText()).slice(0,120))
        assert.match(r.headers()['cache-control'],/no-store/)
    }
    const subscribe=async(view,site,name)=>{
        await go(view,site,'/blog/1')
        const response=view.waitForResponse(r=>r.request().method()==='POST'&&r.url().endsWith('/reactions'))
        await view.getByRole('button',{name,exact:true}).click()
        assert.equal((await response).status(),303)
        await view.waitForLoadState()
    }
    const count=async(view,site,total)=>{
        await go(view,site,alerts)
        assert.equal(await view.locator('article').count(),total)
        assert(!(await view.locator('body').innerText()).includes('Secret'))
    }
    await subscribe(page,origin,'Subscribe')
    await subscribe(reader.page,replica,'Subscribe')
    await subscribe(author.page,origin,'Subscribe')
    const approve=(id,expected)=>send('POST','blog-comments/'+id+'/actions/approve',{versions:{[id]:1}},expected)
    await count(reader.page,replica,0)
    if(!process.env.REQUIRE_MYSQL&&!process.env.REQUIRE_POSTGRES){
        await approve(6,500)
        await count(page,origin,0)
    }
    const race=async(view,site)=>{
        const token=(await (await view.request.get(site+'/api/admin/v1/session')).json()).data.csrf_token
        return (await view.request.post(site+'/api/admin/v1/blog-comments/2/actions/approve',{headers:{'X-CSRF-TOKEN':token},data:{versions:{2:1}}})).status()
    }
    assert.deepEqual((await Promise.all([race(page,origin),race(second.page,replica)])).sort(),[200,409])
    await count(page,origin,1)
    await count(reader.page,replica,1)
    await count(author.page,origin,0)
    const notice=page.locator('article form')
    const action=await notice.getAttribute('action')
    const token=(await (await reader.page.request.get(replica+'/api/admin/v1/session')).json()).data.csrf_token
    assert.equal((await reader.page.request.post(new URL(action,replica).href,{form:{_token:token}})).status(),404)
    const ownerToken=(await (await page.request.get(origin+'/api/admin/v1/session')).json()).data.csrf_token
    assert.equal((await page.request.post(origin+alerts+'/00000000-0000-4000-8000-000000000001/read',{form:{_token:ownerToken}})).status(),404)
    const unread=async()=>(await send('GET','notifications?unread=1&type=blog.interaction',undefined,200)).meta.total
    assert.equal(await unread(),1)
    await notice.locator('button').click()
    await page.waitForURL(origin+alerts)
    assert.equal(await unread(),0)
    await page.locator('article a').click()
    await page.locator('#comment-2').waitFor()
    await send('POST','blog-comments/2/actions/hide',{versions:{2:2}},200)
    assert.equal((await page.request.get(origin+'/blog/1?comment=2')).status(),404)
    await send('POST','blog-comments/2/actions/show_comment',{versions:{2:3}},200)
    await count(page,origin,1)
    await approve(3,200)
    await count(page,origin,2)
    await subscribe(reader.page,replica,'Unsubscribe')
    await approve(5,200)
    await count(page,origin,3)
    await send('DELETE','roles/'+role+'/users/2',undefined,204)
    await reader.send('GET','notifications',undefined,403)
    await count(reader.page,replica,1)
    await count(author.page,origin,0)
    assert.deepEqual(errors,[])
    console.log('Per-article opt in, dual approval, single delivery, recipient isolation, shared read state and opt out PASS')
}finally{await browser.close()}
