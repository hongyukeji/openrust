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
    await page.goto(origin + '/admin/telemetry-status')
    await page.getByText('已配置追踪导出，请在收集端核对接收结果', {exact:true}).waitFor()
    await page.getByText('本进程导出失败', {exact:true}).waitFor()
    assert.doesNotMatch(await page.locator('body').innerText(), /telemetry-fixture-(header|license)/)
    assert.deepEqual(errors, [])
} finally {
    await browser.close()
}
