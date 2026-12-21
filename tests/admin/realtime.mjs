import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [,,origin] = process.argv
assert.equal(new URL(origin).hostname, '127.0.0.1')
const browser = await chromium.launch()
try {
    const errors = []
    const {page,send} = await signIn(browser, errors, origin, 'admin@example.test', 390)
    await page.goto(origin + '/admin')
    const summary = await send('GET','dashboard',undefined,200)
    assert.deepEqual(summary.data.links.find(item => item.name === 'Chat'), {name:'Chat',url:'/chat'})
    const [chat] = await Promise.all([
        page.waitForEvent('popup'),
        page.getByRole('link', {name:'Chat', exact:true}).first().click(),
    ])
    chat.on('pageerror', error => errors.push(error.message))
    await chat.waitForURL(origin + '/chat')
    await chat.locator('#connection').filter({hasText:'Live connection'}).waitFor({timeout:12000})
    assert.deepEqual(errors, [])
} finally {
    await browser.close()
}
