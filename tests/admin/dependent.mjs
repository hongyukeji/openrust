import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium,expect}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_TEST || 'playwright/test')
const [,,base,key,parent,childId]=process.argv
assert.equal(new URL(base).hostname,'localhost')
const browser=await chromium.launch()
try {
    const page=await browser.newPage({locale:'en-US',viewport:{width:390,height:844}})
    page.setDefaultTimeout(7000)
    await page.goto(base+'?locale=en')
    await page.locator('[autocomplete=username]').fill('admin@example.test')
    await page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    await page.keyboard.press('Enter')
    await expect(page.locator('.last-login a').first()).toBeVisible()
    await page.goto(base+'/blog-articles?locale=en&edit='+key)
    const child=page.locator('#sub_id')
    await expect(child).toBeDisabled()
    async function choose(field,name){
        await page.locator('#'+field).click()
        await page.locator('.ant-select-item-option:visible').filter({hasText:name}).click()
    }
    await choose('category_id','Library')
    await expect(child).toBeEnabled()
    await choose('sub_id','Alpha')
    const box=page.locator('.relation-lookup:has(#sub_id)')
    await expect(box).toContainText('Alpha')
    await choose('category_id','Garden')
    await expect(box).not.toContainText('Alpha')
    const [options]=await Promise.all([
        page.waitForResponse(r=>r.url().includes('options/sub_id?') && new URL(r.url()).searchParams.get('source')===parent),
        choose('sub_id','Basil')
    ])
    assert.deepEqual((await options.json()).data.map(r=>r.id),[Number(childId)])
    const [result]=await Promise.all([
        page.waitForResponse('**/blog-articles/'+key),
        page.locator('.editor-actions button[type=submit]').click()
    ])
    assert.equal(result.status(),200)
} finally {
    await browser.close()
}
