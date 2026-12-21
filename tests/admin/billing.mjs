import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [,,origin] = process.argv
assert.equal(new URL(origin).hostname, '127.0.0.1')
const browser = await chromium.launch()
try {
    for (const check of [
        {pageName: 'pay-orders', width: 390, action: '对账', reference: 'payment-1', amount: '150'},
        {pageName: 'cashier-billing', width: 1440, action: '查看账单', reference: 'subscriber-1', invoice: 'in_fixture', amount: '1234 usd'},
    ]) {
        const errors = []
        const {page} = await signIn(browser, errors, origin, 'admin@example.test', check.width)
        await page.goto(origin + '/admin/' + check.pageName)
        await page.locator('#tool_operation').click()
        await page.locator('.ant-select-item-option-content:visible').filter({hasText:check.action}).click()
        await page.locator('#tool_reference').fill(check.reference)
        if (check.invoice) await page.locator('#tool_invoice').fill(check.invoice)
        const [result] = await Promise.all([
            page.waitForResponse('**/pages/' + check.pageName + '/submit'),
            page.locator('form#tool button[type=submit]').click(),
        ])
        assert.equal(result.status(), 200)
        await page.locator('[role=status]').getByText(check.amount, {exact:true}).first().waitFor()
        assert.doesNotMatch(await page.locator('main').innerText(), /provider-fixture-must-not-render|private\.example|sk_test_/)
        assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1))
        assert.deepEqual(errors, [])
    }
} finally {
    await browser.close()
}
