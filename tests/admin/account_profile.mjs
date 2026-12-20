import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const origin=process.argv[2]
assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
const login=[],listing=[]
try {
    for(let i=0;i<5;i++){
        const page=await browser.newPage({viewport:{width:1440,height:900},locale:'zh-CN'})
        await page.goto(origin+'/admin?locale=zh-Hans')
        await page.locator('[autocomplete=username]').fill('admin@example.test')
        await page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
        const start=performance.now()
        await page.keyboard.press('Enter')
        await page.waitForFunction(()=>document.querySelectorAll('.metrics>a').length===6,null,{timeout:5000})
        login.push(performance.now()-start)
        const before=performance.now()
        await page.locator('.metrics>a').filter({hasText:'博客草稿'}).click()
        await page.locator('tr[data-row-key]').first().waitFor({state:'visible',timeout:5000})
        listing.push(performance.now()-before)
        await page.close()
    }
    console.log('Chromium',browser.version(),'ms')
    for(const [name,values] of Object.entries({login,listing})){
        console.log(name,values.map(x=>x.toFixed(2)),'median',values.toSorted((a,b)=>a-b)[2].toFixed(2))
    }
} finally {
    await browser.close()
}
