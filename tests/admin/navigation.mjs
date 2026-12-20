import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {setTimeout as wait} from 'node:timers/promises'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [ , ,server,fixture,screenshot]=process.argv
for (const address of [server,fixture]) assert.equal(new URL(address).hostname,'127.0.0.1')
const origin='http://localhost:'+new URL(server).port
const path=href=>new URL(href,origin).pathname

async function eventually(check,label){
    const start=Date.now()
    while (!await check()) {
        assert.ok(Date.now()-start<5000,label)
        await wait(40)
    }
}
const count=(locator,n)=>eventually(async()=>await locator.count()===n,locator+' 数量应为 '+n)
async function api(action){
    const response=await fetch(fixture+'/'+action,{method:'POST',signal:AbortSignal.timeout(30000)})
    assert.equal(response.status,200)
    return response.json()
}
async function links(page){
    const rail=page.locator('.rail')
    const titles=rail.locator('.ant-menu-submenu-title')
    await titles.first().waitFor({state:'visible'})
    for(const item of await titles.all()){
        if(await item.getAttribute('aria-expanded')!=='true') await item.click()
        await eventually(async()=>await item.getAttribute('aria-expanded')==='true','菜单未展开')
    }
    const entries=await rail.locator('.ant-menu-item a').evaluateAll(as=>as.map(a=>[a.getAttribute('href'),a.textContent]))
    const urls=entries.map(([href])=>href)
    const paths=new Set(urls.map(path))
    assert.ok(urls.every(url=>url.startsWith('/admin')&&!url.includes('tab=page-')&&!url.includes('preview')))
    for(const slug of ['blog-articles','blog-tags','blog-categories','forum-topics','roles','organization','audit','settings','menus','media']){
        assert.ok(paths.has('/admin/'+slug),slug)
    }
    assert.equal(new Set(urls).size,entries.length)
    assert.ok(entries.length>=30)
    return entries
}

