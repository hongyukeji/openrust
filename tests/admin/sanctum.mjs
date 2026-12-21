// 后台只负责链接，所有凭据检查及令牌生命周期均由宿主处理。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium, expect, request} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_TEST || 'playwright/test')
const origin = process.argv[2]
assert.equal(new URL(origin).hostname, '127.0.0.1')
const browser = await chromium.launch()
const client = await request.newContext({baseURL:origin})
try {
    const page = await browser.newPage({viewport:{width:1280,height:900}})
    const failures = []
    page.on('response', r => {if(r.status()>=400) failures.push([r.status(),new URL(r.url()).pathname])})
    await page.goto(origin+'/admin')
    const api = origin + await page.locator('[data-api]').getAttribute('data-api')
    const session = async () => (await (await page.request.get(api+'/session')).json()).data
    const before = await session()
    assert.equal(before.host_methods.api_tokens,undefined)
    const password = 'long-password-123'
    const post = (path,data,csrf) => page.request.post(origin+path,{data,headers:{'X-CSRF-TOKEN':csrf,Accept:'application/json'}})
    assert.equal((await post(before.login,{email:'device@example.test',password},before.csrf_token)).status(),200)
    const after = await session()
    assert.equal(after.allowed,true)
    assert.equal(after.host_methods.api_tokens,'/user/api-tokens')
    await page.reload()
    await page.locator('button.personal').click({timeout:7000})
    const link = page.locator('.account-menu a[href="/user/api-tokens"]')
    await expect(link).toHaveCount(1)
    const [tokens] = await Promise.all([page.waitForEvent('popup'),link.click()])
    await tokens.waitForURL(origin+'/user/api-tokens')
    await expect(tokens.locator('#device_name')).toBeVisible()
    assert.equal((await post('/user/confirm-password',{password},after.csrf_token)).status(),201)
    assert.equal((await post('/user/api-tokens',{device_name:'blocked',abilities:['admin:all']},after.csrf_token)).status(),422)
    await tokens.locator('#device_name').fill('reader')
    await tokens.locator('input[value="account:read"]').check()
    const [issued] = await Promise.all([
        tokens.waitForResponse(r=>r.url()===origin+'/user/api-tokens'&&r.request().method()==='POST'),
        tokens.locator('form:has(#device_name) button[type=submit]').click()
    ])
    assert.equal(issued.status(),201)
    assert.match(issued.headers()['cache-control'],/no-store/)
    const bearer = await tokens.locator('#new-token').textContent()
    assert.ok(bearer.includes('|'))
    const read = async path => (await client.get(path,{headers:{Authorization:'Bearer '+bearer,Accept:'application/json'}})).status()
    assert.equal(await read('/api/token-me'),200)
    assert.equal(await read('/api/user/tokens'),403)
    await tokens.goto(origin+'/user/api-tokens')
    await expect(tokens.locator('#new-token')).toHaveCount(0)
    assert.ok(!(await tokens.content()).includes(bearer))
    const item = tokens.locator('fieldset').filter({hasText:'reader'})
    await expect(item).toContainText('account:read')
    await item.locator('button[type=submit]').click()
    await expect(item).toHaveCount(0)
    assert.equal(await read('/api/token-me'),401)
    assert.equal((await session()).allowed,true)
    assert.deepEqual(failures,[])
} finally {
    await client.dispose()
    await browser.close()
}
