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
    await page.goto(origin + '/admin/search-indexes')
    for (const [name,label] of [['target','Scout fixture'],['mode','清空后重新导入']]) {
        await page.locator('#tool_' + name).click()
        await page.locator('.ant-select-item-option-content:visible').filter({hasText:label}).click()
    }
    const [reply] = await Promise.all([
        page.waitForResponse('**/pages/search-indexes/submit'),
        page.locator('form#tool button[type=submit]').click(),
    ])
    assert.equal(reply.status(), 200)
    await page.getByText(/^批次 [a-z0-9-]+$/).waitFor()
    assert.deepEqual(errors, [])
} finally {
    await browser.close()
}
