// 仅本地开发者可看额外路由信息和自己具备权限的接口。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {readFile} from 'node:fs/promises'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const origin of [first,second])assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const a=await signIn(browser,errors,first,'admin@example.test',390)
    const b=await signIn(browser,errors,second,'admin@example.test',1280)
    const role=(await a.send('POST','roles',{name:'Route readers',abilities:['admin.access','admin.routes.view']},201)).data.id
    await a.send('PUT','roles/'+role+'/users/2',{},204)
    const other=await signIn(browser,errors,second,'m2@example.test',390)
    await other.send('GET','dashboard/api-docs',undefined,403)
    const list=(await other.send('GET','dashboard/routes',undefined,200)).data
    assert.ok(list.length>0&&list.every(row=>!('handler' in row)&&!('middleware' in row)))
    const docs=(await a.send('POST','roles',{name:'Docs readers',abilities:['admin.access','admin.docs.view']},201)).data.id
    await a.send('PUT','roles/'+docs+'/users/2',{},204)
    const limited=(await other.send('GET','dashboard/api-docs',undefined,200)).data
    assert.equal(limited.paths['/dashboard/routes'].get['x-ability'],'admin.routes.view')
    assert.equal(limited.paths['/dashboard/system'],undefined)
    assert.equal(limited.components.schemas.AdminMember,undefined)
    assert.ok(limited.components.schemas.ApiError)
    assert.equal(limited.paths['/roles'],undefined)
    for(const [client,origin] of [[a,first],[b,second]]){
        const {page}=client
        await page.context().grantPermissions(['clipboard-read','clipboard-write'])
        await page.goto(origin+'/admin?tab=page-T03&locale=en')
        await page.getByRole('combobox',{name:'Method',exact:true}).click()
        await page.locator('.ant-select-item-option[title="GET"]').click()
        await page.getByRole('combobox',{name:'Module',exact:true}).click()
        await page.locator('.ant-select-item-option[title="admin"]').click()
        await page.getByRole('textbox',{name:'Path',exact:true}).fill('dashboard/routes')
        const route=page.locator('.ant-table-row').filter({hasText:'admin.api.routes'})
        await route.waitFor()
        await route.locator('.ant-typography-copy').click()
        const uri=await page.evaluate(()=>navigator.clipboard.readText())
        assert.ok(uri.endsWith('/dashboard/routes'))
        await route.getByRole('link',{name:'API docs'}).click()
        const drawer=page.locator('.ant-drawer-body pre')
        await drawer.waitFor()
        const op=JSON.parse(await drawer.innerText())
        assert.equal(op['x-ability'],'admin.routes.view')
        assert.ok(op.responses['200']&&op.responses['403'])
        await page.keyboard.press('Escape')
        await drawer.waitFor({state:'hidden'})
        const file=page.waitForEvent('download')
        await page.getByRole('button',{name:'Download contract'}).click()
        const download=await file
        assert.equal(download.suggestedFilename(),'admin.json')
        const contract=JSON.parse(await readFile(await download.path(),'utf8'))
        const response=await client.send('GET','dashboard/api-docs',undefined,200)
        assert.deepEqual(contract,response.data)
    }
    await other.send('GET','dashboard/api-console',undefined,403)
    const consoleRole=(await a.send('POST','roles',{name:'Debug access',abilities:['admin.access','admin.console.view']},201)).data.id
    await a.send('PUT','roles/'+consoleRole+'/users/2',{},204)
    const own=(await other.send('GET','dashboard/api-console',undefined,200)).data
    assert.ok(own.paths['/dashboard/routes'].get)
    assert.equal(own.paths['/roles'],undefined)
    for(const [client,origin,width] of [[a,first,390],[b,second,1280]]){
        const {page}=client
        await page.goto(origin+'/admin?tab=page-T05&locale=en')
        await page.getByRole('combobox',{name:'Method',exact:true}).click()
        await page.locator('.ant-select-item-option[title="POST"]').click()
        await page.getByRole('textbox',{name:'Path',exact:true}).fill('/roles')
        const row=page.locator('.ant-table-row').filter({has:page.getByText('/roles',{exact:true})})
        await row.getByRole('button',{name:'View',exact:true}).click()
        const drawer=page.locator('.ant-drawer-body')
        const submit=drawer.getByRole('button',{name:'Send request'})
        const fields=drawer.getByLabel('JSON body')
        const name='Local probe '+width
        await fields.fill(JSON.stringify({name,abilities:['admin.access']}))
        let writes=0
        page.on('request',req=>{if(req.method()==='POST'&&new URL(req.url()).pathname.endsWith('/roles'))writes++})
        await drawer.getByLabel('Path and query parameters').fill('{"_method":"DELETE"}')
        const confirm=page.locator('.ant-popconfirm-buttons .ant-btn-primary')
        await submit.click()
        await confirm.click()
        await drawer.getByText('Check parameters and body',{exact:true}).waitFor()
        assert.equal(writes,0)
        await drawer.getByLabel('Path and query parameters').fill('{}')
        await drawer.locator('.ant-typography-copy').click()
        const example=await page.evaluate(()=>navigator.clipboard.readText())
        assert.ok(example.startsWith('POST /roles')&&!example.includes(name)&&!example.includes('admin.access'))
        await submit.click()
        await page.locator('.ant-popconfirm-buttons button').first().click()
        assert.equal(writes,0)
        await submit.click()
        const response=page.waitForResponse(r=>r.request().method()==='POST'&&new URL(r.url()).pathname.endsWith('/roles'))
        await confirm.click()
        const saved=await response
        assert.equal(saved.status(),201)
        const id=(await saved.json()).data.id
        await drawer.locator('pre[aria-label="Response"]').filter({hasText:/ms/}).waitFor()
        assert.equal(writes,1)
        const roles=(await b.send('GET','roles',undefined,200)).data
        assert.ok(roles.some(row=>row.id===id&&row.name===name))
    }
    // 停留在已打开的调试页，另一副本撤销调试权后不能再发送业务请求。
    const page=other.page
    // 目录别名要求菜单管理权。按实际授权的面板地址访问调试台。
    await page.goto(second+'/admin?tab=page-T05&locale=en')
    await page.getByText('Access denied',{exact:true}).waitFor()
    await page.goto(second+'/admin?tab=api-console&locale=en')
    await page.getByRole('textbox',{name:'Path',exact:true}).fill('dashboard/routes')
    const row=page.locator('.ant-table-row').filter({has:page.getByText('/dashboard/routes',{exact:true})})
    await row.getByRole('button',{name:'View',exact:true}).click()
    const submit=page.locator('.ant-drawer-body').getByRole('button',{name:'Send request'})
    let reads=0
    page.on('request',req=>{if(new URL(req.url()).pathname.endsWith('/dashboard/routes'))reads++})
    await submit.click()
    await page.locator('pre[aria-label="Response"]').filter({hasText:'/dashboard/routes'}).waitFor()
    assert.equal(reads,1)
    await a.send('DELETE','roles/'+consoleRole+'/users/2',undefined,204)
    await submit.click()
    await page.locator('.ant-drawer-body .ant-alert-error').waitFor()
    assert.equal(reads,1)
    await other.send('GET','dashboard/api-console',undefined,403)
    assert.deepEqual(errors,[])
}finally{await browser.close()}
