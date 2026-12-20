// 入口由 Rust 宿主提供，各阶段使用独立浏览器上下文。
import assert from 'node:assert/strict'
import {join} from 'node:path'
import {readFileSync} from 'node:fs'
import {createRequire} from 'node:module'
const {chromium, expect:checks} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_TEST || 'playwright/test')
const expect = checks.configure({timeout:10000})
const [,,phase,base,output,record] = process.argv
const {origin, hostname} = new URL(base)
assert.equal(hostname,'localhost')
const browser = await chromium.launch()
const visible = async (page,css)=>expect(page.locator(css)).toBeVisible()
const rows = async items => new Set(await Promise.all((await items.all()).map(async item=>Math.round((await item.boundingBox()).y))))
async function snapshot(page,name,width){
    await page.waitForLoadState('networkidle')
    await page.screenshot({path:join(output,name+'-'+width+'.png'),animations:'disabled'})
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),name+' '+width)
}
async function login(page,name,password='admin-session-fixture') {
    await page.locator('[autocomplete=username]').fill(name+'@example.test')
    await page.locator('[autocomplete=current-password]').fill(password)
    await page.keyboard.press('Enter')
}
async function enter(width,name){
    const page = await browser.newPage({viewport:{width,height:900},locale:'zh-CN'})
    page.setDefaultTimeout(10000)
    await page.goto(base+'?locale=zh-Hans')
    if(name){
        await login(page,name)
        await visible(page,'.workspace')
    }
    return page
}
async function preview(width){
    const p = await enter(width, 'admin')
    await expect(p.locator('.legend a').first()).toBeVisible()
    await snapshot(p,'dashboard',width)
    await visible(p,'.last-login a')
    const ring=await p.locator('.distribution-body > .ring').boundingBox()
    assert.ok(ring && Math.abs(ring.width-ring.height)<1)
    await p.goto(base+'/roles?tab=members')
    await expect(p.locator('.member-grid tr[data-row-key]').first()).toBeVisible()
    if(width>=1200){
        await visible(p,'.member-tree')
        const buttons=p.locator('.member-buttons button')
        assert.ok(await buttons.count()>=2)
        assert.equal((await rows(buttons)).size,1)
    } else await expect(p.locator('.member-tree')).toBeHidden()
    await snapshot(p,'users',width)
    const toggle=p.locator('.member-expand')
    const filter=p.locator('.member-group-filter')
    if(width<768){
        await expect(toggle).toHaveAccessibleName('筛选')
        await toggle.click()
        await expect(filter).toBeVisible()
        await toggle.click()
        await expect(filter).toBeHidden()
    } else {
        await expect(toggle).toBeHidden()
        await expect(filter).toBeVisible()
    }
    await p.goto(base+'/articles?edit=new')
    await p.locator('input#title').fill('周末手记 ｜ 从河岸走到老街')
    await p.getByRole('button',{name:'正文'}).click()
    await p.getByRole('textbox',{name:'正文'}).fill('## 初夏的城市漫步\n\n从河岸到老街，记录沿途的小店与街景。')
    await snapshot(p,'editor',width)
    await expect(p.locator('.editor-actions button[type=submit]')).toBeInViewport({ratio:1})
    await p.close()
}
async function appearance(){
    const p=await browser.newPage({viewport:{width:1440,height:900},locale:'en-US',colorScheme:'light'})
    p.setDefaultTimeout(10000)
    await p.goto(base+'?locale=en&tab=preferences')
    const prefs=p.locator('form:has(.personal-layout)')
    const rail=p.locator('.rail')
    const tabs=p.locator('.page-tabs')
    const crumb=p.locator('header .ant-breadcrumb')
    const night=p.locator('.ant-app.dark')
    const dark=prefs.getByText('Dark mode',{exact:true})
    const reset=prefs.getByRole('button',{name:'Restore defaults'})
    async function change(name,first=false){
        if(!first){
            await p.locator('header .personal').click()
            await p.getByText('Sign out',{exact:true}).click()
            await visible(p,'[autocomplete=username]')
        }
        await login(p,name)
        await visible(p,'.personal-layout')
        await expect(p.locator('.personal-name')).toHaveText(name==='admin'?'管理员':'作者')
    }
    async function defaults(){
        await expect(night).toHaveCount(0)
        await expect(tabs).toBeVisible()
        await expect(crumb).toBeVisible()
        await expect(rail).toHaveCSS('width','220px')
        await expect(p.locator('.rail .ant-menu-dark').first()).toBeVisible()
    }
    async function custom(){
        await expect(night).toBeVisible()
        await expect(tabs).toHaveCount(0)
        await expect(crumb).toHaveCount(0)
        await expect(rail).toHaveCSS('width','64px')
    }
    await p.evaluate(()=>{
        localStorage.setItem('openrust.admin.accent./admin.1','#00a870')
        localStorage.setItem('openrust.admin.theme./other.2','dark')
    })
    await change('admin',true)
    await expect(p.locator('.ant-app')).toHaveCSS('--accent','#00a870')
    await defaults()
    await dark.click()
    const toggles=prefs.getByRole('switch')
    await expect(toggles).toHaveCount(3)
    for(const el of await toggles.all()) await el.click()
    await p.locator('header .crumbs>button').click()
    await custom()
    await p.reload()
    await expect(prefs).toBeVisible()
    await custom()
    await change('author')
    await expect(p.locator('.ant-app')).not.toHaveCSS('--accent','#00a870')
    await defaults()
    await prefs.getByText('Top menu',{exact:true}).click()
    await visible(p,'.top-layout')
    await change('admin')
    await custom()
    await reset.click()
    await defaults()
    await change('author')
    await visible(p,'.top-layout')
    await reset.click()
    await defaults()
    assert.equal(await p.evaluate(()=>localStorage.getItem('openrust.admin.accent./admin.1')),null)
    assert.equal(await p.evaluate(()=>localStorage.getItem('openrust.admin.theme./other.2')),'dark')
    await p.addInitScript(()=>Object.defineProperty(window,'localStorage',{
        get(){throw new DOMException('Storage unavailable','SecurityError')}
    }))
    const account=/\/api\/admin\/v1\/me(?:\?.*)?$/
    let release
    const pending = new Promise(resolve=>{release=resolve})
    await p.route(account,route=>release(route),{times:1})
    const [held]=await Promise.all([pending,p.reload()])
    await visible(p,'.workspace')
    await expect(prefs).toHaveCount(0)
    await held.continue()
    await expect(prefs).toBeVisible()
    await dark.click()
    await expect(night).toBeVisible()
    await p.reload()
    await expect(prefs).toBeVisible()
    await defaults()
}

