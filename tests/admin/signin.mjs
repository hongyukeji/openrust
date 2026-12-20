// 用临时账号、真实会话和 SQLite 权限变更验证跨账号登录。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {DatabaseSync} from 'node:sqlite'

const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,database]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
const db=new DatabaseSync(database,{timeout:5000})
const api=origin+'/api/admin/v1/'
const browser=await chromium.launch()
try {
    const context=await browser.newContext({locale:'en-US',viewport:{width:390,height:880},hasTouch:true})
    const page=await context.newPage()
    const errors=[]
    page.on('pageerror',e=>errors.push(e.message))
    page.setDefaultTimeout(8000)
    const session=async()=>(await (await context.request.get(api+'session')).json()).data
    const enter=async(email,password='admin-session-fixture')=>{
        await page.locator('[autocomplete=username]').fill(email)
        await page.locator('[autocomplete=current-password]').fill(password)
        const result=page.waitForResponse(r=>r.url()===api+'login')
        await page.getByRole('button',{name:'Sign in',exact:true}).click()
        const response=await result
        await response.finished()
        return response.status()
    }
    db.exec(`INSERT INTO users(name,email,password) SELECT 'Backup','second@example.test',password FROM users WHERE id=1;
INSERT INTO users(name,email,password) SELECT 'Reader','guest@example.test',password FROM users WHERE id=1;
INSERT INTO admin_role_users(role_id,user_id) SELECT role_id,2 FROM admin_role_users WHERE user_id=1;`)
    const list=origin+'/admin/blog-tags?locale=en&search=signin'
    await page.goto(list,{waitUntil:'networkidle'})
    await page.locator('[autocomplete=username]').waitFor()
    assert.equal(await page.getByRole('link',{name:'Forgot password?',exact:true}).count(),0)
    assert.equal(await page.locator('.sign-in-methods').count(),0)
    for(let n=0;n<5;n++)assert.equal(await enter('guest@example.test','bad-password'),401)
    assert.equal(await enter('guest@example.test'),429)
    const guest=await session()
    assert.equal(guest.authenticated,false)
    assert.equal(await enter('admin@example.test'),200)
    const grid=page.locator('.resource-grid')
    await grid.waitFor()
    const current=await session()
    assert(current.allowed&&current.authenticated)
    assert.notEqual(guest.csrf_token,current.csrf_token)
    const after=new URL(page.url())
    assert.equal(after.pathname,'/admin/blog-tags')
    assert.equal(after.searchParams.get('search'),'signin')
    assert.equal(after.searchParams.get('locale'),'en')
    console.log('单一密码、失败限流、CSRF 轮换及获准深链通过')

    const button=page.getByRole('button',{name:'Create',exact:true})
    await page.waitForLoadState('networkidle')
    await button.click()
    await page.waitForLoadState('networkidle')
    assert.equal(new URL(page.url()).searchParams.get('edit'),'new')
    const editor=page.locator('main.page-body')
    await editor.locator('#name').fill('signin draft')
    const writes=[]
    page.on('response',r=>{if(r.url()===api+'blog-tags'&&r.request().method()==='POST')writes.push(r.status())})
    await context.clearCookies()
    const response=page.waitForResponse(r=>r.url()===api+'blog-tags'&&r.request().method()==='POST')
    await editor.getByRole('button',{name:'Save',exact:true}).click()
    const status=(await response).status()
    console.log('失效写入状态',status)
    assert.equal(status,401)
    await page.getByText('Your session ended. Sign in again.').waitFor()
    assert.equal(await enter('admin@example.test'),200)
    await editor.locator('#name').waitFor()
    assert.equal(await editor.locator('#name').inputValue(),'')
    assert.deepEqual(writes,[status])
    assert.equal(db.prepare('SELECT COUNT(*) AS n FROM blog_tags').get().n,0)
    console.log('失效写入、重新登录与禁止重放通过')

    const tabs=()=>page.evaluate(()=>JSON.parse(sessionStorage.getItem('openrust.admin.tabs./admin.1')))
    await page.waitForLoadState('networkidle')
    assert((await tabs()).includes('blog-tags'))
    assert.equal(db.prepare("DELETE FROM admin_role_permissions WHERE ability='blog.tag.view_any'").run().changes,1)
    await page.goto(origin+'/admin/forum-topics?locale=en',{waitUntil:'networkidle'})
    await grid.waitFor()
    assert(!(await tabs()).includes('blog-tags'))
    assert.equal((await context.request.get(api+'blog-tags')).status(),403)
    assert.equal(db.prepare('DELETE FROM admin_role_users WHERE user_id=1').run().changes,1)
    const denied=await page.reload({waitUntil:'networkidle'})
    assert.equal(denied.status(),403)
    assert.match(denied.headers()['cache-control'],/no-store/)
    const state=await session()
    assert(state.authenticated&&!state.allowed)
    const json=await context.request.get(page.url(),{headers:{Accept:'application/json'}})
    assert.equal(json.status(),403)
    assert.match(json.headers()['content-type'],/json/)
    assert.equal(await page.getByRole('link',{name:'Back to website'}).getAttribute('href'),origin+'/')
    await page.getByText('This account cannot access the admin panel.').waitFor()
    assert.equal(await grid.count(),0)
    await page.getByRole('button',{name:'Sign out',exact:true}).click()
    assert.equal(await enter('second@example.test'),200)
    await grid.waitFor()
    assert.equal((await (await context.request.get(api+'me')).json()).data.id,2)
    assert.deepEqual(writes,[status])
    await checkFailures(page,origin)
    await checkNotification(context,api,db)
    assert.deepEqual(errors,[])
    console.log('菜单撤权清标签、拒绝页退出和切换账号通过')
} finally {
    await browser.close()
    db.close()
}

