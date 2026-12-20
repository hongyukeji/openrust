// 交互由真实 Chromium 执行。每个关键动作完成后，Rust 用独立登录会话检查后端状态。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {setTimeout as sleep} from 'node:timers/promises'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,base,bridge,screenshot]=process.argv
assert.equal(new URL(base).hostname,'localhost')
assert.equal(new URL(bridge).hostname,'127.0.0.1')
async function check(name) {
    const response=await fetch(bridge+'/'+name,{method:'POST',signal:AbortSignal.timeout(15000)})
    assert.equal(response.status,200)
    return response.json()
}
async function expect(locator,predicate){
    const start=Date.now()
    while(!await predicate(locator)){
        assert.ok(Date.now()-start<5000,locator+' '+predicate)
        await sleep(40)
    }
}
const visible=l=>l.waitFor({state:'visible',timeout:5000})
const absent=l=>expect(l,async el=>await el.count()===0)
const disabled=l=>expect(l,el=>el.isDisabled())
const value=(l,v)=>expect(l,async el=>await el.inputValue()===v)
const contains=(l,v)=>expect(l,async el=>(await el.textContent()).includes(v))
const button=(l,name,exact=false)=>l.getByRole('button',{name,exact})
async function click(page,element,path,...statuses){
    const [response]=await Promise.all([page.waitForResponse('**/articles'+path), element.click()])
    assert.ok(statuses.includes(response.status()),path+' '+response.status())
    return response
}
async function bulk(page){
    page.setDefaultTimeout(8000)
    await page.goto(base+'?locale=en')
    await page.locator('[autocomplete=username]').fill('admin@example.test')
    await page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    await page.keyboard.press('Enter')
    await visible(page.locator('.last-login a').first())
    const list=base+'/articles?locale=en&per_page=10&sort=title'
    await page.goto(list)
    const selected=button(page,'Selected records')
    const row=i=>page.getByRole('row').filter({hasText:'Item '+String(i).padStart(2,'0')})
    const checkbox=i=>row(i).getByRole('checkbox')
    const choose=async()=>{
        await checkbox(1).check()
        await page.locator('.ant-pagination-item-2').click()
        await checkbox(11).check()
    }
    await choose()
    await contains(selected,'2 / 100')
    await page.locator('.ant-pagination-item-1').click()
    await expect(checkbox(1),el=>el.isChecked())
    const search=page.locator('.ant-pro-table-search input[id$="searchTerm"]')
    await search.fill('Item 01')
    await search.press('Enter')
    await absent(row(2))
    await disabled(selected)
    const presets=button(page,'Saved filters',true)
    await presets.click()
    const drawer=page.locator('.saved-filters:visible')
    const first=drawer.getByRole('link',{name:'First item'})
    await drawer.getByRole('textbox').fill('First item')
    await button(drawer,'Save',true).click()
    await visible(first)
    await presets.click()
    await page.goto(list)
    await visible(row(2))
    await presets.click()
    await first.click()
    await visible(row(1))
    await absent(row(2))
    await value(search,'Item 01')
    await presets.click()
    // 删除最后一个筛选会移除偏好键。在删除前记录真实键名，随后用同一个键测试篡改。
    const key=await page.evaluate(()=>Object.keys(localStorage).find(k=>k.startsWith('openrust.admin.filters.')))
    assert.ok(key)
    await button(drawer,'Delete First item').click()
    await absent(first)
    assert.equal(await page.evaluate(key=>localStorage.getItem(key),key),null)
    await page.evaluate(key=>{
        localStorage.setItem(key,JSON.stringify([{name:'Forbidden',query:'filter[author_id]=7'},{name:'Edit',query:'edit=1'}]))
    },key)
    await page.goto(list)
    await visible(row(2))
    await presets.click()
    for(const preset of ['Forbidden','Edit']){
        await disabled(button(drawer,preset,true))
        await button(drawer,'Delete '+preset).click()
    }
    await presets.click()
    await search.fill('Item')
    await search.press('Enter')
    await visible(row(2))
    await choose()
    await selected.click()
    await page.getByRole('menuitem',{name:'发布'}).click()
    const confirm=page.getByRole('dialog').last()
    await contains(confirm,'(2)')
    const reply=await click(page,confirm.locator('.ant-btn-primary'),'/bulk/publish',200)
    assert.deepEqual((await reply.json()).data.ids.sort((a,b)=>a-b),[1,11])
    await disabled(selected)
    await check('list')
    await absent(button(row(11),'发布'))
    await disabled(checkbox(11))
    await visible(button(row(12),'发布'))
    await check('blocked')
    await button(row(12),'View',true).click()
    const detail=page.getByRole('dialog')
    await contains(detail,'Item 12')
    await button(detail,'发布').click()
    const submit=page.locator('.ant-popconfirm:visible .ant-btn-primary')
    await click(page,submit,'/12/actions/publish',200)
    await absent(detail)
    assert.ok(!page.url().includes('record='))
    await disabled(checkbox(12))
    await check('published')
    for(const id of [12,11]){
        await button(row(id),'Delete',true).click()
        await click(page,submit,'/'+id,200,204)
        await absent(row(id))
    }
    await visible(row(1))
    assert.ok(!page.url().includes('page=2'))
}
async function form(page){
    const origin=base+'/articles?locale=en'
    const writes=[]
    page.on('request',req=>{
        if(['POST','PATCH'].includes(req.method())&&req.url().includes('/articles'))writes.push(req.method())
    })
    await page.setViewportSize({width:390,height:844})
    await page.goto(origin+'&edit=new')
    const title=page.locator('input#title')
    const content=page.locator('textarea#content')
    const save=button(page,'Save',true)
    await visible(title)
    await content.waitFor({state:'hidden',timeout:5000})
    await absent(save)
    const next=page.locator('.editor-actions .ant-btn-primary')
    const error=page.locator('.ant-form-item-explain-error').first()
    await next.click()
    await visible(error)
    await title.fill('Workflow')
    await title.press('Enter')
    await visible(content)
    await content.fill('Remember me')
    await page.locator('.editor-actions button').first().click()
    await value(title,'Workflow')
    await next.click()
    await visible(content)
    await value(content,'Remember me')
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    assert.deepEqual(writes,[])
    await click(page,save,'',201)
    await page.waitForURL(url=>!url.href.includes('edit='))
    const {id}=await check('record')
    await page.setViewportSize({width:1440,height:900})
    await page.goto(origin+'&edit='+id)
    await value(title,'Workflow')
    await title.fill('X'.repeat(101))
    const edit=page.locator('.ant-tabs-tab').filter({hasText:'正文'})
    await edit.click()
    await value(content,'Remember me')
    await content.fill('Retained edit')
    await click(page,save,'/'+id,422)
    await visible(title)
    await visible(error)
    await title.fill('Updated')
    await edit.click()
    await value(content,'Retained edit')
    await click(page,save,'/'+id,200)
    await page.waitForURL(url=>!url.href.includes('edit='))
    await check('saved/'+id)
    assert.deepEqual(writes,['POST','PATCH','PATCH'])
}
const browser=await chromium.launch()
try {
    const page=await browser.newPage({locale:'en-US'})
    try{
        await bulk(page)
        await form(page)
    }catch(error){
        await page.screenshot({path:screenshot})
        throw error
    }
}finally{
    await browser.close()
}
