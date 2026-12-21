// 两个应用副本共享隔离的 Telescope 库，比较读者和运维人员投影。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const origin of [first,second])assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const owner=await signIn(browser,errors,first,'admin@example.test',390)
    const {send,page}=owner
    const role=(await send('POST','roles',{name:'Review',abilities:['admin.access','admin.audit.view','admin.exceptions.view']},201)).data.id
    await send('PUT','roles/'+role+'/users/2',{},204)
    const observer=await signIn(browser,errors,second,'m2@example.test',1280)
    const read=async q=>(await observer.send('GET','audit/exceptions?'+q,undefined,200)).data
    const query='module=blog&class=PublishError'
    const {items,enabled}=await read(query)
    assert(enabled)
    assert.equal(items.length,1)
    const [row]=items
    assert.equal(row.occurrences,2)
    assert.equal(row.request_id,'request-2')
    assert.equal(row.environment,'testing')
    assert.match(row.first_at,/2025-01-01/)
    assert.match(row.last_at,/2025-01-02/)
    assert(!row.resolved)
    assert(!JSON.stringify(row).includes('fixture-secret'))
    assert.deepEqual((await read('module=forum&class=PublishError')).items,[])
    assert.equal((await read(query+'&created_from=1735776000&created_before=1735862400')).items[0].occurrences,1)
    for(const bad of ['created_from=1&created_before=1','class=bad%20value','module=invalid!','before=0']){
        await send('GET','audit/exceptions?'+bad,undefined,422)
    }
    const prefix='audit/exceptions/'+row.id
    const early=prefix.slice(0,-1)+'1'
    await observer.send('GET',prefix+'/trace',undefined,403)
    await observer.send('POST',prefix+'/resolve',{},403)
    await send('GET',prefix.slice(0,-1)+'4/trace',undefined,404)
    await send('POST',early+'/resolve',{},409)
    const trace=(await send('GET',prefix+'/trace',undefined,200)).data
    assert.equal(trace.location.file,'source.rs')
    assert.deepEqual(trace.frames,[{file:'task.rs',line:24,function:'run'}])
    assert(!JSON.stringify(trace).includes('fixture-secret'))
    await observer.page.goto(second+'/admin/audit?locale=en')
    await observer.page.locator('.admin-exceptions').click()
    const card='[data-exception="'+row.id+'"]'
    await observer.page.locator(card).waitFor()
    assert.equal(await observer.page.locator(card+' button').count(),0)
    await page.goto(first+'/admin/audit?locale=en')
    await page.locator('.admin-exceptions').click()
    await page.locator(card).getByRole('button',{name:'View stack'}).click()
    await page.locator('pre').filter({hasText:'task.rs'}).waitFor()
    assert(!(await page.locator('body').innerText()).includes('fixture-secret'))
    await page.keyboard.press('Escape')
    await page.locator(card).getByRole('button',{name:'Mark resolved'}).click()
    await page.locator('.ant-popconfirm').getByRole('button',{name:'Mark resolved'}).click()
    await page.locator(card).getByText('Resolved',{exact:true}).waitFor()
    assert((await read(query)).items[0].resolved)
    await send('POST',prefix+'/resolve',{},409)
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    assert.deepEqual(errors,[])
}finally{await browser.close()}
