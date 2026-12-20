// 只在隔离宿主中更改登录策略。页面读取真实验证码，不在日志输出验证码或会话。
import assert from 'node:assert/strict'
import { createRequire } from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const origin=process.argv[2]
assert.equal(new URL(origin).hostname,'127.0.0.1')
const api=origin+'/api/admin/v1/'
const browser=await chromium.launch()
try{
    const admin=await browser.newContext()
    const http=admin.request
    const state=async client=>(await (await client.get(api+'session')).json()).data
    const guest=await state(http)
    assert.equal(guest.login_captcha,false)
    const credentials={email:'admin@example.test',password:'admin-session-fixture'}
    const response=await http.post(api+'login',{headers:{'X-CSRF-TOKEN':guest.csrf_token},data:credentials})
    assert.equal(response.status(),200)
    const headers={'X-CSRF-TOKEN':(await response.json()).data.csrf_token}
    const policy=api+'settings/ui_security'
    async function configure(enabled){
        const {values,revision}=(await (await http.get(policy)).json()).data
        const changed=await http.patch(policy,{headers,data:{original:values,revision,values:{login_captcha:enabled}}})
        assert.equal(changed.status(),204)
        assert.equal((await (await http.get(policy)).json()).data.values.login_captcha,enabled)
    }
    const page=await browser.newPage({locale:'en-US',viewport:{width:390,height:844}})
    page.setDefaultTimeout(9000)
    const errors=[]
    page.on('pageerror',e=>errors.push(e.message))
    const guestHttp=page.request
    const token={'X-CSRF-TOKEN':(await state(guestHttp)).csrf_token}
    assert.equal((await guestHttp.post(api+'login/captcha',{headers:token,data:{}})).status(),404)
    await configure(true)
    assert.equal((await state(guestHttp)).login_captcha,true)
    assert.equal((await guestHttp.post(api+'login',{headers:token,data:credentials})).status(),422)
    const next=()=>page.waitForResponse(r=>r.url()===api+'login/captcha')
    async function issued(action){
        const [reply]=await Promise.all([next(),action()])
        assert.equal(reply.status(),200)
        assert.match(reply.headers()['cache-control'],/no-store/)
        const {data}=await reply.json()
        assert.deepEqual(Object.keys(data).sort(),['audio','expires_in','id','image'])
        assert.equal(data.expires_in,120)
        await page.waitForFunction(uri=>{
            const img=document.querySelector('.login-captcha img')
            return img?.src===uri&&img.naturalWidth>0&&img.naturalHeight>0
        },data.image)
        return data.id
    }
    const first=await issued(()=>page.goto(origin+'/admin?locale=en'))
    const code=page.locator('#captcha')
    await code.fill('00000')
    const second=await issued(()=>page.getByRole('button',{name:'New image'}).click())
    assert.notEqual(first,second)
    assert.equal(await code.inputValue(),'')
    await page.getByRole('button',{name:'Play audio'}).click()
    await page.waitForFunction(()=>document.querySelector('.login-captcha audio').currentTime>0)
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    // 同一会话请求了新图，页面中的旧挑战必须失效且提交失败后自动换图。
    assert.equal((await guestHttp.post(api+'login/captcha',{headers:token,data:{}})).status(),200)
    await page.locator('[autocomplete=username]').fill(credentials.email)
    await page.locator('[autocomplete=current-password]').fill(credentials.password)
    await code.fill('12345')
    const login=page.waitForResponse(r=>r.url()===api+'login')
    const third=await issued(()=>page.locator('button[type=submit]').click())
    assert.equal((await login).status(),422)
    assert.notEqual(second,third)
    assert.equal((await state(guestHttp)).authenticated,false)
    await configure(false)
    await page.reload()
    await page.locator('[autocomplete=username]').fill(credentials.email)
    assert.equal(await code.count(),0)
    await page.locator('[autocomplete=current-password]').fill(credentials.password)
    await page.locator('button[type=submit]').click()
    await page.locator('.workspace').waitFor()
    assert.deepEqual(errors,[])
    console.log('Image and audio, no-store, stale challenge, rotation, setting recovery and login PASS')
}finally{await browser.close()}
