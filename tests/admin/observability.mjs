import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [,,origin,reference] = process.argv
assert.equal(new URL(origin).hostname, '127.0.0.1')
const browser = await chromium.launch()
try {
    const errors = []
    const {page} = await signIn(browser, errors, origin, 'admin@example.test', 390)
    await page.goto(origin + '/admin/log-events')
    await page.getByText('近期 Pail 事件', {exact:true}).waitFor()
    await page.getByText(/HTTP · WARNING/).first().waitFor()
    await page.getByText('请求 ' + reference, {exact:true}).first().waitFor()
    assert.doesNotMatch(await page.locator('body').innerText(), /private-fixture-body-302|operational-fixture/)
    await page.goto(origin + '/admin')
    const pulse = page.getByRole('link', {name:'Pulse', exact:true})
    await pulse.waitFor()
    assert.equal(new URL(await pulse.getAttribute('href'), origin).pathname, '/pulse')
    assert.deepEqual(errors, [])
} finally {
    await browser.close()
}
