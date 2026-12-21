// S01 / S02 共用同一张私有媒体。最后一处公开引用撤下后，访客必须立即无法读取。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {DatabaseSync} from 'node:sqlite'
import {signIn} from './blog_session.mjs'

const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,database]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
const db=new DatabaseSync(database,{timeout:5000})
const browser=await chromium.launch()
try {
    const errors=[]
    const {page,send}=await signIn(browser,errors,origin,'admin@example.test',1280)
    const api=origin+'/api/admin/v1/'
    const read=async group=>(await send('GET','settings/'+group,undefined,200)).data.values
    const website=await read('website')
    const brand=await read('ui_brand')
    const token=(await send('GET','session',undefined,200)).data.csrf_token
    const png=Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=','base64')
    const upload=await page.request.post(api+'media',{
        headers:{'X-CSRF-TOKEN':token},multipart:{file:{name:'editorial.png',mimeType:'image/png',buffer:png}}
    })
    assert.equal(upload.status(),201)
    const key=(await upload.json()).data.id
    const image='media:'+key
    const url=api+'branding/'+key
    const guest=await browser.newPage({locale:'en-US'})
    guest.setDefaultTimeout(10000)
    const publicStatus=async status=>assert.equal((await guest.request.get(url)).status(),status)
    await publicStatus(404)
    const open=tab=>page.goto(origin+'/admin?locale=en&tab='+tab)
    const visit=()=>guest.goto(origin+'/admin?locale=en')
    const button=name=>page.getByRole('button',{name,exact:true})
    const save=async(group,form,reset=false)=>{
        if(reset)await button('Restore defaults').click()
        const [reply]=await Promise.all([
            page.waitForResponse(r=>r.url().endsWith('/settings/'+group+(reset?'/reset':''))&&r.request().method()===(reset?'POST':'PATCH')),
            reset?page.locator('.ant-popconfirm button.ant-btn-primary').click():form.locator('button[type=submit]').click()
        ])
        assert.equal(reply.status(),204)
        await page.locator('.ant-message-success').first().waitFor()
    }
    const pick=async(form,name)=>{
        await form.locator('.public-image').filter({has:page.locator('#'+name)}).getByRole('button',{name:'Choose image'}).click()
        await button('editorial.png').click()
        await page.locator('.ant-drawer-content-wrapper:visible').waitFor({state:'hidden'})
        assert.equal(await form.locator('#'+name).inputValue(),image)
    }

    const patch=(values,status)=>send('PATCH','settings/website',{original:website,values},status)
    for(const values of [{logo:'//remote.test/a.png'},{icon:'/../logo.png'},{locale:'<script>'},{timezone:'Invalid/Zone'},{password:'hidden'}])await patch(values,422)
    assert.deepEqual(await read('website'),website)
    await open('page-S01')
    const site=page.locator('.website-settings')
    const info={name:'City <News>',description:'Local stories',timezone:'Asia/Shanghai',locale:'zh-Hans',icp:'沪ICP备测试号',police:'沪公网安备测试号',keywords:'city,news',copyright:'Editorial',contact:'desk@example.test'}
    for(const [field,value] of Object.entries(info))await site.locator('#'+field).fill(value)
    await pick(site,'logo')
    await pick(site,'icon')
    await publicStatus(404)
    assert.ok((await site.locator('small').first().textContent()).includes(info.police))
    await save('website',site)
    const saved={...website,...info,logo:image,icon:image}
    assert.deepEqual(await read('website'),saved)
    await patch({name:'Stale'},409)
    await publicStatus(200)
    const html=await (await visit()).text()
    assert.ok(html.includes('City &lt;News&gt;'))
    for(const value of [info.contact,info.keywords,info.police,info.icp])assert.ok(!html.includes(value))
    assert.equal(await guest.locator('link[rel=icon]').evaluate(el=>el.href),url)
    await guest.locator('.brand-image').first().waitFor()
    assert.equal(await guest.locator('.brand-image').first().evaluate(el=>el.src),url)
    console.log('网站信息、地区、备案、媒体与公开投影、拒绝非法和过期写入通过')

    await open('page-S02')
    const form=page.locator('form:has(.brand-preview)')
    for(const [index,color] of ['#ffffff','#192435'].entries()){
        await form.locator('#primary').fill(color)
        const label=await form.locator('.contrast-sample').nth(index).textContent()
        assert.ok(Number(label.match(/1\.00:1 → ([\d.]+):1/)?.[1])>=4.5,label)
    }
    await form.locator('#title').fill('City desk')
    await form.locator('#layout').getByRole('radio',{name:'Top menu'}).check()
    await form.locator('#watermark').check()
    await pick(form,'background')
    assert.ok((await form.locator('.brand-preview').textContent()).includes('Top menu'))
    assert.deepEqual(await read('ui_brand'),brand)
    await save('ui_brand',form)
    assert.deepEqual(await read('ui_brand'),{...brand,title:'City desk',primary:'#192435',layout:'top',watermark:true,background:image})
    await visit()
    await guest.locator('.login-art').waitFor()
    assert.ok((await guest.locator('.login-art').evaluate(el=>getComputedStyle(el).backgroundImage)).includes(url))
    await open('preferences')
    await page.locator('.top-layout .personal-layout').waitFor()
    await page.locator('.account-watermark').waitFor()
    await page.locator('.personal-layout').getByText('Sidebar',{exact:true}).click()
    await page.reload()
    await page.locator('.rail').waitFor()
    assert.equal((await read('ui_brand')).layout,'top')
    await page.locator('.personal-layout').getByText('Site default').click()
    await page.locator('.top-layout').waitFor()
    await open('page-S01')
    await save('website',site,true)
    assert.deepEqual(await read('website'),website)
    await publicStatus(200)
    await open('page-S02')
    await save('ui_brand',form,true)
    assert.deepEqual(await read('ui_brand'),brand)
    await publicStatus(404)
    assert.equal((await page.request.get(api+'media/'+key)).status(),200)
    assert.equal(db.prepare("DELETE FROM admin_role_permissions WHERE ability IN ('admin.settings.website.update','admin.settings.ui_brand.update')").run().changes,2)
    for(const group of ['website','ui_brand']){
        const original=await read(group)
        await send('POST','settings/'+group+'/reset',{original},403)
        assert.deepEqual(await read(group),original)
    }
    assert.deepEqual(errors,[])
    console.log('发布、暗色对比、登录背景、个人覆盖、恢复与撤权后拒绝通过')
} finally {
    db.close()
    await browser.close()
}
