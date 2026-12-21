// 在独立端口提供普通网页。只有独立的管理员会话可执行撤稿。
import {createServer} from 'node:http'
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {once} from 'node:events'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [port, section, review] = process.argv.slice(2).map(Number)
const site = 'http://localhost:' + port
const api = site + '/api/v1/cms/entries'
const server = createServer((req,res) => {
    res.writeHead(200,{'Content-Type':'text/html; charset=utf-8'})
    res.end(`<!doctype html><meta name="viewport" content="width=device-width">
    <title>Reader</title><h1>News</h1>
    <button id="load">Refresh</button><button id="bad">Invalid filter</button>
    <main></main>
    <script>
    const main = document.querySelector('main')
    async function read(url, list) {
        main.replaceChildren()
        const response = await fetch(url, {credentials:'omit'})
        if (!response.ok) { main.textContent = 'HTTP ' + response.status; return }
        const {data} = await response.json()
        if (!list) { main.textContent = data.content; return }
        if (!data.length) { main.textContent = 'Empty'; return }
        for (const item of data) {
            const btn = document.createElement('button')
            btn.textContent = item.title
            btn.onclick = () => read('${api}/'+item.id,false)
            main.append(btn)
        }
    }
    document.querySelector('#load').onclick = () => read('${api}?section=${section}&content_locale=en',true)
    document.querySelector('#bad').onclick = () => read('${api}?section=-1',true)
    </script>`)
})
server.listen(0,'127.0.0.1')
await once(server,'listening')
const browser = await chromium.launch()
try {
    const reader = await browser.newPage({viewport:{width:390,height:844}})
    reader.setDefaultTimeout(5000)
    const seen=[]
    reader.on('request',request=>{ if(request.url().startsWith(site+'/')) seen.push(request.url()) })
    await reader.goto('http://127.0.0.1:'+server.address().port)
    const load = () => reader.locator('#load').click()
    await reader.locator('#bad').click()
    await reader.getByText('HTTP 422').waitFor()
    await load()
    const button = reader.getByRole('button',{name:'News <b>'})
    await button.click()
    await reader.getByText('Public <script>').waitFor()
    assert.equal(await reader.locator('main script').count(),0)
    await load()
    await button.waitFor()
    const admin = await browser.newPage()
    const base = site + '/api/admin/v1/'
    const session = await admin.request.get(base+'session')
    const login = await admin.request.post(base+'login',{headers:{'X-CSRF-Token':(await session.json()).data.csrf_token,Accept:'application/json'},data:{email:'contact@example.test',password:'admin-session-fixture'}})
    assert.equal(login.status(),200)
    const withdraw = await admin.request.post(base+'cms-reviews/'+review+'/actions/withdraw',{headers:{'X-CSRF-Token':(await login.json()).data.csrf_token,Accept:'application/json'},data:{versions:{[review]:2}}})
    assert.equal(withdraw.status(),200)
    await button.click()
    await reader.getByText('HTTP 404').waitFor()
    await load()
    await reader.getByText('Empty').waitFor()
    assert.ok(seen.length>=6 && seen.every(url=>url.startsWith(api)))
    console.log('CMS reader PASS',seen.length)
} finally {
    await browser.close()
    server.close()
}
