import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,base,key]=process.argv
assert.equal(new URL(base).hostname,'localhost')
const browser=await chromium.launch()
try{
    const page=await browser.newPage({locale:'en-US',viewport:{width:390,height:860}})
    page.setDefaultTimeout(10000)
    await page.goto(base+'?locale=en')
    await page.locator('[autocomplete=username]').fill('alice@example.test')
    await page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    await page.keyboard.press('Enter')
    await page.locator('.workspace').waitFor({state:'visible'})
    await page.goto(base+'/forum-moderation?locale=en&record='+key)
    const footer=page.locator('.ant-drawer-footer')
    await footer.getByText('Lock',{exact:true}).waitFor({state:'visible'})
    assert.equal(await footer.getByText('Unlock',{exact:true}).count(),0)
    await page.locator('.ant-drawer-body:visible').first().filter({hasText:'Theme'}).waitFor()
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
}finally{
    await browser.close()
}
