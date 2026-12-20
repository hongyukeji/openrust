// 由隔离的真实 Worker 消费每次提交，页面需要先展示排队中的回执。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium,expect}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_TEST || 'playwright/test')
const [,,base,bridge,a,b]=process.argv
assert.equal(new URL(base).hostname,'localhost')
assert.equal(new URL(bridge).hostname,'127.0.0.1')
const browser=await chromium.launch()
try {
    const page=await browser.newPage({locale:'en-US',viewport:{width:1440,height:900}})
    await page.goto(base+'?locale=en')
    await page.locator('[autocomplete=username]').fill('admin@example.test')
    await page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    await page.keyboard.press('Enter')
    await expect(page.locator('.last-login a').first()).toBeVisible()
    await page.goto(base+'/blog-articles?locale=en')
    const button=name=>page.getByRole('button',{name})
    let reference
    for(const [note,status] of [[b,'Failed'],['Browser','Completed']]){
        for(const key of [a,b]) await page.locator('tr[data-row-key="'+key+'"] .ant-table-selection-column input').check()
        await button('Selected records').click()
        await page.getByRole('menuitem',{name:'Run in background · Annotate'}).click()
        await page.locator('#note').fill(note)
        const [queued]=await Promise.all([
            page.waitForResponse('**/bulk/annotate/batches'),
            page.getByRole('dialog').locator('button[type=submit]').click()
        ])
        assert.equal(queued.status(),202)
        reference=(await queued.json()).data.id
        const receipt=page.locator('.batch-receipt')
        await expect(receipt).toContainText('Pending')
        await expect(receipt).toContainText(reference)
        const response=await fetch(bridge+'/work',{method:'POST',signal:AbortSignal.timeout(65000)})
        assert.equal(response.status,200)
        await expect(receipt).toContainText(status,{timeout:10000})
    }
    await page.reload()
    await page.locator('a[aria-label="Notifications"]').click()
    const row=page.getByRole('row').filter({hasText:reference})
    await expect(row).toContainText('批量操作已完成')
    await row.getByRole('button',{name:'批量操作已完成'}).click()
    const details=page.getByRole('dialog')
    await expect(details).toContainText(reference)
    await expect(details.locator('a')).toHaveAttribute('href',/.*\/admin\/blog-articles(\?.*)?$/)
    await page.keyboard.press('Escape')
    await expect(details).toBeHidden()
    const [response]=await Promise.all([
        page.waitForResponse(r=>r.url().includes('notifications?') && r.url().includes('type=admin.bulk')),
        (async()=>{await page.locator('#type').fill('admin.bulk');await button('Apply filters').click()})()
    ])
    assert.equal(response.status(),200)
    await expect(row).toBeVisible()
    const reconnect=page.waitForResponse(r=>{
        const url=new URL(r.url())
        return r.request().method()==='GET' && url.pathname==='/api/admin/v1/notifications'
            && url.searchParams.size===2 && url.searchParams.get('unread')==='1'
            && url.searchParams.get('locale')==='en' && r.status()===200
    })
    await page.context().setOffline(true)
    await page.waitForFunction('!navigator.onLine')
    await page.context().setOffline(false)
    await reconnect
    const [all]=await Promise.all([
        page.waitForResponse('**/notifications/read'),
        button('Mark all as read').click()
    ])
    assert.equal(all.status(),204)
} finally {
    await browser.close()
}
