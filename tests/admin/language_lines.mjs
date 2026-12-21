import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [,, origin] = process.argv
assert.equal(new URL(origin).hostname, '127.0.0.1')
const browser = await chromium.launch()
try {
    const errors = []
    const {page} = await signIn(browser, errors, origin, 'admin@example.test', 390)
    const submit = async (path) => {
        const [response] = await Promise.all([
            page.waitForResponse(`**/pages/${path}/submit`),
            page.locator('form#tool button[type=submit]').click(),
        ])
        assert.equal(response.status(), 200)
    }

    await page.goto(origin + '/admin/translation-preview')
    await page.locator('#tool_text').fill('Browser preview')
    await page.locator('#tool_target').fill('fr')
    await submit('translation-preview')
    await page.getByText('fr: Browser preview', {exact: true}).waitFor()

    for (const [operation, text, previous, expected] of [
        ['发布覆盖', 'fr: Browser preview', '', 'fr: Browser preview'],
        ['恢复默认', '', 'fr: Browser preview', 'Titre original'],
    ]) {
        await page.goto(origin + '/admin/language-lines')
        for (const [name, label] of [['key', '站点标题'], ['locale', 'Français'], ['operation', operation]]) {
            await page.locator('#tool_' + name).click()
            await page.locator('.ant-select-item-option-content:visible').filter({hasText: label}).click()
        }
        if (text) await page.locator('#tool_text').fill(text)
        if (previous) await page.locator('#tool_previous').fill(previous)
        await submit('language-lines')
        const response = await page.request.get(origin + '/headline', {headers: {'Accept-Language': 'fr'}})
        assert.equal(response.status(), 200)
        assert.equal((await response.json()).data, expected)
    }
    assert.deepEqual(errors, [])
} finally {
    await browser.close()
}
