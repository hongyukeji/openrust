// 同一浏览器切换身份，验证个人偏好与操作日志均以当前账号为准。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {DatabaseSync} from 'node:sqlite'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,path]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
const api=origin+'/api/admin/v1/'
const db=new DatabaseSync(path,{timeout:5000})
const browser=await chromium.launch()
try {
    db.exec(`INSERT INTO users(name,email,password) SELECT 'Peer','other@example.test',password FROM users WHERE id=1;
INSERT INTO admin_role_users(role_id,user_id) SELECT role_id,2 FROM admin_role_users WHERE user_id=1;`)
    const context=await browser.newContext({locale:'en-US',viewport:{width:1440,height:930}})
    const http=context.request
    const page=await context.newPage()
    page.setDefaultTimeout(7000)
    const errors=[]
    page.on('console',msg=>{if(msg.type()==='error'&&/Cannot update|Maximum update depth/.test(msg.text()))errors.push(msg.text())})
    page.on('pageerror',e=>errors.push(e.message))
    const prefs=page.locator('form:has(.personal-layout)')
    const prefUrl=origin+'/admin?locale=en&tab=preferences'
    const open=async email=>{
        await page.goto('about:blank')
        await context.clearCookies()
        const session=(await (await http.get(api+'session')).json()).data
        const reply=await http.post(api+'login',{headers:{'X-CSRF-TOKEN':session.csrf_token},
            data:{email,password:'admin-session-fixture'}})
        assert.equal(reply.status(),200)
        await page.goto(prefUrl)
        await prefs.waitFor()
        return {'X-CSRF-TOKEN':(await reply.json()).data.csrf_token}
    }
    const toggle=name=>prefs.getByRole('switch',{name,exact:true})
    const check=async (name,enabled)=>{
        assert(await prefs.getByRole('radio',{name,exact:true}).isChecked())
        for(const label of ['Tab bar','Breadcrumbs']){
            assert.equal(await toggle(label).getAttribute('aria-checked'),String(enabled))
        }
        for(const selector of ['.page-tabs','header .ant-breadcrumb']){
            await page.locator(selector).waitFor({state:enabled?'visible':'hidden'})
        }
    }
    const admin='admin@example.test'
    const headers=await open(admin)
    const fullscreen=page.locator('button.screen-toggle')
    await fullscreen.click()
    await page.waitForFunction(()=>document.fullscreenElement===document.documentElement)
    await fullscreen.click()
    await page.waitForFunction(()=>!document.fullscreenElement)
    async function language(current,label,expected){
        await page.getByRole('button',{name:current,exact:true}).click()
        await page.locator('.ant-dropdown:visible').getByText(label,{exact:true}).click()
        await prefs.getByText(expected,{exact:true}).waitFor()
    }
    await language('English','简体中文','资源表格密度')
    await language('简体中文','繁體中文','資源表格密度')
    await language('繁體中文','English','Resource table density')
    await check('Standard',true)
    await prefs.getByText('Dark mode',{exact:true}).click()
    await page.locator('.ant-app.dark').waitFor()
    await prefs.getByText('Compact',{exact:true}).click()
    for(const label of ['Tab bar','Breadcrumbs'])await toggle(label).click()
    await check('Compact',false)
    await page.reload()
    await prefs.waitFor()
    await check('Compact',false)
    const reply=await http.post(api+'blog-articles',{headers,data:{title:'Personal timeline',content:'News'}})
    assert.equal(reply.status(),201)
    await page.goto(origin+'/admin/forum-topics?locale=en')
    await page.locator('.resource-grid .ant-table-small').waitFor()
    const activity=origin+'/admin?locale=en&tab=recent'
    const record=page.locator('tr').filter({has:page.locator('[title="admin.api.blog-articles.store"]')})
    const details=page.getByRole('dialog')
    await page.goto(activity)
    await record.getByRole('button',{name:'View',exact:true}).click()
    assert.match(await details.innerText(),/Device platform/)
    const source=details.locator('a[href*="/blog-articles"]')
    await source.click()
    await page.getByText('Personal timeline',{exact:true}).first().waitFor()
    const grid=page.locator('.resource-grid')
    await grid.locator('.ant-table-small').waitFor()
    await grid.locator('.anticon-column-height').click()
    await page.locator('.ant-dropdown:visible .ant-dropdown-menu-item').first().click()
    await grid.locator('.ant-table-small').waitFor({state:'detached'})
    await page.goto(prefUrl)
    await prefs.waitFor()
    await check('Spacious',false)
    await open('other@example.test')
    await check('Standard',true)
    await page.goto(activity)
    await page.locator('.audit-filters').waitFor()
    await page.locator('tr [title="admin.api.login"]').first().waitFor()
    assert.equal(await record.count(),0)
    assert.deepEqual((await (await http.get(api+'me/activity?module=blog-articles')).json()).data.items,[])
    await open(admin)
    await check('Spacious',false)
    await prefs.getByRole('button',{name:'Restore defaults'}).click()
    await check('Standard',true)
    await page.reload()
    await prefs.waitFor()
    await check('Standard',true)
    assert.equal(await page.locator('.ant-app.dark').count(),0)
    db.exec("DELETE FROM admin_role_permissions WHERE ability='blog.article.view_any'")
    await page.setViewportSize({width:390,height:840})
    await page.goto(activity)
    await record.getByRole('button',{name:'View',exact:true}).click()
    await details.waitFor()
    assert.equal(await source.count(),0)
    assert.equal((await http.get(api+'blog-articles')).status(),403)
    assert.deepEqual(errors,[])
    console.log('Personal density, navigation, reset, activity link, account isolation and revocation PASS')
} finally {
    db.close()
    await browser.close()
}
