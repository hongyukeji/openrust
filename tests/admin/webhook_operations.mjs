import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [,,origin,mode,record] = process.argv
assert.equal(new URL(origin).hostname, '127.0.0.1')
assert.ok(['receipts', 'deliveries'].includes(mode))
const browser = await chromium.launch()
try {
    const errors = []
    const {page} = await signIn(browser, errors, origin, 'admin@example.test', mode === 'receipts' ? 390 : 1440)
    await page.goto(origin + '/admin/webhook-' + mode)
    await page.getByText(record, {exact: true}).waitFor()
    assert.doesNotMatch(await page.locator('main').innerText(), /leased-crash|route-private-key|outgoing-fixture\.invalid/)
    if (mode === 'deliveries') {
        await page.goto(origin + '/admin/webhook-endpoints')
        await page.getByText(/已启用 · 修订/).waitFor()
        assert.doesNotMatch(await page.locator('main').innerText(), /outgoing-fixture\.invalid/)
    }
    assert.deepEqual(errors, [])
} finally {
    await browser.close()
}
