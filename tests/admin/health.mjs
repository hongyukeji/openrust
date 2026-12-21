// 独立队列服务的可用、不可用及未配置状态。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const origin of [first,second])assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const a=await signIn(browser,errors,first,'admin@example.test',390)
    const b=await signIn(browser,errors,second,'admin@example.test',1280)
    const role=(await a.send('POST','roles',{name:'Restricted operators',abilities:['admin.access','admin.schedule.view']},201)).data.id
    await a.send('PUT','roles/'+role+'/users/2',{},204)
    const other=await signIn(browser,errors,first,'m2@example.test',1280)
    await other.send('GET','dashboard/system',undefined,403)
    for(const [client,url,expected] of [[a,first,'ok'],[b,second,'error']]){
        const {data}=await client.send('GET','dashboard/system',undefined,200)
        assert.equal(data.health.queue.status,expected)
        assert.equal(data.health.cache.status,'ok')
        assert.equal(data.health.database.status,'ok')
        assert.ok(data.checked_at>0&&data.health.queue.ms>=0)
        assert.ok(!JSON.stringify(data).includes('private_missing_queue'))
        assert.deepEqual(data.links,[{name:'Chat',url:'/chat'}])
        const {page}=client
        await page.goto(url+'/admin?tab=health&locale=en')
        const rows=page.locator('tbody tr.ant-table-row')
        await rows.first().waitFor()
        assert.equal(await rows.count(),3)
        const panel=page.locator('.ant-card').filter({has:page.locator('meter')}).last()
        await panel.getByRole('button',{name:'Refresh',exact:true}).click()
        await rows.nth(5).waitFor()
        assert.equal(await page.locator('meter').count(),6)
        const chat=panel.getByRole('link',{name:'Chat',exact:true})
        await chat.waitFor()
        assert.equal(await chat.getAttribute('href'),'/chat')
        assert.equal((await page.request.get(url+'/chat')).status(),200)
        await page.getByRole('combobox',{name:'min',exact:true}).click()
        await page.locator('.ant-select-item-option[title="5 min"]').click()
        await page.getByRole('combobox',{name:'Status',exact:true}).click()
        await page.locator('.ant-select-item-option[title="'+expected+'"]').click()
        if(expected==='error')await rows.nth(2).waitFor({state:'hidden'})
        assert.equal(await rows.count(),expected==='error'?2:6)
        await page.getByRole('combobox',{name:'Service',exact:true}).click()
        await page.locator('.ant-select-item-option').filter({hasText:'queue'}).click()
        await rows.nth(2).waitFor({state:'hidden'})
        assert.equal(await rows.count(),2)
        for(const row of await rows.all())await row.getByText(expected,{exact:true}).waitFor()
    }
    assert.deepEqual(errors,[])
}finally{await browser.close()}
