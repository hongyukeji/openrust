// 三种浏览器访问同一真实预览。用新的预览和独立登录会话验证旧页面撤权。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {webkit,chromium,firefox,expect,devices}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_TEST||'playwright/test')
const [,,base,fixture]=process.argv
assert.equal(new URL(base).hostname,'localhost')
const exact={exact:true}
const text=(el,name)=>el.getByText(name,exact)
const button=(el,name,exact=false)=>el.getByRole('button',{name,exact})
const dialog=page=>page.getByRole('dialog')
const noOverflow=async page=>assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
async function response(page,pattern,status,action){
    const [reply]=await Promise.all([page.waitForResponse(pattern),action()])
    assert.equal(reply.status(),status,reply.url())
    return reply
}
async function navigation(page,mobile){
    await page.evaluate(()=>{
        window.adminHeader=document.querySelector('.workspace > header')
        window.loginFlashed=false
        new MutationObserver(records=>{
            for(const record of records)for(const node of record.addedNodes){
                if(node.matches?.('.login')||node.querySelector?.('.login'))window.loginFlashed=true
            }
        }).observe(document.body,{subtree:true,childList:true})
    })
    if(mobile)await page.locator('.crumbs button').click()
    const menu=page.locator(mobile?'.nav-drawer':'aside')
    await menu.locator('a[href*="tab=members"]').click()
    await expect(page.locator('.member-grid')).toBeVisible()
    await expect(page.locator('main')).toHaveCount(1)
    await expect(page.locator('main h1')).toHaveCount(0)
    await expect(page.locator('.member-grid .ant-pro-table-list-toolbar-title')).toHaveCount(0)
    if(mobile)await expect(menu).toBeHidden()
    await page.goBack()
    await expect(text(page,'Built-in administrator')).toBeVisible()
    await page.goForward()
    await expect(page.locator('.member-grid')).toBeVisible()
    await page.keyboard.press('Control+k')
    await expect(dialog(page)).toHaveCount(1)
    const search=dialog(page).getByRole('textbox')
    await expect(search).toBeFocused()
    await search.fill('roles')
    await search.press('ArrowDown')
    await search.press('Escape')
    await expect(dialog(page)).toBeHidden()
    assert.equal(await page.evaluate(()=>performance.getEntriesByType('resource')
        .filter(entry=>new URL(entry.name).pathname.endsWith('/admin/admin.js')).length),1)
    await page.goBack()
    await expect(text(page,'Built-in administrator')).toBeVisible()
    assert.ok(await page.evaluate(()=>window.adminHeader===document.querySelector('.workspace > header')&&!window.loginFlashed))
}
async function dashboard(page){
    await page.goto(base+'?locale=en')
    const widget=page.locator('[data-widget="briefing"]')
    await expect(widget).toContainText('审核提示')
    await expect(widget.locator('admin-editor')).toHaveText('编辑账号 1')
    const legend=page.locator('.legend a').first()
    await expect(legend).toBeVisible()
    await page.route('**/service/admin/v1/schemas/briefing?locale=en',route=>route.fulfill({status:503,json:{message:'Widget unavailable'}}))
    await page.reload()
    await expect(widget.locator('.ant-alert-error')).toBeVisible()
    await page.unroute('**/service/admin/v1/schemas/briefing?locale=en')
    await expect(legend).toBeVisible()
    const count=Number(await legend.locator('strong').innerText())
    await page.locator('.chart-tools label').last().click()
    await expect(page.locator('.bars .ant-progress').first()).toBeVisible()
    await page.evaluate(()=>{window.adminHeader=document.querySelector('.workspace > header')})
    const filtered=await response(page,'**/service/admin/v1/articles?*filter*',200,()=>legend.click())
    assert.equal((await filtered.json()).meta.total,count)
    await expect(page.locator('.resource-grid')).toBeVisible()
    assert.ok(await page.evaluate(()=>window.adminHeader.isConnected))
    await page.goBack()
    await expect(page.locator('.bars')).toBeVisible()
    const rows=await response(page,'**/service/admin/v1/articles?*',200,()=>page.locator('.metrics a[href*="/articles"]').click())
    assert.ok((await rows.json()).meta.total>=0)
    assert.ok(!rows.url().includes('filter'))
    await expect(page.locator('.resource-grid')).toBeVisible()
}
async function shelves(page,name){
    await page.goto(base+'/shelves?locale=en')
    const shelf=page.locator('tr[data-row-key="1"]')
    await expect(shelf).toContainText('展示柜')
    await expect(page.locator('[data-slot="header"] admin-editor')).toHaveText('编辑账号 1')
    await expect(page.locator('[data-slot="toolbar"]')).toContainText('可批量改名')
    await button(shelf,'View',true).click()
    const detail=page.locator('[data-slot="detail"]')
    await expect(detail).toContainText('<em>只读</em>')
    await expect(detail.locator('em')).toHaveCount(0)
    await expect(page.locator('[data-slot="record"]')).toContainText('展示柜 · 版本 1')
    await page.keyboard.press('Escape')
    await expect(detail).toBeHidden()
    await button(shelf,'Add subcategory').click()
    const drawer=dialog(page)
    await expect(drawer).toContainText('展示柜')
    await expect(drawer.locator('[data-slot="create"]')).toContainText('请确认上级目录')
    const title='子类-'+name
    await drawer.locator('input#title').fill(title)
    await response(page,'**/service/admin/v1/shelves',201,()=>button(drawer,'Save').click())
    const children=page.locator('tr.ant-table-row-level-1')
    const child=children.filter({hasText:title})
    await expect(text(child,title)).toBeVisible()
    await button(child,'修改名称').click()
    const submit=()=>drawer.locator('button[type=submit]').click()
    await response(page,'**/actions/rename',422,submit)
    await expect(drawer.locator('.ant-form-item-explain-error')).toBeVisible()
    await drawer.locator('input#new_title').fill('改名-'+title)
    await response(page,'**/actions/rename',200,submit)
    await expect(text(child,'改名-'+title)).toBeVisible()
    await button(shelf,'Add subcategory').click()
    const second='另一项-'+name
    await drawer.locator('input#title').fill(second)
    await button(drawer,'Save').click()
    for(const row of [child,children.filter({hasText:second})])await row.getByRole('checkbox').check()
    await button(page,'Selected records').click()
    await page.getByRole('menuitem',{name:'修改名称'}).click()
    const common='批量-'+name
    await drawer.locator('input#new_title').fill(common)
    const changed=await response(page,'**/bulk/rename',200,submit)
    const {ids}=(await changed.json()).data
    assert.equal(ids.length,2)
    await expect(text(children,common)).toHaveCount(2)
    const [record]=ids
    await button(page.locator('tr[data-row-key="'+record+'"]'),'Edit',true).click()
    const pending=drawer.locator('input#title')
    await expect(drawer.locator('[data-slot="edit"]')).toContainText('修改仅对当前目录生效')
    await pending.fill('尚未提交')
    const api=new URL(page.url()).origin+'/service/admin/v1'
    const url=api+'/shelves/'+record
    const current=(await (await page.request.get(url)).json()).data
    const token=(await (await page.request.get(api+'/session')).json()).data.csrf_token
    const other=await page.request.patch(url,{data:{title:'另一位编辑',versions:{[record]:current.revision}},
        headers:{'X-CSRF-TOKEN':token,'X-OpenRust-Admin':'1',Accept:'application/json'}})
    assert.equal(other.status(),200)
    await response(page,'**/shelves/'+record,409,()=>button(drawer,'Save').click())
    await expect(pending).toHaveValue('尚未提交')
    assert.equal((await (await page.request.get(url)).json()).data.title,'另一位编辑')
    page.once('dialog',d=>d.accept())
}
async function articles(page,mobile){
    for(const [path,label] of [['organization','التعيينات'],['media','رفع ملف'],['menus','المجموعة']]){
        const reply=await response(page,'**/service/admin/v1/'+path+'*',200,()=>page.goto(base+'/'+path+'?locale=ar'))
        assert.ok('data' in await reply.json())
        await expect(text(page,label).first()).toBeVisible()
        await expect(page.locator('html')).toHaveAttribute('dir','rtl')
        if(mobile){
            await expect(page.locator('aside')).toHaveCSS('width','0px')
            await noOverflow(page)
        }
    }
    const list=locale=>response(page,'**/service/admin/v1/articles?*',200,()=>page.goto(base+'/articles?locale='+locale))
    assert.ok((await (await list('ar')).json()).meta.total>=0)
    await noOverflow(page)
    await button(page,'استيراد من Excel').click()
    await expect(dialog(page)).toContainText('الحد الأقصى لحجم الملف 2 MiB')
    await expect(text(dialog(page),'title, content')).toHaveAttribute('dir','ltr')
    assert.ok((await (await list('en')).json()).meta.total>=0)
    if(!mobile){
        const query=page.locator('.ant-pro-table-search').getByRole('textbox')
        await query.fill('absent-wireframe-test')
        await query.press('Enter')
        await page.waitForURL('**/*search=absent-wireframe-test*')
        await page.reload({waitUntil:'networkidle'})
        await expect(query).toHaveValue('absent-wireframe-test')
        await expect(page.locator('.ant-table-placeholder')).toBeVisible()
    }
    const create=button(page,'Create',true)
    if(mobile)await create.tap()
    else await create.click()
    const title=page.getByRole('textbox',{name:'标题'})
    await expect(title).toBeVisible()
    await title.fill('文章分步预览')
    await button(page,'正文').click()
    const body=page.getByRole('textbox',{name:'正文'})
    await expect(body).toBeVisible()
    const markdown='## 编辑预览\n\n**内容**'
    await body.fill(markdown)
    await expect(body).toHaveValue(markdown)
    await text(page,'Preview').click()
    await expect(page.getByRole('heading',{name:'编辑预览'})).toBeVisible()
    await text(page,'Write').click()
    await expect(body).toHaveValue(markdown)
    assert.ok(page.url().includes('edit=new'))
    page.once('dialog',d=>d.accept())
    await button(page,'Records',true).click()
    await expect(create).toBeVisible()
    assert.ok(!page.url().includes('edit='))
}
async function check(browser,name,model){
    const page=await browser.newPage(model?devices[model]:{})
    const errors=[]
    page.on('pageerror',error=>errors.push(error.message))
    page.setDefaultTimeout(8000)
    await page.goto(base+'/roles?locale=en',{waitUntil:'networkidle'})
    const email=page.locator('[autocomplete=username]')
    await email.click()
    await email.pressSequentially('admin@example.test')
    await page.keyboard.press('Tab')
    const password=page.locator('[autocomplete=current-password]')
    await expect(password).toBeFocused()
    await expect(email).toHaveValue('admin@example.test')
    await password.fill('admin-session-fixture')
    await page.keyboard.press('Enter')
    await expect(text(page,'Built-in administrator')).toBeVisible()
    await navigation(page,model)
    if(!model){
        await expect(page.locator('aside')).toHaveCSS('width','220px')
        await expect(page.locator('.workspace > header')).toHaveCSS('height','56px')
        await expect(page.locator('.page-tabs')).toHaveCSS('height','40px')
        await page.locator('.crumbs button').click()
        await expect(page.locator('aside')).toHaveCSS('width','64px')
        await page.locator('.crumbs button').click()
    }
    await button(page,'Find a page').click()
    const search=dialog(page).getByRole('textbox')
    await expect(search).toBeFocused()
    await search.fill('articles')
    await expect(dialog(page).getByRole('link')).toHaveCount(1)
    await page.keyboard.press('Escape')
    await expect(dialog(page)).toBeHidden()
    const create=button(page,'Create · Role')
    if(model)await create.tap()
    else{
        await create.focus()
        await page.keyboard.press('Enter')
    }
    const drawer=dialog(page)
    await expect(text(drawer,'Permissions')).toBeVisible()
    await button(drawer,'Save').click()
    await expect(drawer.locator('.ant-form-item-explain-error').first()).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(drawer).toBeHidden()
    await dashboard(page)
    await shelves(page,name)
    await articles(page,model)
    assert.deepEqual(errors,[])
    await page.close()
}

