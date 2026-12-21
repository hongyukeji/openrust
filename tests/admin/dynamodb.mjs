import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try {
    const errors=[]
    const {page}=await signIn(browser,errors,origin,'admin@example.test',390)
    page.on('response',r=>{if(r.status()>=400)errors.push([r.status(),new URL(r.url()).pathname])})
    await page.goto(origin+'/admin?tab=cache&locale=en')
    for(const label of ['editorial','dynamodb','front-page'])await page.getByText(label,{exact:true}).waitFor()
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1))
    await page.getByRole('button',{name:'Invalidate'}).click()
    const [reply]=await Promise.all([
        page.waitForResponse('**/dashboard/cache/front-page/invalidate'),
        page.locator('.ant-popconfirm button.ant-btn-primary').click()
    ])
    assert.equal(reply.status(),204)
    await page.getByText('Invalidated · front-page').waitFor()
    assert.deepEqual(errors,[])
} finally {
    await browser.close()
}
