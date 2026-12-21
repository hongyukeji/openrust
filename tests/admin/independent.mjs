// 在无后台界面制品的站点运行独立页面，接口和静态文件均由宿主提供。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [,,port,gate] = process.argv
const base = 'http://localhost:' + Number(port)
assert.equal(new URL(gate).hostname,'127.0.0.1')
const browser = await chromium.launch()
try {
    const page = await browser.newPage({viewport:{width:390,height:844}})
    page.setDefaultTimeout(8_000)
    const errors = []
    page.on('pageerror', error => { errors.push(error.message); console.error(error.message) })
    const api = []
    page.on('request', request => api.push(new URL(request.url()).pathname))
    const action = async (name,path,status) => {
        const [response] = await Promise.all([
            page.waitForResponse(res => res.url() === base+'/api/admin/v1/'+path && res.request().method()==='POST'),
            page.getByRole('button',{name}).click(),
        ])
        assert.ok(await response.request().headerValue('x-csrf-token'))
        assert.equal(response.status(),status,path)
        return response
    }
    const message = text => page.getByText(text,{exact:true}).waitFor()
    const login = async () => {
        await page.getByLabel('邮箱').fill('writer@example.test')
        await page.getByLabel('密码').fill('admin-session-fixture')
        await action('登录','login',200)
        await message('可以开始编辑')
        assert.deepEqual(await page.locator('option').evaluateAll(xs=>xs.map(x=>x.value).sort()),['blog-articles','forum-topics'])
        assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    }
    await page.goto(base+'/editor.html')
    await login()
    // 浏览器同源校验与缺少来源信息时的令牌校验是两条不同路径。
    const collection = base+'/api/admin/v1/blog-articles'
    const unverified = await page.request.post(collection,{
        headers:{Accept:'application/json'}, data:{title:'No token',content:'Must not be written'},
    })
    assert.equal(unverified.status(),403)
    assert.equal(unverified.headers()['x-csrf-error'],'token-mismatch')
    const sameOrigin = await page.evaluate(async () => (await fetch('/api/admin/v1/blog-articles',{
        method:'POST', headers:{'Content-Type':'application/json',Accept:'application/json'},
        body:JSON.stringify({title:'',content:'Invalid title'}),
    })).status)
    assert.equal(sameOrigin,422)
    await page.getByLabel('栏目').selectOption('blog-articles')
    await page.getByLabel('正文').fill('Body')
    const invalid = await action('保存草稿','blog-articles',422)
    const error = (await invalid.json()).errors.title[0]
    assert.ok(error)
    await message(error)
    assert.equal(await page.getByLabel('正文').inputValue(),'Body')
    await page.getByLabel('标题').fill('Release notes')
    await action('保存草稿','blog-articles',201)
    await message('已保存 Release notes')
    await action('退出','logout',204)
    await message('请登录')
    assert.equal(await page.evaluate(async () => (await fetch('/api/admin/v1/me',{headers:{Accept:'application/json'}})).status),401)
    await page.setViewportSize({width:1280,height:800})
    await login()
    await page.getByLabel('栏目').selectOption('forum-topics')
    await page.getByLabel('标题').fill('Discussion')
    await page.getByLabel('正文').fill('Question')
    await action('保存草稿','forum-topics',201)
    await message('已保存 Discussion')
    assert.ok((await fetch(gate+'/revoke',{method:'POST'})).ok)
    await page.getByLabel('标题').fill('Revoked')
    await action('保存草稿','forum-topics',403)
    await message('访问权限已变更')
    assert.equal(await page.getByLabel('标题').isVisible(),false)
    assert.equal(await page.getByLabel('正文').inputValue(),'')
    assert.equal(await page.locator('option').count(),0)
    assert.ok(!api.some(path=>path.startsWith('/vendor/admin/') || path.startsWith('/api/admin/v1/schemas')))
    assert.deepEqual(errors,[])
    console.log('Standalone browser, guest, login, menus, validation, drafts, logout and revocation PASS')
} finally {
    await browser.close()
}