async function members(browser){
    assert.equal(new URL(fixture).hostname,'127.0.0.1')
    async function step(action){
        const reply=await fetch(fixture+'/'+action,{method:'POST',signal:AbortSignal.timeout(15000)})
        assert.equal(reply.status,200)
        return reply.json()
    }
    const {path}=await step('grant')
    async function login(name,target){
        const page=await browser.newPage({viewport:{width:390,height:844}})
        page.setDefaultTimeout(8000)
        await page.goto(base+'/'+target,{waitUntil:'networkidle'})
        await page.locator('[autocomplete=username]').fill(name+'@example.test')
        await page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
        await page.keyboard.press('Enter')
        return page
    }
    const admin=await login('admin','roles?locale=en&tab=members')
    const search=admin.getByRole('searchbox')
    await search.fill('no-such-account')
    await search.press('Enter')
    await expect(admin.locator('.ant-empty')).toBeVisible()
    await search.fill('10')
    await search.press('Enter')
    await expect(admin.locator('tbody tr')).toHaveCount(1)
    await expect(admin.locator('tbody')).toContainText('editor')
    await noOverflow(admin)
    await button(admin,'Edit',true).click()
    const grant=dialog(admin).locator('.member-role').filter({hasText:'发布复验'})
    async function change(action){
        await button(grant,action,true).click()
        await response(admin,'**/admin/v1/'+path,204,()=>admin.locator('.ant-popconfirm .ant-btn-primary').click())
    }
    await change('Add')
    const editor=await login('editor','articles?locale=en')
    const publish=button(editor,'发布',true).first()
    await expect(publish).toBeVisible()
    await change('Remove')
    await expect(button(grant,'Add',true)).toBeVisible()
    await publish.click()
    await response(editor,'**/articles/1/actions/publish',403,()=>editor.locator('.ant-popconfirm .ant-btn-primary').click())
    await change('Add')
    await step('draft')
    await editor.close()
    await admin.close()
    await step('cleanup')
}
for(const [engine,model] of [[webkit,'iPhone 13'],[chromium,'Pixel 5'],[firefox,null]]){
    const browser=await engine.launch()
    try{
        await check(browser,engine.name(),model)
        if(engine===chromium)await members(browser)
        console.log(engine.name(),browser.version(),model||'desktop','PASS')
    }finally{
        await browser.close()
    }
}
