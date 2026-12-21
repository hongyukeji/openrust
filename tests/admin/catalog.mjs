// 真实后台书签用当前会话权限解析，未知编号以及已撤权页面必须拒绝访问。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'

const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,membership]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
assert(['allowed','revoked'].includes(membership))
const api=origin+'/api/admin/v1/'
const browser=await chromium.launch()
try {
    const page=await browser.newPage({locale:'en-US'})
    const errors=[]
    page.on('pageerror',error=>errors.push(error.message))
    const http=page.request
    const session=await http.get(api+'session')
    assert.equal(session.status(),200)
    const login=await http.post(api+'login',{
        headers:{'X-CSRF-TOKEN':(await session.json()).data.csrf_token},
        data:{email:'admin@example.test',password:'admin-session-fixture'},
    })
    assert.equal(login.status(),200)
    const navigate=async id=>{
        const response=await page.goto(`${origin}/admin?locale=en&tab=page-${id}`)
        assert.equal(response?.status(),200)
    }
    const denied=async id=>{
        await navigate(id)
        await page.locator('main.page-body .ant-alert-warning').getByText('Access denied',{exact:true}).waitFor()
        assert.equal(await page.locator(`[data-frame], .catalog-planned, a[href*="page-${id}"], main .overview, main .member-grid`).count(),0)
    }

    if(membership==='allowed'){
        await denied('Z99')
        await navigate('U01')
        await page.locator('main .member-grid').waitFor()
        assert.equal((await http.get(api+'roles/members')).status(),200)
    }else{
        await denied('U01')
        assert.equal((await http.get(api+'roles/members')).status(),403)
    }
    assert.deepEqual(errors,[])
}finally{
    await browser.close()
}
