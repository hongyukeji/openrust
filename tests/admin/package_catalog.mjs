// 两个独立进程读取同一份宿主清单，面板不能写入清单或运行安装命令。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const site of [first,second])assert.equal(new URL(site).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const admin=await signIn(browser,errors,first,'admin@example.test',390)
    const desktop=await signIn(browser,errors,second,'admin@example.test',1280)
    const role=(await admin.send('POST','roles',{name:'No package access',abilities:['admin.access']},201)).data.id
    await admin.send('PUT','roles/'+role+'/users/2',{},204)
    const member=await signIn(browser,errors,second,'m2@example.test',390)
    await member.send('GET','dashboard/extensions',undefined,403)
    const access=(await admin.send('POST','roles',{name:'Package readers',abilities:['admin.access','admin.packages.view']},201)).data.id
    await admin.send('PUT','roles/'+access+'/users/2',{},204)
    await member.send('GET','dashboard/system',undefined,403)
    const snapshot=(await member.send('GET','dashboard/extensions',undefined,200)).data
    assert.deepEqual((await admin.send('GET','dashboard/extensions',undefined,200)).data,snapshot)
    for(const [client,site] of [[admin,first],[desktop,second],[member,second]]){
        const {page}=client
        await page.goto(site+'/admin?tab=packages&locale=en')
        for(const [key,option] of [['Type','Module'],['Status','No']]){
            await page.getByRole('combobox',{name:key,exact:true}).click()
            await page.locator('.ant-select-item-option[title="'+option+'"]').click()
        }
        const field=page.getByRole('textbox',{name:'Name',exact:true})
        await field.fill('CMS')
        const row=page.locator('.ant-table-row').filter({has:page.getByText('cms',{exact:true})})
        await row.waitFor()
        await row.getByText('Yes',{exact:true}).waitFor()
        await row.getByText('No',{exact:true}).waitFor()
        await row.getByRole('button',{name:'Details'}).click()
        const drawer=page.locator('.ant-drawer-body')
        await drawer.getByText('./artisan install:cms --dry-run',{exact:true}).waitFor()
        await drawer.getByText('./artisan uninstall:cms --dry-run',{exact:true}).waitFor()
        assert.ok((await drawer.innerText()).includes('admin-api'))
        const check=drawer.getByRole('button',{name:'Service health'})
        if(client===member){
            assert.equal(await check.count(),0)
        }else{
            await check.click()
            await drawer.getByText('database',{exact:true}).waitFor()
            await drawer.locator('.ant-tag').filter({hasText:/^ok · [0-9]+ ms$/}).nth(1).waitFor()
            await drawer.getByText(/^unconfigured · [0-9]+ ms$/).waitFor()
        }
    }
    // 运行时开关使用设置组权限、原值和修订号，不能修改编译功能。
    const path='settings/ui_uploads'
    const flags=async client=>(await client.send('GET',path,undefined,200)).data
    const policy=async client=>(await client.send('GET','media/policy',undefined,200)).data.extensions
    await member.send('GET',path,undefined,403)
    const view=(await admin.send('POST','roles',{name:'Read upload flags',abilities:['admin.access','admin.settings.ui_uploads.view']},201)).data.id
    await admin.send('PUT','roles/'+view+'/users/2',{},204)
    const reader=await flags(member)
    const change={original:reader.values,revision:reader.revision,values:{pdf:!reader.values.pdf}}
    await member.send('PATCH',path,change,403)
    await member.send('POST',path+'/reset/pdf',{original:reader.values,revision:reader.revision},403)
    await admin.send('PATCH',path,{...change,values:{unregistered:true}},422)
    const open=async(client,site)=>{
        await client.page.goto(site+'/admin/settings?tab=features&locale=en')
        const row=client.page.locator('.parameters tbody tr').filter({hasText:'ui_uploads.pdf'})
        await row.waitFor()
        const rows=client.page.locator('.parameters tbody tr[data-row-key]')
        assert.equal(await rows.count(),4)
        for(const format of ['jpeg','png','webp','pdf']){
            assert.equal(await rows.filter({hasText:'ui_uploads.'+format}).count(),1)
        }
        assert.equal(await client.page.getByText('ui_uploads.disk',{exact:true}).count(),0)
        return row
    }
    const readonly=await open(member,second)
    assert.equal(await readonly.getByRole('button').count(),0)
    const row=await open(admin,first)
    const confirm=async (page,method,suffix='')=>{
        const next=page.waitForResponse(r=>r.request().method()===method&&new URL(r.url()).pathname.endsWith('/'+path+suffix))
        await page.locator('.ant-popconfirm-buttons .ant-btn-primary').click()
        assert.equal((await next).status(),204)
    }
    const original=reader.values.pdf
    const upload=async (client,site,status)=>{
        const api=site+'/api/admin/v1/'
        const request=client.page.context().request
        const session=await request.get(api+'session')
        assert.equal(session.status(),200)
        const response=await request.post(api+'media',{
            headers:{'X-CSRF-TOKEN':(await session.json()).data.csrf_token},
            multipart:{file:{name:'flag-check.pdf',mimeType:'application/pdf',buffer:Buffer.from('%PDF-1.4\n%%EOF\n')}},
        })
        assert.equal(response.status(),status,await response.text())
        if(status===201)return (await response.json()).data.id
    }
    assert.equal(original,true)
    assert.equal((await policy(desktop)).includes('pdf'),original)
    const button=row.getByRole('button',{name:original?'Off':'On',exact:true})
    await button.click()
    await admin.page.locator('.ant-popconfirm').filter({hasText:'Applies to'}).waitFor()
    await admin.page.locator('.ant-popconfirm-buttons button').first().click()
    assert.equal((await flags(desktop)).revision,reader.revision)
    await button.click()
    await confirm(admin.page,'PATCH')
    assert.equal((await policy(desktop)).includes('pdf'),!original)
    await upload(desktop,second,422)
    await admin.send('PATCH',path,change,409)
    const nextRow=await open(desktop,second)
    await desktop.page.locator('.parameters .ant-segmented').getByText(original?'Off':'On',{exact:true}).click()
    await nextRow.getByRole('button',{name:'Reset field'}).click()
    await confirm(desktop.page,'POST','/reset/pdf')
    assert.equal((await policy(admin)).includes('pdf'),original)
    const id=await upload(admin,first,201)
    assert.equal((await desktop.page.context().request.get(second+'/api/admin/v1/media/'+id)).status(),200)
    const after=await flags(admin)
    assert.equal(after.parameters.pdf.overridden,false)
    assert.deepEqual(after.values,reader.values)
    for(const verb of ['update','reset_parameter']){
        const events=(await desktop.send('GET','audit?event=admin.api.settings.ui_uploads.'+verb,undefined,200)).data.items
        assert.ok(events.some(e=>e.status===204))
    }
    assert.deepEqual(errors,[])
}finally{await browser.close()}
