import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,replica]=process.argv
for(const base of [origin,replica])assert.equal(new URL(base).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const page=await browser.newPage({viewport:{width:390,height:844},javaScriptEnabled:false})
    page.setDefaultTimeout(8000)
    for(const site of [origin,replica]){
        assert.equal((await page.goto(site+'/blog/1?locale=en')).status(),200)
        assert.equal(await page.locator('#comments h2').innerText(),'Comments (31)')
        const ids=Array.from({length:32},(_,i)=>i+1).filter(id=>id!==10&&id!==20)
        assert.deepEqual(await page.locator('.comment p').allInnerTexts(),ids.map(id=>'Message '+id))
        await page.locator('#comments a[rel=next]').click()
        assert.deepEqual(await page.locator('.comment p').allInnerTexts(),['Message 33'])
        assert.equal(await page.locator('#comments a[rel=next]').count(),0)
        await page.goto(site+'/blog/1?comment=33#comment-33')
        assert.equal(await page.locator('#comment-33 p').innerText(),'Message 33')
        await page.locator('#comments a[rel=prev]').click()
        assert.equal(await page.locator('.comment').count(),30)
        assert.equal((await page.request.get(site+'/blog/1?page=0')).status(),422)
    }
    console.log('Two replicas, script-free comment paging 30+1 and state exclusion PASS')
}finally{await browser.close()}
