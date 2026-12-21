// 使用测试 RP 的本机回调地址，保持登记给协议夹具的固定 HTTPS 回调不变。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium, expect} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_TEST || 'playwright/test')
const origin = process.argv[2]
assert.equal(new URL(origin).hostname, '127.0.0.1')
const browser = await chromium.launch()
try {
    const page = await browser.newPage({viewport:{width:390,height:820}})
    // 只在首跳处理协议夹具的固定域名。两次重定向都使用真实响应和同一个浏览器会话。
    await page.route(origin+'/login?from_admin=1', async route => {
        const start = await route.fetch({maxRedirects:0})
        assert.equal(start.status(),302)
        const endpoint = new URL(start.headers().location)
        assert.equal(endpoint.hostname,'127.0.0.1')
        assert.equal(endpoint.pathname,'/authorize')
        const consent = await page.request.get(endpoint.href,{maxRedirects:0})
        assert.equal(consent.status(),302)
        const callback = new URL(consent.headers().location)
        assert.equal(callback.origin+callback.pathname,'https://rp.test/callback')
        await route.fulfill({response:start,headers:{...start.headers(),location:origin+'/callback'+callback.search}})
    })
    await page.goto(origin+'/admin')
    const login=page.locator('a[href="/login?from_admin=1"]')
    await expect(login).toBeVisible()
    await expect(login).toContainText('OIDC · work')
    await expect(page.locator('input[type="password"]')).toHaveCount(0)
    const api=origin+await page.locator('[data-api]').getAttribute('data-api')
    const session=async ()=>(await (await page.request.get(api+'/session')).json()).data
    const guest=await session()
    const local=await page.request.post(api+'/login',{headers:{'X-CSRF-TOKEN':guest.csrf_token,Accept:'application/json'},data:{}})
    assert.equal(local.status(),404)
    const [response]=await Promise.all([page.waitForResponse(r=>r.url().startsWith(origin+'/callback?')),login.click()])
    assert.equal(response.status(),200)
    await page.waitForURL(origin+'/callback?*')
    const after=await session()
    assert.equal(after.allowed,true)
    assert.equal(after.authenticated,true)
    assert.notEqual(after.csrf_token,guest.csrf_token)
    console.log('后台 OIDC 独立客户端通过')
} finally {
    await browser.close()
}
