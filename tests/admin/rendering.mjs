import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [,,origin, inertia] = process.argv
assert.equal(new URL(origin).hostname, '127.0.0.1')
const browser = await chromium.launch()
try {
    const errors = []
    const {page} = await signIn(browser, errors, origin, 'admin@example.test', inertia === 'true' ? 1440 : 390)
    const home = await page.goto(origin + '/')
    assert.equal(home.status(), 200)
    await page.locator('body').waitFor()
    const html = await home.text()
    if (inertia === 'true') {
        const asset = html.match(/<script[^>]+src="([^"]*\/build\/[^"]+\.js)"/)
        assert.ok(asset, '宿主首页需要实际构建的 Inertia 入口')
        assert.equal((await page.request.get(new URL(asset[1],origin).href)).status(),200)
    }
    await page.goto(origin + '/admin/rendering-status')
    await page.getByText('渲染成功',{exact:true}).waitFor()
    await page.reload()
    await page.getByText(inertia === 'true' ? '可解析构建入口' : '构建入口不可用',{exact:true}).waitFor()
    assert.deepEqual(errors,[])
} finally {
    await browser.close()
}
