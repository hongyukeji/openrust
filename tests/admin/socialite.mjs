// OAuth 回调前后分别核对站点会话和后台授权，关闭注册后再验证已关联身份。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium, expect} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_TEST || 'playwright/test')
const [,,origin,permission] = process.argv
assert.ok(['127.0.0.1', 'localhost'].includes(new URL(origin).hostname))
assert.ok(['true', 'false'].includes(permission))
const admitted = permission === 'true'
const browser = await chromium.launch()
try {
    const page = await browser.newPage({viewport: {width:390, height:820}})
    const login = p => p.locator('a[href="/auth/google/redirect?from_admin=1"]')
    async function signIn(p) {
        const [callback] = await Promise.all([
            p.waitForResponse(r => r.url().includes('/auth/google/callback?')),
            login(p).click()
        ])
        assert.equal(callback.status(), 302)
    }
    await page.goto(origin+'/admin')
    await expect(login(page)).toBeVisible()
    await expect(page.locator('a[href="/auth/github/redirect?from_admin=1"]')).toBeVisible()
    const api = origin + await page.locator('[data-api]').getAttribute('data-api')
    const session = async p => (await (await p.request.get(api+'/session')).json()).data
    const before = await session(page)
    assert.equal(before.authenticated, false)
    assert.equal(before.host_methods.forgot_password, '/forgot-password')
    await expect(page.locator('a[href="/forgot-password"]')).toBeVisible()
    assert.equal((await page.request.get(origin+'/forgot-password')).status(), 200)
    await signIn(page)
    const after = await session(page)
    assert.equal(after.authenticated, true)
    assert.equal(after.allowed, admitted)
    assert.equal(before.host_methods.api_tokens, undefined)
    assert.equal(after.host_methods.api_tokens, admitted ? '/user/api-tokens' : undefined)
    assert.notEqual(after.csrf_token, before.csrf_token)
    const me = await page.request.get(api+'/me', {headers:{Accept:'application/json'}})
    assert.equal(me.status(), admitted ? 200 : 403)
    if (admitted) {
        assert.equal((await me.json()).data.id, 1)
        const host=await page.request.get(api+'/audit?event=admin.api.login&channel=socialite')
        assert.equal(host.status(),200)
        const items=(await host.json()).data.items
        assert.equal(items.length,1)
        assert.equal(items[0].actor,'1')
        assert.equal(items[0].status,302)
        assert.match(items[0].session_ref,/^[a-zA-Z0-9]{32}$/)
        assert(!JSON.stringify(items).includes('fixture-code'))
        const url = api+'/settings/ui_security'
        const headers = {'X-CSRF-TOKEN':after.csrf_token, Accept:'application/json'}
        const policy = await page.request.get(url,{headers})
        assert.equal(policy.status(),200)
        const current = (await policy.json()).data
        assert.deepEqual(current.context.registration_routes,['register.store','user.api.register'])
        assert.equal(current.values.allow_registration,true)
        const guest = await browser.newPage()
        await guest.goto(origin+'/login')
        const register = guest.locator('a[href$="/register"]')
        await expect(register).toBeVisible()
        assert.equal((await guest.goto(origin+'/register')).status(),200)
        const data = {name:'New member',email:'public@example.test',password:'new-user-password-123',password_confirmation:'new-user-password-123'}
        const csrf = {'X-CSRF-TOKEN':await guest.locator('input[name=_token]').first().inputValue(), Accept:'application/json'}
        const change = {original:current.values,revision:current.revision,values:{allow_registration:false}}
        for (const status of [204,409]) {
            assert.equal((await page.request.patch(url,{headers,data:change})).status(),status)
        }
        assert.equal((await guest.request.post(origin+'/register',{headers:csrf,data})).status(),403)
        assert.equal((await guest.request.post(origin+'/api/admin/auth/register',{data})).status(),403)
        assert.equal((await guest.request.get(origin+'/register')).status(),403)
        await guest.goto(origin+'/login')
        await expect(register).toHaveCount(0)
        await guest.goto(origin+'/admin')
        await signIn(guest)
        assert.equal((await session(guest)).allowed,true)
        const audit = await page.request.get(api+'/audit?event=admin.api.settings.ui_security.update')
        assert.ok((await audit.json()).data.items.some(e=>e.status===204 && e.actor==='1' && e.action==='allow_registration'))
    }
    console.log('后台 OAuth 回调与授权通过', admitted)
} finally {
    await browser.close()
}
