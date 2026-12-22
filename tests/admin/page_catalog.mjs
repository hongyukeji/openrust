import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [,,base] = process.argv
assert.equal(new URL(base).hostname, '127.0.0.1')
const personalPages = [
    {id:'P01', tab:'profile', selector:'#name'},
    {id:'P02', tab:'password', selector:'#current_password'},
    {id:'P03', selector:'.my-devices'},
    {id:'P04', path:'/admin/todos', selector:'.resource-grid'},
    {id:'P05', tab:'recent', selector:'.audit-filters'},
    {id:'P06', tab:'preferences', selector:'.personal-layout'},
    {id:'P07', path:'/admin/notifications', selector:'input[name=type], input#type'},
]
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
        assert.ok(pages.every(page => page.connected))
        const bookmarks = pages.map(({id,target}) => ({id,target,tab:'page-'+id}))
        for (const {id, target, tab, path, selector} of [...bookmarks, ...personalPages]) {
            const route = new URL(path ?? '/admin', base)
            if (tab) route.searchParams.set('tab', tab)
            route.searchParams.set('locale', 'en')
            const read = runtimeReads[id] && page.waitForResponse(response =>
                response.request().method() === 'GET'
                && new URL(response.url()).pathname === runtimeReads[id], {timeout:8000})
            assert.equal((await page.goto(route.href)).status(), 200, id)
            if (read) assert.equal((await read).status(), 200, id)
            try {
                const body = page.locator('main.page-body')
                if (id === 'P03') {
                    await page.locator('button.personal').click()
                    await page.getByRole('link', {name:'Signed-in devices', exact:true}).click()
                }
                if (selector) await body.locator(selector).waitFor()
                else await page.waitForFunction(key => history.state?.adminPage === key, target, {timeout:8000})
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
            console.log(`R7 页面 ${id} ${width}px HTTP=200 内容就绪，无错误面板及横向溢出`)
        }
        await send('GET', 'dashboard/pages/unknown', undefined, 404)
        const unknown = new URL('/admin?locale=en&tab=page-unknown', base)
        assert.equal((await page.goto(unknown.href)).status(), 200)
        await page.locator('main.page-body .ant-alert-warning').waitFor()
        console.log(`R7 页面 L03 ${width}px 未知书签显示警告，目录接口=404`)
        await send('POST', 'logout', {}, 204)
        await send('GET', 'me', undefined, 401)
        const revoked = new URL('/admin?locale=en&tab=page-W01', base)
        assert.equal((await page.goto(revoked.href)).status(), 200)
        const username = page.locator('[autocomplete=username]')
        const password = page.locator('[autocomplete=current-password]')
        await username.waitFor()
        assert.equal(await page.locator('.workspace').count(), 0)
        console.log(`R7 页面 L02 ${width}px 退出后旧入口回到登录，身份请求=401`)
        await username.fill('admin@example.test')
        await password.fill('incorrect-fixture-password')
        const [denied] = await Promise.all([
            page.waitForResponse(response => response.request().method() === 'POST'
                && new URL(response.url()).pathname === '/api/admin/v1/login'),
            password.press('Enter'),
        ])
        assert.equal(denied.status(), 401)
        await username.waitFor()
        assert.equal(await page.locator('.workspace').count(), 0)
        console.log(`R7 页面 L01 ${width}px 登录表单可操作，错误凭据=401`)
        assert.deepEqual(errors, [])
        console.log(`实际目录入口 ${pages.length} 项、个人入口 ${personalPages.length} 项，宽度 ${width} PASS`)
        await page.context().close()
    }
} finally {
    await browser.close()
}
