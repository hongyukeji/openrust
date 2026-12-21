// 使用 Chromium 内置虚拟认证器，隔离的登录和管理应用分别使用独立账号库。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {invoke} from './pipe.mjs'
const {chromium,expect}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_TEST || 'playwright/test')
const {base,credentials,manage}=await invoke('start')
const api=base+'/api/admin/v1/'
const timeout=setTimeout(()=>{throw Error('认证器验收超时')},180000)
const browser=await chromium.launch()
try {
    const context=await browser.newContext({locale:'en-US'})
    const page=await context.newPage()
    const dev=await context.newCDPSession(page)
    await dev.send('WebAuthn.enable')
    await dev.send('WebAuthn.addVirtualAuthenticator',{options:{protocol:'ctap2',transport:'internal',hasResidentKey:true,hasUserVerification:true,isUserVerified:true,automaticPresenceSimulation:true}})
    const http=context.request
    const accept={Accept:'application/json'}
    const get=async url=>(await (await http.get(url)).json()).data
    const session=()=>get(api+'session')
    async function post(url,data,status){
        const result=await http.post(url,{headers:{...accept,'X-CSRF-TOKEN':(await session()).csrf_token},data})
        assert.equal(result.status(),status)
        return result
    }
    async function intercept(match,action){
        const [response]=await Promise.all([page.waitForResponse(match),action()])
        return response
    }
    async function factor(){
        const routes=(await session()).host_methods.two_factor
        assert.equal(Object.keys(routes).length,8)
        assert.ok(Object.values(routes).every(url=>url.startsWith('/user/')))
        function privateResponse(r){
            assert.equal(r.status(),200)
            assert.equal(r.headers()['cache-control'],'no-store, private')
        }
        async function state(enabled,pending){
            const response=await http.get(base+routes.status,{headers:accept})
            privateResponse(response)
            assert.deepEqual((await response.json()).data,{enabled,confirmation_required:pending})
        }
        const panel=page.locator('.two-factor')
        async function open(width){
            await page.setViewportSize({width,height:850})
            await page.goto(base+'/admin?tab=profile')
            await expect(panel).toBeVisible()
        }
        const submit=()=>panel.locator('button[type=submit]').click()
        async function unlock(password){
            await panel.locator('[autocomplete=current-password]').fill(password)
            await submit()
        }
        const action=name=>panel.getByRole('button',{name,exact:true}).click()
        async function confirm(name){
            await action(name)
            await page.locator('.ant-popconfirm').getByRole('button',{name,exact:true}).click()
        }
        async function codes(){
            const items=panel.locator('li code')
            await expect(items).toHaveCount(8)
            const rows=await items.allTextContents()
            assert.equal(new Set(rows).size,8)
            return rows
        }
        await open(390)
        await unlock('incorrect')
        await expect(panel.locator('.ant-alert-error')).toBeVisible()
        await expect(panel.locator('code')).toHaveCount(0)
        await unlock(credentials.password)
        const label='Set up authenticator'
        await expect(panel.getByRole('button',{name:label,exact:true})).toBeVisible()
        await state(false,false)
        const read=await intercept(r=>r.url()===base+routes.secret,()=>action(label))
        privateResponse(read)
        const secret=await panel.locator('code').innerText()
        assert.ok(secret===(await read.json()).data.secretKey)
        await state(false,true)
        assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth))
        await open(1440)
        await expect(panel.locator('code')).toHaveCount(0)
        await unlock(credentials.password)
        await action('Resume setup')
        assert.ok(await panel.locator('code').innerText()===secret)
        await panel.locator('[autocomplete=one-time-code]').fill(await invoke('otp',secret))
        privateResponse(await intercept(r=>r.url()===base+routes.codes&&r.request().method()==='GET',submit))
        const previous=await codes()
        await state(true,false)
        assert.ok(!(await panel.innerText()).includes(secret))
        await action('Close')
        await expect(panel.locator('code')).toHaveCount(0)
        await unlock(credentials.password)
        await confirm('Regenerate recovery codes')
        const fresh=await codes()
        assert.ok(previous.every(code=>!fresh.includes(code)))
        assert.ok(await page.evaluate(parts=>parts.every(p=>![location.href,JSON.stringify(sessionStorage),JSON.stringify(localStorage)].some(x=>x.includes(p))),[secret,...previous,...fresh]))
        await post(api+'logout',{},204)
        assert.ok((await (await post(base+'/login',credentials,200)).json()).data.two_factor)
        await post(base+'/two-factor-challenge',{recovery_code:previous[0]},422)
        assert.ok(!(await session()).authenticated)
        await post(base+'/two-factor-challenge',{recovery_code:fresh[0]},204)
        assert.ok((await session()).allowed)
        await open(390)
        await unlock(credentials.password)
        await confirm('Disable two-factor authentication')
        await expect(panel.getByText('Disabled',{exact:true})).toBeVisible()
        await state(false,false)
        await expect(panel.locator('code')).toHaveCount(0)
        await page.setViewportSize({width:1280,height:900})
    }
    await page.goto(base+'/admin?tab=password')
    await expect(page.locator('.passkey-login')).toBeVisible()
    assert.ok(!('forgot_password' in (await session()).host_methods))
    await expect(page.locator('a[href*="forgot-password"]')).toHaveCount(0)
    await page.locator('[autocomplete=username]').fill(credentials.email)
    await page.locator('[autocomplete=current-password]').fill(credentials.password)
    await page.keyboard.press('Enter')
    const panel=page.locator('.register-passkey')
    const submit=()=>panel.locator('button[type=submit]').click()
    await panel.locator('input#name').fill('Admin browser')
    await panel.locator('[autocomplete=current-password]').fill('incorrect')
    assert.equal((await intercept(r=>r.url().endsWith('/user/confirm-password'),submit)).status(),422)
    if(manage){
        const url=(await session()).host_methods.two_factor.status
        assert.equal((await http.get(base+url,{headers:accept})).status(),423)
    }
    await expect(panel.locator('.ant-alert-error')).toBeVisible()
    await panel.locator('[autocomplete=current-password]').fill(credentials.password)
    const saved=await intercept(r=>r.url().endsWith('/user/passkeys')&&r.request().method()==='POST',submit)
    assert.ok(saved.ok())
    assert.equal((await saved.json()).name,'Admin browser')
    if(manage) await factor()
    await post(api+'logout',{},204)
    const signIn=async()=>assert.ok((await intercept(r=>r.url().endsWith('/passkeys/login'),()=>page.locator('.passkey-login').click())).ok())
    await page.reload({waitUntil:'networkidle'})
    const before=await session()
    assert.ok(!before.authenticated&&!('register' in before.host_methods)&&!('two_factor' in before.host_methods))
    await signIn()
    await expect(page.locator('.workspace')).toBeVisible()
    const after=await session()
    assert.ok(after.allowed&&after.csrf_token!==before.csrf_token)
    assert.equal((await get(api+'me')).id,1)
    for(const [event,action] of [['login','passkey'],['login','password'],['passkeys.store','passkey']]){
        const {items}=await get(api+'audit?event=admin.api.'+event)
        assert.ok(items.some(row=>row.action===action&&row.actor==='1'&&row.status>=200&&row.status<300))
    }
    await post(api+'logout',{},204)
    await invoke('change','INSERT INTO admin_suspensions(user_id) VALUES (1)',[[]])
    await page.reload({waitUntil:'networkidle'})
    await signIn()
    const denied=await session()
    assert.ok(denied.authenticated&&!denied.allowed&&!('register' in denied.host_methods)&&!('two_factor' in denied.host_methods))
    assert.equal((await http.get(api+'me',{headers:accept})).status(),403)
    await expect(page.locator('.workspace')).toHaveCount(0)
    await post(api+'logout',{},204)
    await invoke('change','DELETE FROM admin_suspensions WHERE user_id=1',[[]])
} finally {
    await browser.close()
    clearTimeout(timeout)
    process.stdin.destroy()
}
