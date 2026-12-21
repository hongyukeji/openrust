import assert from 'node:assert/strict'
import {createRequire} from 'node:module'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [,,origin] = process.argv
assert.equal(new URL(origin).hostname, '127.0.0.1')
const browser = await chromium.launch()
try {
    for (const width of [390, 1440]) {
        const page = await browser.newPage({viewport: {width, height: 850}})
        const errors = []
        page.on('pageerror', err => errors.push(err.message))
        await page.goto(origin + '/cms')
        await page.getByRole('link', {name:'Blog', exact:true}).click()
        await page.getByRole('link', {name:'Published & news', exact:true}).waitFor()
        assert.doesNotMatch(await page.locator('main').innerText(), /Current draft|Unpublished draft/)
        await page.getByRole('link', {name:'Published & news', exact:true}).click()
        assert.equal(new URL(page.url()).pathname, '/blog/1001')
        await page.goto(origin + '/cms')
        await page.getByRole('link', {name:'Forum', exact:true}).click()
        const titles = await page.locator('main li a').allTextContents()
        assert.deepEqual(titles, ['Popular topic', 'Quiet topic'])
        assert.doesNotMatch(await page.locator('main').innerText(), /Members only|Unlisted draft/)
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), true)
        await page.getByRole('link', {name:'Popular topic', exact:true}).click()
        assert.equal(new URL(page.url()).pathname, '/forum/topics/1002')
        assert.deepEqual(errors, [])
        await page.close()
    }
} finally {
    await browser.close()
}
