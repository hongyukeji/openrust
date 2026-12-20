import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium,expect}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_TEST || 'playwright/test')
const [,,base,bridge]=process.argv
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
    assert.equal(new URL(bridge).hostname,'127.0.0.1')
    await page.goto(base+'/estimate?locale=en')
    const units=page.locator('#tool_units')
    const note=page.locator('#tool_note')
    const submit=page.locator('form#tool button[type=submit]')
    async function rejected(status){
        const [response]=await Promise.all([page.waitForResponse('**/pages/estimate/submit'),submit.click()])
        assert.equal(response.status(),status)
        await expect(note).toHaveValue('preserved')
    }
    await units.fill('100')
    await submit.click()
    await expect(page.locator('.ant-form-item-explain-error').first()).toBeVisible()
    await note.fill('preserved')
    await units.fill('101')
    await rejected(422)
    await units.fill('12')
    await submit.click()
    await expect(page.locator('[role=status]').filter({hasText:'预计用量'})).toContainText('60')
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1))
    for(const action of ['submit','view']){
        const response=await fetch(bridge+'/admin.pages.estimate.'+action,{method:'POST',signal:AbortSignal.timeout(15000)})
        assert.equal(response.status,200)
        if(action==='submit'){
            await rejected(403)
            await expect(page.getByText('预计用量')).toHaveCount(0)
        }
    }
} finally {
    await browser.close()
}
