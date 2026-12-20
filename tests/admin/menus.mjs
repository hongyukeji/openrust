// 只访问本地测试服务。外链由浏览器在本地应答，核对独立标签与来源隔离。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
const api=origin+'/api/admin/v1/'
const browser=await chromium.launch()
try {
    const page=await browser.newPage({locale:'en-US',viewport:{width:1440,height:950}})
    page.setDefaultTimeout(7000)
    const errors=[]
    page.on('pageerror',e=>errors.push(e.message))
    const http=page.request
    const session=(await (await http.get(api+'session')).json()).data
    const login=await http.post(api+'login',{headers:{'X-CSRF-TOKEN':session.csrf_token},
        data:{email:'admin@example.test',password:'admin-session-fixture'}})
    assert.equal(login.status(),200)
    const headers={'X-CSRF-TOKEN':(await login.json()).data.csrf_token}
    const links=async()=> (await (await http.get(api+'menus')).json()).data.filter(i=>i.resource.startsWith('link:'))
    const initial=await links()
    assert.deepEqual(initial.map(i=>i.resource),['link:docs','link:site'])
    assert(initial.every(i=>i.unplaced))
    const [docs,site]=initial
    assert.equal(site.href,'/')
    const endpoint='https://docs.example.test/manual'
    assert.equal(docs.href,endpoint)
    const put=async(items,original,status)=>{
        const result=await http.put(api+'menus',{headers,data:{items,original}})
        assert.equal(result.status(),status)
    }
    for(const href of ['//evil.test','javascript:alert(1)','https://unlisted.example.test/','/other']){
        await put([{...docs,href,unplaced:false}],[docs],422)
    }
    await put([{...docs,unplaced:false}],undefined,422)
    await put([{...docs,resource:'link:unknown'}],[docs],403)
    const location=origin+'/admin?locale=en&tab=page-U05'
    await page.goto(location)
    const editor=page.locator('.menu-editor')
    const add=async label=>{
        await editor.getByRole('combobox',{name:'Add link'}).click()
        await page.locator('.ant-select-dropdown:visible').getByText(label,{exact:true}).click()
        await editor.getByRole('button',{name:'Remove link'}).waitFor()
    }
    const save=async()=>{
        const [reply]=await Promise.all([
            page.waitForResponse(r=>r.url()===api+'menus'&&r.request().method()==='PUT'),
            editor.locator('button[type=submit]').click()
        ])
        assert.equal(reply.status(),204)
    }
    await add('Reference')
    await editor.locator('input[aria-label="Localized label"]').fill('Manual')
    assert.equal(await editor.locator('output').innerText(),'Manual')
    await add('Visit site')
    await save()
    assert.equal((await links()).find(i=>i.resource==='link:docs').options.labels.en,'Manual')
    await put(initial,initial,409)
    await page.reload()
    const leaf=label=>editor.locator('.ant-tree-title').filter({hasText:new RegExp('^'+label+'$')})
    const source=leaf('Visit site')
    const target=leaf('Reference')
    await source.scrollIntoViewIfNeeded()
    await target.scrollIntoViewIfNeeded()
    await source.dragTo(target,{targetPosition:{x:8,y:1}})
    await save()
    assert.deepEqual((await links()).map(i=>i.resource),['link:site','link:docs'])
    await page.goto(origin+'/admin?locale=en')
    const rail=page.locator('aside.rail')
    await rail.locator('.ant-menu-submenu-title').filter({hasText:'Content'}).first().click()
    const manual=rail.getByRole('link',{name:'Manual',exact:true})
    await manual.waitFor()
    assert.equal(await manual.getAttribute('href'),endpoint)
    assert.equal(await manual.getAttribute('rel'),'noopener noreferrer')
    const website=rail.getByRole('link',{name:'Visit site',exact:true})
    assert.equal(await website.getAttribute('href'),'/')
    await page.context().route('https://docs.example.test/**',route=>route.fulfill({contentType:'text/html',body:'<p>Local fixture</p>'}))
    const popup=async link=>{
        const [tab]=await Promise.all([page.context().waitForEvent('page'),link.click()])
        await tab.waitForLoadState('domcontentloaded')
        assert(await tab.evaluate(()=>window.opener===null))
        const url=tab.url()
        await tab.close()
        return url
    }
    assert.equal(await popup(manual),endpoint)
    assert.equal(await popup(website),origin+'/')
    await page.goto(location)
    await editor.getByRole('combobox',{name:'Node type'}).click()
    await page.locator('.ant-select-dropdown:visible').getByText('External link',{exact:true}).click()
    await leaf('Reference').click()
    assert.equal(await leaf('Visit site').count(),0)
    await editor.getByRole('button',{name:'Remove link'}).click()
    await save()
    assert((await links()).find(i=>i.resource==='link:docs').unplaced)
    const directory=async()=>{
        const response=await (await http.get(api+'menus?pages=1')).json()
        assert.equal(response.menu_depth,6)
        assert.equal(new Set(response.data.map(m=>m.resource)).size,response.data.length)
        return new Map(response.data.map(m=>[m.resource,m]))
    }
    const before=await directory()
    for(const key of ['roles','@groups','@members','@permissions','@companies','@positions','@assignments','blog-articles','forum-topics'])assert(before.has(key),key)
    const member=before.get('@members')
    await put([{resource:'@unknown',label:'Unknown'}],undefined,403)
    await page.reload()
    await leaf(member.label).click()
    await editor.locator('form .ant-select-auto-complete input').fill('Editorial')
    await editor.locator('input[aria-label="Localized label"]').fill('Editors')
    const levels=editor.getByRole('combobox',{name:'Subfolders (up to 5, press Enter to add)'})
    const path=['Content','Community','People','Team','Accounts']
    for(const label of path){
        await levels.fill(label)
        await levels.press('Enter')
    }
    await save()
    const after=await directory()
    const moved=after.get('@members')
    assert.deepEqual(moved.subgroups,path)
    assert.equal(moved.group,'Editorial')
    for(const key of ['roles','@groups','@permissions'])assert.deepEqual(after.get(key),before.get(key))
    await put([{...moved,subgroups:[...path,'Deep']}],[moved],422)
    await put([{...moved,subgroups:[...path.slice(0,3),'Editorial']}],[moved],422)
    await put([member],[member],409)
    await page.goto(origin+'/admin?locale=en&tab=page-U01')
    await page.locator('.member-grid').waitFor()
    await rail.getByRole('link',{name:'Editors',exact:true}).waitFor()
    for(const label of ['Editorial',...path]){
        await rail.locator('.ant-menu-submenu-selected > .ant-menu-submenu-title').filter({hasText:label}).first().waitFor()
    }
    assert.equal(await rail.getByRole('link',{name:'User management',exact:true}).count(),0)
    await put([{...moved,options:{hidden:true}}],[moved],204)
    await page.reload()
    await page.locator('.workspace').waitFor()
    assert.equal(await rail.getByRole('link',{name:'Editors',exact:true}).count(),0)
    assert.equal((await http.get(api+'roles/members')).status(),200)
    await put([member],[(await directory()).get('@members')],204)
    await page.goto(origin+'/admin?locale=en&tab=page-U01')
    await page.locator('.member-grid').waitFor()
    await rail.getByRole('link',{name:'User management',exact:true}).waitFor()
    console.log('Independent pages, nested group, alias, hidden, reset and stale updates PASS')
    console.log('Approved links, route resolution, preview, drag, popup isolation and remove PASS')
    assert.deepEqual(errors,[])
} finally {
    await browser.close()
}
