import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const url = 'http://localhost:' + Number(process.argv[2]) + '/cms/forms/' + Number(process.argv[3])
const browser = await chromium.launch()
try {
    for (const width of [390, 1440]) {
        const page = await browser.newPage({viewport: {width, height: 900}})
        const res = await page.goto(url)
        assert.equal(res.status(), 200)
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true)
        const field = page.getByLabel('Feedback text')
        assert.equal(await field.evaluate(node => node.required && node.maxLength === 50), true)
        await field.fill('Browser message ' + width)
        const response = page.waitForResponse(r => r.request().method() === 'POST')
        await page.getByRole('button', {name: 'Submit'}).click()
        assert.equal((await response).status(), 200)
        await page.getByText('Thank you. We have received your submission.').waitFor({timeout: 4000})
        assert.ok(!(await page.locator('body').innerText()).includes('Browser message'))
        await page.close()
        console.log(width, 'public form, required fields and private receipt PASS')
    }
} finally {
    await browser.close()
}
