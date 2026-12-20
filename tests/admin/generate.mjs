// 浏览器负责剪贴板、下载和页面交互，源文件与权限检查由 Rust 宿主完成。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {readFile} from 'node:fs/promises'

const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const origin=process.argv[2]
assert.equal(new URL(origin).hostname,'localhost')
const browser=await chromium.launch()
try {
    const page=await browser.newPage({locale:'en-US',permissions:['clipboard-read','clipboard-write']})
    await page.goto(origin+'/admin?locale=en')
    await page.locator('[autocomplete=username]').fill('admin@example.test')
    await page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    await page.keyboard.press('Enter')
    await page.locator('.last-login a').first().waitFor({state:'visible',timeout:10000})
    await page.goto(origin+'/admin?locale=en&tab=page-T01')
    const panel=page.locator('.resource-generator')
    await panel.getByLabel('Model',{exact:true}).fill('Article')
    const preview=panel.getByRole('button',{name:'Preview source'})
    const pre=panel.locator('pre')
    await preview.click()
    await pre.filter({hasText:'Field::new("content"'}).waitFor()
    await panel.locator('#exclude').click()
    await page.locator('.ant-select-item-option:visible').filter({hasText:'content'}).click()
    await page.keyboard.press('Escape')
    await pre.waitFor({state:'hidden'})
    await preview.click()
    await pre.filter({hasText:'abort(403)'}).waitFor()
    assert.ok(!(await pre.textContent()).includes('Field::new("content"'))
    await panel.locator('.ant-descriptions .ant-typography-copy').click()
    assert.equal(await page.evaluate(()=>navigator.clipboard.readText()),'./artisan make:admin-resource Article --generate --exclude=content --search=title')
    await page.setViewportSize({width:390,height:844})
    await page.waitForFunction(()=>document.documentElement.scrollWidth<=innerWidth)
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    const [download]=await Promise.all([page.waitForEvent('download'), panel.locator('button:has(.anticon-download)').click()])
    assert.equal(download.suggestedFilename(),'article_resource.rs')
    assert.equal(await readFile(await download.path(),'utf8'),await pre.textContent())
} finally {
    await browser.close()
}
