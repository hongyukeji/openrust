import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,site,desk,bridge]=process.argv
for(const base of [site,desk])assert.equal(new URL(base).hostname,'localhost')
assert.equal(new URL(bridge).hostname,'127.0.0.1')
const browser=await chromium.launch()
async function login(base,name,width){
    const page=await browser.newPage({locale:'en-US',viewport:{width,height:860}})
    page.setDefaultTimeout(9000)
    await page.goto(base+'?locale=en')
    await page.locator('[autocomplete=username]').fill(name+'@example.test')
    await page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    await page.keyboard.press('Enter')
    await page.locator('.workspace').waitFor({state:'visible'})
    return page
}
async function step(name){
    const response=await fetch(bridge+'/'+name,{method:'POST',signal:AbortSignal.timeout(15000)})
    assert.equal(response.status,200)
    return (await response.json()).id
}
async function send(page,action,button){
    const [reply]=await Promise.all([
        page.waitForResponse(r=>r.url().endsWith('/actions/'+action)),button.click()
    ])
    assert.equal(reply.status(),200)
    return reply.request().postDataJSON()
}
const footer=(page,title)=>page.locator('.ant-drawer-footer').getByText(title,{exact:true})
const confirm=page=>page.locator('.ant-popconfirm:visible .ant-btn-primary')
const narrow=async page=>assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
try{
    const author=await login(site,'alice',390)
    const reviewer=await login(desk,'editor',1440)
    const path=site+'/blog-articles?locale=en&record='+await step('draft')
    await author.goto(path)
    const submit=footer(author,'Submit for review')
    await submit.waitFor({state:'visible'})
    await narrow(author)
    await submit.click()
    await send(author,'submit',confirm(author))
    await author.waitForURL('**/admin/blog-reviews*')
    await author.locator('.workspace').waitFor({state:'visible'})
    await narrow(author)
    const detail=desk+'/blog-reviews?locale=en&record='+await step('review')
    await reviewer.goto(detail)
    await reviewer.locator('.ant-drawer-body:visible').first().filter({hasText:'Text for peer'}).waitFor()
    const panel=selector=>reviewer.locator('.ant-drawer form').filter({has:reviewer.locator(selector)})
    const cancel=footer(reviewer,'Cancel schedule')
    for(const instant of ['2092-07-01T12:03:00','2092-07-02T13:45:30']){
        await footer(reviewer,'Schedule or reschedule').click()
        const form=panel('#publish_at')
        await form.locator('#publish_at').fill(instant.replace(/:00$/,''))
        const body=await send(reviewer,'schedule',form.locator('button[type=submit]'))
        assert.equal(body.publish_at,instant+'Z')
        await reviewer.goto(detail)
        await cancel.waitFor({state:'visible'})
    }
    await cancel.click()
    await send(reviewer,'cancel',confirm(reviewer))
    await reviewer.goto(detail)
    await footer(reviewer,'Return for changes').click()
    const form=panel('#reason')
    const reject=form.locator('button[type=submit]')
    await reject.click()
    await form.locator('.ant-form-item-explain-error').waitFor({state:'visible'})
    await form.locator('#reason').fill('Review from desktop')
    await send(reviewer,'reject',reject)
    await author.goto(path)
    await author.getByText('Review from desktop',{exact:true}).first().waitFor({state:'visible'})
}finally{
    await browser.close()
}
