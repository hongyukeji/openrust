// 同一成员从三台设备登录，管理员只能撤销当前列表内、本人授权查看的会话。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const origin of [first,second])assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const admin=await signIn(browser,errors,first,'admin@example.test',390)
    const {send,page}=admin
    const role=(await send('POST','roles',{name:'Writers',abilities:['admin.access','admin.audit.view']},201)).data.id
    await send('PUT','roles/'+role+'/users/2',{},204)
    const member=await signIn(browser,errors,second,'m2@example.test',1280)
    const path='roles/members/2/devices'
    const proof={current_password:'admin-session-fixture'}
    await member.send('GET',path,undefined,403)
    await send('GET','roles/members/1/devices',undefined,403)
    const clients=[]
    for(const name of ['Alpha','Beta']){
        const ctx=await browser.newContext({userAgent:'Writer '+name})
        const api=second+'/api/admin/v1/'
        const csrf=(await (await ctx.request.get(api+'session')).json()).data.csrf_token
        const login=await ctx.request.post(api+'login',{headers:{'X-CSRF-TOKEN':csrf},data:{email:'m2@example.test',password:proof.current_password}})
        assert.equal(login.status(),200)
        clients.push(async()=> (await ctx.request.get(api+'audit')).status())
    }
    const list=async()=>(await send('GET',path,undefined,200)).data.items
    const rows=await list()
    assert.equal(rows.length,3)
    assert(rows.every(row=>row.ip==='127.0.0.1'&&row.last_activity&&!row.current&&/^[0-9a-f]{64}$/.test(row.device)))
    assert(!JSON.stringify(rows).includes(proof.current_password))
    const device=rows.find(row=>row.agent==='Writer Alpha').device
    await send('DELETE',path,{...proof,devices:[device,device]},422)
    await send('DELETE',path,{current_password:'wrong-password',devices:[device]},422)
    assert.equal(await clients[0](),200)
    // 仅调整浏览器显示时钟，验证筛选清空后不会保留批量操作。
    await page.clock.setFixedTime(new Date(Date.now()+10*60_000))
    await page.goto(first+'/admin/roles?tab=members&locale=en')
    await page.locator('.member-grid tbody tr').filter({hasText:'Member2'}).getByRole('button').last().click()
    await page.locator('.member-devices .ant-collapse-header').click()
    const cards=page.locator('.team-devices .ant-card')
    await cards.nth(2).waitFor()
    await page.locator('.team-devices .ant-select').click()
    await page.locator('.ant-select-item-option').filter({hasText:/^5 min$/}).click()
    await cards.first().waitFor({state:'detached'})
    assert.equal(await page.locator('.team-devices').getByRole('button',{name:/Revoke/}).count(),0)
    await page.locator('.team-devices .ant-select').click()
    await page.locator('.ant-select-item-option').filter({hasText:/^15 min$/}).click()
    await cards.nth(2).waitFor()
    assert.equal(await cards.count(),3)
    async function confirm(button,n){
        await button.click()
        const modal=page.locator('.ant-modal')
        await modal.locator('input[type=password]').fill(proof.current_password)
        const [r]=await Promise.all([page.waitForResponse(r=>r.url().endsWith('/'+path)&&r.request().method()==='DELETE'),modal.locator('button.ant-btn-primary').click()])
        assert.deepEqual((await r.json()).data,{revoked:n,changed:0})
        await modal.waitFor({state:'hidden'})
    }
    await confirm(cards.filter({hasText:'Writer Alpha'}).getByRole('button'),1)
    assert.equal(await clients[0](),401)
    assert.equal(await clients[1](),200)
    await confirm(page.locator('.team-devices').getByRole('button',{name:'Revoke listed sessions (2)'}),2)
    assert.equal(await clients[1](),401)
    await member.send('GET','audit',undefined,401)
    assert.deepEqual(await list(),[])
    const events=(await send('GET','audit?event=admin.api.members.devices.destroy',undefined,200)).data.items
    assert.deepEqual(events.filter(row=>row.status===200).map(row=>row.revoked),[2,1])
    assert(!JSON.stringify(events).includes(device))
    assert.deepEqual(errors,[])
}finally{await browser.close()}
