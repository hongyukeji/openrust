import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [,,origin] = process.argv
assert.equal(new URL(origin).hostname, '127.0.0.1')
const browser = await chromium.launch()
try {
    const errors = []
    const {page} = await signIn(browser, errors, origin, 'admin@example.test', 390)
    await page.goto(origin + '/admin/ai-providers')
    await page.getByText(/bedrock · fixture-anthropic/).waitFor()
    await page.goto(origin + '/admin/ai-gateway')
    await page.getByText(/每日 100 输出 Token · 单次 32 输出 Token/).waitFor()
    await page.getByText(/HTTP 400/).waitFor()
    await page.getByText(/输入 5 · 输出 6/).waitFor()
    assert.doesNotMatch(await page.locator('main').innerText(), /fixture-secret|operator fixture prompt/)
    assert.deepEqual(errors, [])
} finally {
    await browser.close()
}
