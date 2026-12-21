import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium,expect}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_TEST || 'playwright/test')
const [,,origin,callback]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try {
    const page=await browser.newPage({viewport:{width:390,height:844}})
    page.setDefaultTimeout(7000)
    const failures=[]
    page.on('response',r=>{if(r.status()>=400)failures.push([r.status(),new URL(r.url()).pathname])})
    const {csrf}=await (await page.request.get(origin+'/session')).json()
    const signed=await page.request.post(origin+'/login',{data:{email:'web@test',password:'password',_token:csrf},headers:{Accept:'application/json'}})
    assert.equal(signed.status(),200)
    await page.goto(origin+'/admin/passport-clients')
    const select=async text=>{
        await page.locator('#tool_operation').click()
        await page.locator('.ant-select-item-option-content').filter({hasText:text}).click()
    }
    const submit=async()=>{
        const [response]=await Promise.all([page.waitForResponse('**/pages/passport-clients/submit'),page.locator('form#tool button[type=submit]').click()])
        assert.equal(response.status(),200)
    }
    const {data:session}=await (await page.request.get(origin+'/api/admin/v1/session')).json()
    assert.equal(session.profile_available,false)
    assert.equal(session.password_update,null)
    await select('登记公开客户端')
    await expect(page.locator('#tool_client_id')).toBeHidden()
    await page.locator('#tool_name').fill('Browser')
    await page.locator('#tool_redirect_uri').fill(callback)
    await submit()
    await expect(page.locator('[role=status]').filter({hasText:'Browser'})).toContainText('已登记 Browser')
    await page.reload()
    const {data}=await (await page.request.get(origin+'/api/admin/v1/schemas/passport-clients')).json()
    const row=data.blocks.find(item=>item.title==='Browser')
    assert.ok(row)
    const id=row.items[0][1]
    await expect(page.getByText(id,{exact:true})).toBeVisible()
    await select('撤销客户端及令牌')
    await expect(page.locator('#tool_redirect_uri')).toBeHidden()
    await page.locator('#tool_client_id').fill(id)
    await submit()
    await expect(page.locator('[role=status]').filter({hasText:'Browser'})).toContainText('已撤销 Browser')
    await page.reload()
    await expect(page.locator('#tool_operation')).toBeVisible()
    await expect(page.getByText(id,{exact:true})).toHaveCount(0)
    assert.deepEqual(failures,[])
} finally {
    await browser.close()
}