// 404 使用真实未注册资源。服务故障与断网仅拦截一条只读请求。
async function checkFailures(page,origin) {
    const issue=page.locator('.read-failure')
    const dashboard=issue.getByRole('link',{name:'Dashboard',exact:true})
    const missing=page.waitForResponse(r=>r.url().includes('/schemas/missing-page'))
    await page.goto(origin+'/admin/missing-page?locale=en&return=https://example.invalid')
    const response=await missing
    assert.equal(response.status(),404)
    await issue.getByText('Page not found').waitFor()
    const requestId=response.headers()['x-request-id']
    assert(requestId)
    assert((await issue.innerText()).includes(requestId))
    assert.equal(await issue.getByRole('button',{name:'Retry'}).count(),0)
    await dashboard.click()
    await page.waitForURL(url=>url.origin===origin && url.pathname==='/admin')
    await page.locator('.workspace').waitFor()
    const url='**/api/admin/v1/schemas/forum-topics*'
    let attempt=0
    await page.route(url,route=>{
        assert.equal(route.request().method(),'GET')
        attempt++
        if(attempt===1)return route.fulfill({status:503,headers:{'X-Request-Id':'fixture:read-503'},json:{message:'STACK_PRIVATE',trace:['hidden']}})
        if(attempt===2)return route.abort('internetdisconnected')
        if(attempt===3)return route.fulfill({status:502,contentType:'text/html',body:'STACK_PRIVATE'})
        return route.continue()
    })
    await page.goto(origin+'/admin/forum-topics?locale=en',{waitUntil:'networkidle'})
    await issue.getByText('Service temporarily unavailable').waitFor()
    assert.match(await issue.innerText(),/HTTP 503/)
    assert.match(await issue.innerText(),/fixture:read-503/)
    const retry=issue.getByRole('button',{name:'Retry',exact:true})
    const layout=await page.locator('.workspace').elementHandle()
    assert(!((await page.locator('body').innerText()).includes('STACK_PRIVATE')))
    await retry.click()
    await issue.getByText('Cannot reach the server. Check your connection.').waitFor()
    assert(!(await issue.innerText()).includes('fixture:read-503'))
    await retry.click()
    await issue.getByText(/HTTP 502/).waitFor()
    assert(!((await page.locator('body').innerText()).includes('STACK_PRIVATE')))
    await retry.click()
    await page.locator('.resource-grid').waitFor()
    assert.equal(attempt,4)
    assert(await layout.evaluate(el=>el.isConnected))
    await page.unroute(url)
    await page.setViewportSize({width:1280,height:800})
    const home=page.locator('aside a[href^="/admin?"]').first()
    await page.route('**/api/admin/v1/menus*',route=>route.abort('internetdisconnected'),{times:1})
    await home.click()
    await issue.getByText('Cannot reach the server. Check your connection.').waitFor()
    await issue.getByRole('button',{name:'Go back',exact:true}).click()
    await page.waitForURL(u=>u.pathname==='/admin/forum-topics')
    await page.locator('.resource-grid').waitFor()
    assert(await layout.evaluate(el=>el.isConnected))
    console.log('未知资源安全返回、故障编号、断网和局部重试通过')
}

// 模拟上一条已验证的登录从另一网络发起。请求本身仍来自本机。
async function checkNotification(context,api,db) {
    const endpoint=api+'notifications?type=admin.login.changed'
    const inbox=async client=>(await (await client.get(endpoint)).json()).data
    assert.deepEqual(await inbox(context.request),[])
    const previous=db.prepare("SELECT id,properties FROM activity_log WHERE event='admin.api.login' AND causer_id=2 ORDER BY id DESC LIMIT 1").get()
    const activity=JSON.parse(previous.properties)
    assert.equal(activity.ip,'127.0.0.1')
    db.prepare('UPDATE activity_log SET properties=? WHERE id=?').run(JSON.stringify({...activity,ip:'192.0.2.42'}),previous.id)
    const second=await context.browser().newContext({locale:'en-US'})
    try {
        const session=(await (await second.request.get(api+'session')).json()).data
        const response=await second.request.post(api+'login',{headers:{'X-CSRF-TOKEN':session.csrf_token},data:{email:'second@example.test',password:'admin-session-fixture'}})
        assert.equal(response.status(),200)
        const notices=await inbox(context.request)
        assert.equal(notices.length,1)
        assert.match(notices[0].body,/网络地址/)
        assert(!JSON.stringify(notices).includes('192.0.2.42'))
        assert.equal((await inbox(second.request))[0].id,notices[0].id)
        assert.equal(db.prepare("SELECT COUNT(*) AS n FROM notifications WHERE type='admin.login.changed' AND notifiable_id<>2").get().n,0)
    } finally {
        await second.close()
    }
    console.log('跨会话登录变更通知与收件人隔离通过')
}
