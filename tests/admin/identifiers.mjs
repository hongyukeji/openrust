// 用移动视口保留旧表单，交给另一个应用进程切换策略后再提交。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium,request}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second,fixture]=process.argv
for(const url of [first,second,fixture])assert.equal(new URL(url).hostname,'127.0.0.1')
const browser=await chromium.launch()
try {
    const page=await browser.newPage({locale:'en-US',viewport:{width:390,height:890}})
    page.setDefaultTimeout(10000)
    await page.goto(second+'/admin?locale=en')
    await page.locator('[autocomplete=username]').fill('root')
    await page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    await page.keyboard.press('Enter')
    await page.locator('.workspace').waitFor()
    await page.goto(second+'/admin/roles?tab=members&locale=en')
    await page.locator('.member-buttons button.ant-btn-primary').click()
    const form=page.locator('.ant-drawer form').filter({has:page.locator('#role_id')})
    await form.locator('.ant-alert').filter({hasText:'Enter at least one sign-in identifier'}).waitFor()
    const password='New!Account7843'
    const email='new@example.test'
    for(const [field,value] of Object.entries({name:'User',email,password,password_confirmation:password})){
        await form.locator('#'+field).fill(value)
    }
    await form.locator('.ant-select').click()
    await page.locator('.ant-select-item-option').filter({hasText:'Desk editor'}).click()
    const submit=form.locator('button[type=submit]')
    await submit.click()
    await form.locator('.ant-form-item-explain-error').first().filter({hasText:'sign-in identifier'}).waitFor()
    async function signal(step){
        const response=await fetch(fixture+'/'+step,{method:'POST',signal:AbortSignal.timeout(20000)})
        assert.equal(response.status,200)
        assert.equal((await response.json()).step,step)
    }
    await signal('phone')
    await form.locator('#username').fill('author_2')
    async function post(status){
        const result=page.waitForResponse(r=>r.url().endsWith('/roles/members')&&r.request().method()==='POST')
        await submit.click()
        const response=await result
        assert.equal(response.status(),status)
        return response.json()
    }
    assert.ok(Object.hasOwn((await post(422)).errors,'phone'))
    await signal('stale')
    await form.locator('#phone').fill('+8613800000002')
    const uid=(await post(201)).data.id
    assert.ok(uid)
    await form.waitFor({state:'hidden'})
    assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false)
    async function login(identifier,status){
        const api=first+'/api/admin/v1/'
        const context=await request.newContext({extraHTTPHeaders:{Accept:'application/json'}})
        try {
            const csrf=(await (await context.get(api+'session')).json()).data.csrf_token
            const response=await context.post(api+'login',{headers:{'X-CSRF-TOKEN':csrf},data:{login:identifier,password}})
            assert.equal(response.status(),status)
            const me=await context.get(api+'me')
            if(status===200)assert.equal((await me.json()).data.id,uid)
            else assert.equal(me.status(),401)
        }finally{await context.dispose()}
    }
    await login(email,401)
    await login('author_2',401)
    await login('+8613800000002',200)
    await signal('configured')
    for(const id of [email,'author_2','+8613800000002'])await login(id,200)
}finally{
    await browser.close()
}
