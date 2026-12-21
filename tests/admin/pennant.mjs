import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const {page,send}=await signIn(browser,errors,origin,'admin@example.test',390)
    const select=async (name,option)=>{
        await page.locator('#tool_'+name).click()
        await page.locator('.ant-select-item-option-content:visible').filter({hasText:option}).click()
    }
    for(const [action,mode] of [['启用','preview'],['恢复应用规则','classic']]){
        await page.goto(origin+'/admin/personal-features')
        await select('feature','文章编辑器预览')
        await select('operation',action)
        const [response]=await Promise.all([page.waitForResponse('**/pages/personal-features/submit'),page.locator('form#tool button[type=submit]').click()])
        assert.equal(response.status(),200)
        assert.equal((await send('GET','editor',undefined,200)).data,mode)
    }
    assert.deepEqual(errors,[])
} finally {
    await browser.close()
}
