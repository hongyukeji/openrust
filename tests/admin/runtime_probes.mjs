import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [,,origin] = process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser = await chromium.launch()
try {
    const errors = []
    const {page} = await signIn(browser,errors,origin,'admin@example.test',390)
    await page.goto(origin+'/admin/web3-status')
    await page.locator('#tool_connection').fill('local')
    await page.locator('form#tool button[type=submit]').click()
    await page.getByText('网络 ID 匹配',{exact:true}).waitFor()
    await page.goto(origin+'/admin/evm-wallet-vanity')
    await page.getByText('evm:wallet:vanity',{exact:true}).waitFor()
    assert.equal(await page.locator('form#tool').count(),0)
    await page.goto(origin+'/admin/tinker-status')
    await page.locator('#tool_operation').click()
    await page.locator('.ant-select-item-option-content:visible').filter({hasText:'检查 Artisan 调用'}).click()
    await page.locator('form#tool button[type=submit]').click()
    await page.getByText('执行成功',{exact:true}).waitFor()
    await page.goto(origin+'/admin/grpc-status')
    await page.locator('#tool_target').fill('ready')
    await page.locator('form#tool button[type=submit]').click()
    await page.getByText('可服务',{exact:true}).waitFor()
    assert.deepEqual(errors,[])
} finally {
    await browser.close()
}
