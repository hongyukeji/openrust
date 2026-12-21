// 以实际表单登记字段，第二个进程恢复编辑，核对跨进程显示。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {signIn} from './blog_session.mjs'

const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const site of [first,second])assert.equal(new URL(site).hostname,'127.0.0.1')
const browser=await chromium.launch()
try {
    const errors=[]
    const {page,send}=await signIn(browser,errors,first,'admin@example.test',390)
    await page.goto(first+'/admin/cms-models?locale=en&edit=new')
    await page.locator('#handle').fill('stories')
    await page.locator('#title').fill('Stories')
    const table=page.locator('[data-child=attributes]')
    await table.getByRole('button',{name:'Add row'}).click()
    await page.locator('#attributes_0_handle').fill('serial')
    await page.locator('#attributes_0_label').fill('Ticket')
    await table.getByText('Custom',{exact:true}).click()
    const key=page.locator('#attributes_0_extension')
    async function save(value,status){
        await key.fill(value)
        const [reply]=await Promise.all([
            page.waitForResponse(r=>r.url().endsWith('/cms-models')&&r.request().method()==='POST'),
            page.locator('.editor-actions button[type=submit]').click()
        ])
        assert.equal(reply.status(),status)
        if(status===422)return reply.json()
    }
    const rejected=await save('unknown',422)
    assert.ok(rejected.errors['attributes.0.extension'][0])
    assert.deepEqual((await send('GET','cms-models',undefined,200)).data,[])
    await save('ticket',201)
    await page.waitForURL(url=>!url.href.includes('edit='))
    const desktop=await signIn(browser,errors,second,'admin@example.test',1280)
    const rows=(await desktop.send('GET','cms-models?search=stories',undefined,200)).data
    assert.equal(rows.length,1)
    const model=rows[0]
    assert.equal(model.handle,'stories')
    await desktop.page.goto(second+'/admin/cms-models?locale=en&edit='+model.id)
    await desktop.page.locator('#attributes_0_extension').waitFor()
    assert.equal(await desktop.page.locator('#attributes_0_extension').inputValue(),'ticket')
    assert.equal(await desktop.page.locator('#attributes_0_handle').inputValue(),'serial')
    for(const tab of [page,desktop.page])assert.ok(await tab.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    assert.deepEqual(errors,[])
    console.log('CMS custom model 390/1280 PASS')
} finally {
    await browser.close()
}
