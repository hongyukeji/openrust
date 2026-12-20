// 只访问本机隔离服务。浏览器仍执行 CORS、会话 Cookie 与预检规则。
import assert from 'node:assert/strict'
import {execFileSync, spawn} from 'node:child_process'
import {once} from 'node:events'
import {mkdtempSync, rmSync} from 'node:fs'
import {createRequire} from 'node:module'
import {createServer} from 'node:net'
import {createServer as serve} from 'node:http'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {DatabaseSync} from 'node:sqlite'
import {setTimeout as delay} from 'node:timers/promises'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const binary = process.argv[2]
const listener = createServer()
listener.listen(0, '127.0.0.1')
await once(listener, 'listening')
const {port} = listener.address()
await new Promise(resolve => listener.close(resolve))
const desk = 'http://desk.admin.localhost'
const api = 'http://api.admin.localhost:' + port
const root = mkdtempSync(join(tmpdir(), 'admin-spa-'))
const database = join(root, 'site.sqlite')
const env = {...process.env, APP_BASE_PATH:root, APP_ENV:'testing', APP_KEY:'a'.repeat(32),
    APP_URL:api, APP_HOST:'127.0.0.1', APP_PORT:String(port), DB_CONNECTION:'sqlite',
    DB_URL:'', DATABASE_URL:'', DB_DATABASE:database, DB_PREFIX:'', CACHE_STORE:'file',
    SESSION_DRIVER:'file', SESSION_DOMAIN:'.admin.localhost', SESSION_SECURE_COOKIE:'false',
    QUEUE_CONNECTION:'sync', BCRYPT_ROUNDS:'4'}
const options = {cwd:root, env, timeout:30000}
const artisan = (...args) => execFileSync(binary,['artisan', ...args],options)
let server, browser
const front = serve((req,res)=>{
    res.writeHead(200, {'Content-Type':'text/html'})
    res.end('<title>Admin SPA</title>')
})

async function check(page) {
    return page.evaluate(async api => {
        const get = (path, options={}) => fetch(api + path, {
            credentials:'include', ...options, headers:{Accept:'application/json', ...options.headers},
        })
        const csrf = await get('/sanctum/csrf-cookie')
        const cookie = document.cookie.split('; ').find(row=>row.startsWith('XSRF-TOKEN='))
        const token = cookie && decodeURIComponent(cookie.slice('XSRF-TOKEN='.length))
        const state = await get('/api/admin/v1/session')
        const guest = (await state.json()).data
        const login = await get('/api/admin/v1/login', {
            method:'POST', headers:{'Content-Type':'application/json','X-XSRF-TOKEN':token || ''},
            body:JSON.stringify({email:'admin@example.test', password:'admin-session-fixture'}),
        })
        const active = (await login.json()).data
        if (!active?.csrf_token || active.csrf_token === guest.csrf_token) throw Error('登录后令牌未轮换')
        const me = await get('/api/admin/v1/me')
        const stale = await get('/api/admin/v1/logout', {method:'POST',headers:{'X-CSRF-TOKEN':guest.csrf_token}})
        const kept = await get('/api/admin/v1/me')
        const logout = await get('/api/admin/v1/logout', {method:'POST',headers:{'X-CSRF-TOKEN':active?.csrf_token || ''}})
        const after = await get('/api/admin/v1/me')
        return [csrf.status, !!token, guest.authenticated,login.status,active?.allowed,me.status,
            stale.status,kept.status,logout.status,after.status]
    },api)
}

try {
    front.listen(0,'127.0.0.1')
    await once(front, 'listening')
    const origin = desk + ':' + front.address().port
    env.ADMIN_TEST_ORIGIN = origin
    env.SANCTUM_STATEFUL_DOMAINS = new URL(origin).host
    new DatabaseSync(database).close()
    artisan('migrate','--force')
    const db = new DatabaseSync(database)
    try {
        db.exec("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')")
    } finally { db.close() }
    artisan('admin:user','1')
    server = spawn(binary,[],{cwd:root,env,stdio:'inherit'})
    for (let i=0; i<100; i++) {
        assert.equal(server.exitCode,null)
        if (await fetch('http://127.0.0.1:'+port+'/up').then(r=>r.ok,()=>false)) break
        await delay(100)
    }
    browser = await chromium.launch()
    const context = await browser.newContext()
    const baseline = process.argv.includes('--defaults')
    const expectedApi = await fetch('http://127.0.0.1:'+port+'/api/admin/v1/session', {
        headers:{Origin:origin,Accept:'application/json'},
    })
    assert.equal(expectedApi.status,200)
    assert.equal((await expectedApi.json()).data.authenticated,false)
    if (!baseline) {
        assert.equal(expectedApi.headers.get('access-control-allow-origin'),origin)
        assert.equal(expectedApi.headers.get('access-control-allow-credentials'),'true')
    }
    const page = await context.newPage()
    // 网络层必须收到真实的 200。DNS、代理或浏览器本地网络限制导致的失败不能算作 CORS 拒绝。
    const network = await context.newCDPSession(page)
    await network.send('Network.enable')
    const sessions = new Set()
    network.on('Network.requestWillBeSent', event => {
        if (event.request.url === api+'/api/admin/v1/session') sessions.add(event.requestId)
    })
    for (const site of [origin.replace('desk.', 'other.'),origin]) {
        await page.goto(site+'/')
        if (site === origin && !baseline) {
            assert.deepEqual(await check(page),[204,true,false,200,true,200,403,200,204,401])
        } else {
            const status = new Promise((resolve,reject) => {
                const timer = setTimeout(()=>reject(Error('未收到会话响应')),5000)
                const onResponse = event => {
                    if (!sessions.has(event.requestId)) return
                    network.off('Network.responseReceivedExtraInfo',onResponse)
                    clearTimeout(timer)
                    resolve(event.statusCode)
                }
                network.on('Network.responseReceivedExtraInfo',onResponse)
            })
            const blocked = await page.evaluate(api=>fetch(api+'/api/admin/v1/session',
                {credentials:'include'}).then(()=>false,e=>e instanceof TypeError),api)
            assert.equal(blocked,true)
            assert.equal(await status,200,'请求必须到达真实会话接口')
        }
    }
    console.log(baseline ? 'Default CORS rejects credentialed access PASS' : 'Cross-subdomain session, credentialed CORS, XSRF, rotation and logout PASS')
} finally {
    if (front.listening) front.close()
    if (browser) await browser.close()
    if (server?.exitCode === null && !server.signalCode) {
        const exit = once(server,'exit')
        server.kill('SIGINT')
        await exit
    }
    rmSync(root,{recursive:true,force:true})
}