async function changes(page,entries){
    const [href]=entries.find(([url])=>path(url)==='/admin/blog-tags')
    await page.locator('.rail .ant-menu-item a[href="'+href+'"]').click()
    await page.getByRole('button',{name:'新增',exact:true}).click()
    const name=page.locator('input#name')
    const draft='Keep this draft'
    await name.fill(draft)
    await page.waitForURL('**/blog-tags?**per_page=20*')
    const original=page.url()
    await page.keyboard.press('Escape')
    const confirm=page.locator('.ant-modal-confirm:visible')
    await eventually(async()=>(await confirm.textContent()).includes('放弃未保存的更改'),'缺少关闭提示')
    await confirm.locator('.ant-btn-default').click()
    await count(confirm,0)
    assert.equal(await name.inputValue(),draft)
    const messages=[]
    page.once('dialog',async dialog=>{
        messages.push(dialog.message())
        await dialog.dismiss()
    })
    await Promise.all([page.waitForEvent('dialog'),page.evaluate(()=>history.back())])
    await eventually(()=>page.url()===original,'取消后页面变化')
    assert.equal(await name.inputValue(),draft)
    assert.deepEqual(messages,['放弃未保存的更改？'])
    page.once('dialog',dialog=>dialog.accept())
    await page.evaluate(()=>history.back())
    await count(page.locator('.metrics>a'),6)
    await count(name,0)
}
async function restore(page,entries){
    assert.equal((await api('seed')).created,16)
    const [href,label]=entries.find(([url])=>path(url)==='/admin/blog-articles')
    const [topics]=entries.find(([url])=>path(url)==='/admin/forum-topics')
    await page.goto(origin+href+'&search=Tab+state&min[id]=1&sort=-id')
    const rows=page.locator('.resource-grid tr[data-row-key]')
    await count(rows,16)
    await page.waitForLoadState('networkidle')
    await links(page)
    await page.evaluate(()=>{
        history.replaceState(history.state,'',location.href+'&unknown=private&record=123')
        scrollTo(0,140)
    })
    await page.waitForFunction(()=>scrollY===140)
    await page.locator('.rail a[href="'+topics+'"]').click()
    await page.waitForURL('**/forum-topics?**per_page=20*')
    const [storage,article]=await page.evaluate(()=>{
        const key=Object.keys(sessionStorage).find(k=>k.startsWith('openrust.admin.grids.'))
        const saved=JSON.parse(sessionStorage[key])
        const grid=saved.find(p=>p.key==='blog-articles')
        const original={...grid}
        grid.query+='&unknown=private&edit=new&tab=members'
        saved.push({key:'removed-resource',query:'search=hidden',scroll:10})
        sessionStorage[key]=JSON.stringify(saved)
        return [key,original]
    })
    assert.equal(article.scroll,140)
    assert.doesNotMatch(article.query,/private|record/)
    await page.reload()
    const tab=page.locator('.page-tabs').getByRole('tab',{name:label,exact:true})
    await tab.click()
    await count(rows,16)
    await page.waitForFunction(()=>scrollY===140)
    const query=new URL(page.url()).searchParams
    for(const [key,value] of Object.entries({search:'Tab state','min[id]':'1',sort:'-id'}))assert.deepEqual(query.getAll(key),[value])
    for(const key of ['unknown','edit','tab','record'])assert.equal(query.has(key),false)
    assert.doesNotMatch(await page.evaluate(k=>sessionStorage[k],storage),/removed-resource/)
    await tab.locator('..').locator('.ant-tabs-tab-remove').click()
    await count(tab,0)
    assert.doesNotMatch(await page.evaluate(k=>sessionStorage[k]||'',storage),/blog-articles/)
    await page.reload()
    await page.waitForURL('**/forum-topics?**per_page=20*')
    await page.locator('.resource-grid').waitFor({state:'visible'})
    await links(page)
    await page.locator('.rail a[href="'+href+'"]').click()
    const {total}=await api('total')
    assert.ok(total>16)
    await count(rows,Math.min(total,20))
    assert.ok(!page.url().includes('search='))
}
async function sweep(page){
    const errors=[]
    page.on('pageerror',error=>errors.push(error.message))
    page.on('response',response=>{
        if(response.status()>=400) errors.push([response.status(),response.url()])
    })
    page.setDefaultTimeout(10000)
    const dashboard=origin+'/admin?locale=zh-Hans'
    await page.goto(dashboard)
    await page.locator('[autocomplete=username]').fill('admin@example.test')
    await page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    await page.keyboard.press('Enter')
    await count(page.locator('.metrics>a'),6)
    const entries=await links(page)
    await changes(page,entries)
    await restore(page,entries)
    await page.goto(dashboard)
    await count(page.locator('.metrics>a'),6)
    await links(page)
    for(const width of [1440,390]){
        await page.setViewportSize({width,height:900})
        for(const [href,label] of entries){
            if(width===1440) await page.locator('.rail .ant-menu-item a[href="'+href+'"]').click()
            else assert.equal((await page.goto(origin+href)).status(),200,href)
            const body=page.locator('main.page-body')
            await eventually(async()=>await body.getAttribute('aria-label')===label,href)
            await page.waitForLoadState('networkidle')
            await count(body.locator('.ant-skeleton:visible,.ant-spin-spinning:visible'),0)
            await eventually(async()=>/\S/.test(await body.innerText()),href)
            assert.equal(await body.locator('.ant-alert-error,.ant-result-error,.ant-result-403').count(),0,href)
            assert.deepEqual(errors,[],href)
            assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),href)
            console.log(width,href,label,'PASS')
        }
    }
}

const browser=await chromium.launch()
try{
    const page=await browser.newPage({viewport:{width:1440,height:900},locale:'zh-CN'})
    try{
        await sweep(page)
    }catch(error){
        await page.screenshot({path:screenshot})
        throw error
    }
}finally{
    await browser.close()
}
