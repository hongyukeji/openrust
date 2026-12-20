// 同一浏览器会话修改本人资料，并核对改密后新旧凭据的实际结果。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {DatabaseSync} from 'node:sqlite'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,path]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
const api=origin+'/api/admin/v1/'
const db=new DatabaseSync(path,{timeout:5000})
const browser=await chromium.launch()
try {
    const page=await browser.newPage({locale:'en-US',viewport:{width:390,height:840}})
    page.setDefaultTimeout(10000)
    const errors=[]
    page.on('pageerror',e=>errors.push(e.message))
    const http=page.request
    async function login(password) {
        const session=(await (await http.get(api+'session')).json()).data
        return http.post(api+'login',{headers:{'X-CSRF-TOKEN':session.csrf_token},data:{email:'admin@example.test',password}})
    }
    const password='admin-session-fixture'
    const next='New-admin-fixture-78!'
    assert.equal((await login(password)).status(),200)
    await page.goto(origin+'/admin?locale=en&tab=profile')
    const name=page.locator('main #name')
    await name.fill('  Editor  ')
    async function save(endpoint,method,status) {
        const [response]=await Promise.all([
            page.waitForResponse(r=>r.url()===api+endpoint&&r.request().method()===method),
            page.getByRole('button',{name:'Save',exact:true}).click()
        ])
        assert.equal(response.status(),status)
        return response
    }
    await save('me/profile','PATCH',204)
    await page.locator('.account-header strong').filter({hasText:'Editor'}).waitFor()
    assert.equal(db.prepare('SELECT name FROM users WHERE id=1').get().name,'Editor')
    const profile=(await (await http.get(api+'me/profile')).json()).data
    assert.equal(profile.name,'Editor')
    for(const key of ['phone','username','profile_url','verification_url']) assert(!(key in profile))
    await page.goto(origin+'/admin?locale=en&tab=password')
    const editor=page.locator('form').filter({has:page.locator('#password_confirmation')})
    await editor.locator('#current_password').fill('wrong-password')
    await editor.locator('#password').fill(next)
    await editor.locator('#password_confirmation').fill(next)
    const failed=await save('me/password','PUT',422)
    const message=await failed.text()
    for(const secret of [next,password,'wrong-password'])assert(!message.includes(secret))
    assert.equal((await http.get(api+'me')).status(),200)
    await editor.locator('#current_password').fill(password)
    await save('me/password','PUT',204)
    await page.locator('[autocomplete=username]').waitFor()
    assert.equal((await http.get(api+'me')).status(),401)
    assert.equal((await login(password)).status(),401)
    assert.equal((await login(next)).status(),200)
    assert.deepEqual(errors,[])
    console.log('本人资料、密码证明、敏感字段、失效凭据与重新登录通过')
} finally {
    await browser.close()
    db.close()
}
