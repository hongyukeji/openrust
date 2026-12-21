import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [,,base] = process.argv
assert.equal(new URL(base).hostname, '127.0.0.1')
const browser = await chromium.launch()
try {
    for (const width of [390, 1440]) {
        const errors = []
        const {page, send} = await signIn(browser, errors, base, 'admin@example.test', width)
        const {data: pages} = await send('GET', 'dashboard/pages', undefined, 200)
        assert.equal(pages.length, 56)
        const runtimeReads = {
            B03: '/api/admin/v1/blog-comments',
            J03: '/api/admin/v1/audit/risks',
            J04: '/api/admin/v1/audit/exceptions',
            M01: '/api/admin/v1/roles/members',
        }
        for (const {id, connected, target} of pages) {
            assert.ok(connected, id)
            const route = new URL('/admin', base)
            route.searchParams.set('tab', 'page-'+id)
            route.searchParams.set('locale', 'en')
            const read = runtimeReads[id] && page.waitForResponse(response =>
                response.request().method() === 'GET'
                && new URL(response.url()).pathname === runtimeReads[id], {timeout:8000})
            assert.equal((await page.goto(route.href)).status(), 200, id)
            if (read) assert.equal((await read).status(), 200, id)
            try {
                await page.waitForFunction(key => history.state?.adminPage === key, target, {timeout:8000})
                const body = page.locator('main.page-body')
                await body.waitFor()
                await page.waitForFunction(() => {
                    const node = document.querySelector('main.page-body')
                    return node && !node.querySelector('.ant-skeleton, .ant-spin-spinning')
                        && node.innerText.trim().length > 0
                }, undefined, {timeout:8000})
                assert.equal(await body.locator('.ant-alert-error').count(), 0)
                if (id === 'M01') {
                    const member = body.locator('.member-grid tbody tr').filter({hasText:'Reader'})
                    const [devices] = await Promise.all([
                        page.waitForResponse(response => new URL(response.url()).pathname === '/api/admin/v1/roles/members/2/devices'),
                        member.getByRole('button').last().click(),
                    ])
                    assert.equal(devices.status(), 200)
                    assert.ok((await devices.json()).data.items.length > 0)
                    await page.locator('.member-devices .ant-collapse-item-active .team-devices').waitFor()
                }
            } catch (error) {
                const details = await page.locator('main.page-body').innerText({timeout:2000}).catch(() => '')
                throw new Error(id+' ('+width+'px) '+page.url()+' '+details, {cause:error})
            }
            assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), id+' '+width+'px')
        }
        assert.deepEqual(errors, [])
        console.log('实际目录入口 '+pages.length+' 项，宽度 '+width+' PASS')
        await page.context().close()
    }
} finally {
    await browser.close()
}
