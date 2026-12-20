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
    assert.deepEqual(errors,[])
    console.log('菜单撤权清标签、拒绝页退出和切换账号通过')
} finally {
    await browser.close()
    db.close()
}
