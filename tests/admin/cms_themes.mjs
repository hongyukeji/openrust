// 通过真实会话执行站点级动作，两个独立浏览器上下文分别核对后台操作和公开页。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const origin = 'http://localhost:' + Number(process.argv[2])
const api = origin + '/api/admin/v1/'
const browser = await chromium.launch()
try {
    const admin = await browser.newPage()
    const visitor = await browser.newPage()
    const session = await admin.request.get(api+'session')
    assert.equal(session.status(), 200)
    const login = await admin.request.post(api+'login', {
        headers:{'X-CSRF-Token':(await session.json()).data.csrf_token, Accept:'application/json'},
        data:{email:'admin@example.test', password:'admin-session-fixture'},
    })
    assert.equal(login.status(),200)
    const headers = {'X-CSRF-Token':(await login.json()).data.csrf_token, Accept:'application/json'}
    for (const [theme,revision] of [['journal',1],['studio',2],['journal',3]]) {
        if (revision > 1) {
            const response = await admin.request.post(api+'cms-themes/1/actions/activate', {
                headers, data:{versions:{1:revision-1},theme},
            })
            assert.equal(response.status(),200,await response.text())
        }
        for (const width of [390,1440]) {
            await visitor.setViewportSize({width,height:844})
            for (const path of ['/cms','/cms/event']) {
                const response = await visitor.goto(origin+path)
                assert.equal(response.status(),200)
                assert.match(response.headers()['cache-control'],/no-store/)
                assert.equal(await visitor.locator('style[data-cms-theme]').getAttribute('data-cms-theme'),theme)
                assert.equal(await visitor.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth),true)
                if(path === '/cms'){
                    assert.equal(await visitor.locator('.index article').count(),2)
                    assert.equal(await visitor.locator('.index').evaluate(el=>getComputedStyle(el).display),theme==='studio'?'grid':'block')
                } else {
                    assert.equal(await visitor.title(),'event')
                    assert.equal(await visitor.locator('link[rel=canonical]').getAttribute('href'),'http://localhost/cms/event')
                    assert.equal(await visitor.locator('meta[name=description]').getAttribute('content'),'Text & <copy>')
                    assert.equal(await visitor.locator('.copy').innerText(),'Approved copy')
                }
            }
            console.log(theme,revision,width,'PASS')
        }
    }
} finally {
    await browser.close()
}