async function fresh(width){
    const p=await enter(width,'admin')
    const cards=p.locator('.metrics>a')
    await expect(cards).toHaveCount(6)
    await snapshot(p,'first-login',width)
    assert.equal((await rows(cards)).size,width===1440?1:3)
    await p.goto(base+'/roles?tab=members')
    await visible(p,'.member-grid')
    await expect(p.locator('.member-grid tr[data-row-key]')).toHaveCount(0)
    await snapshot(p,'empty-users',width)
    await p.close()
}
async function author(width){
    const p=await enter(width,'author')
    await snapshot(p,'author-home',width)
    const link=p.locator('.start-resource')
    await expect(link).toContainText('博客草稿')
    await link.click()
    await expect(p).toHaveURL(/\/blog-articles\?.*edit=new/)
    await p.locator('input#title').fill('雨后初晴，沿江步行指南')
    await p.locator('#summary').fill('从老码头到滨江公园，全程约三公里。')
    await p.locator('textarea:visible').first().fill('从清晨的渡口出发，沿着江岸向北走。')
    await expect(p.locator('.editor-actions button[type=submit]')).toBeInViewport({ratio:1})
    await snapshot(p,'author-blog',width)
    await p.close()
}
async function readOnly(){
    const p=await enter(1440,'author')
    await visible(p,'.distribution .more')
    await expect(p.locator('.start-resource')).toHaveCount(0)
}
async function restarted(){
    const p=await enter(1440)
    await expect(p.locator('#admin')).toHaveAttribute('data-logo','/logo.png')
    assert.deepEqual(await (await p.request.get(origin+'/logo.png')).body(),readFileSync(join(output,'public','logo.png')))
    const password='Temporary-Admin9!'
    await login(p,'admin',password)
    await visible(p,'.workspace')
    const title='复核站点标识'
    await expect(p.getByText(title,{exact:true}).first()).toBeVisible()
    async function read(path){
        const res=await p.request.get(origin+'/api/admin/v1/'+path,{headers:{Accept:'application/json'}})
        assert.equal(res.status(),200,path)
        return (await res.json()).data
    }
    assert.equal((await read('settings/website')).values.name,'山海书局')
    assert.equal((await read('settings/ui_brand')).values.title,'山海编辑部')
    assert.equal((await read('todos/'+record)).title,title)
    for(const event of ['admin.api.settings.website.update','admin.api.settings.ui_brand.update','admin.api.password.update']){
        const {items}=await read('audit?event='+event)
        assert.ok(items.some(r=>r.event===event && r.status===204))
        for(const secret of [password,'admin-session-fixture']) assert.ok(!JSON.stringify(items).includes(secret))
    }
}
try {
    switch(phase){
        case 'preview': for(const w of [1440,390,1024,768]) await preview(w); break
        case 'appearance': await appearance(); break
        case 'fresh': for(const w of [1440,390]) await fresh(w); break
        case 'author': for(const w of [1440,390]) await author(w); break
        case 'readonly': await readOnly(); break
        case 'restart': await restarted(); break
        default: throw Error(phase)
    }
    console.log('后台布局通过',phase)
} finally {
    await browser.close()
}
