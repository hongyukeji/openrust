// 两个副本分别产生和处置事件，读取原操作及处置记录，核对不可变性与权限。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const site of [first,second])assert.equal(new URL(site).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const owner=await signIn(browser,errors,first,'admin@example.test',1280)
    const {send}=owner
    const role=(await send('POST','roles',{name:'Observer',abilities:['admin.access','admin.audit.view']},201)).data.id
    for(const id of [2,3])await send('PUT','roles/'+role+'/users/'+id,{},204)
    const viewer=await signIn(browser,errors,second,'m2@example.test',1280)
    const member=await signIn(browser,errors,second,'m3@example.test',1280)
    const officer=await signIn(browser,errors,second,'admin@example.test',390)
    const read=async(client,query)=>(await client.send('GET','audit/risks?'+query,undefined,200)).data.items
    const path=id=>'audit/risks/'+id
    await viewer.send('POST','roles',{name:'Invalid'},403)
    const [denial]=await read(viewer,'risk=denied&severity=warning&state=open')
    assert.equal(denial.status,403)
    assert.equal(denial.actor,'2')
    await viewer.send('POST',path(denial.id),{result:'acknowledged'},403)
    assert.equal((await read(owner,'severity=high&risk=permissions')).filter(r=>r.event==='admin.api.roles.attach').length,2)
    const current_password='admin-session-fixture'
    const devices='roles/members/3/devices'
    const list=(await send('GET',devices,undefined,200)).data
    const device=(list.items??list)[0].device
    assert(device)
    const revoked=await send('DELETE',devices,{current_password,devices:[device]},200)
    assert.equal(revoked.data.revoked,1)
    await member.send('GET','audit',undefined,401)
    const [forced]=await read(viewer,'risk=revoke')
    assert.equal(forced.user,3)
    assert.equal(forced.revoked,1)
    const change='roles/members/3/password'
    const {revision}=(await send('GET',change,undefined,200)).data
    const password='Changed-Fixture-345!'
    await send('PUT',change,{current_password,revision,password,password_confirmation:password},204)
    const [reset]=await read(viewer,'risk=reset&severity=high')
    assert.equal(reset.user,3)
    assert.equal(reset.actor,'1')
    assert(!JSON.stringify(reset).includes(password))
    for(const bad of ['severity=abc','risk=wrong','state=other','before=0'])await send('GET','audit/risks?'+bad,undefined,422)
    await send('POST',path(reset.id),{result:'arbitrary'},422)
    await send('POST',path(reset.id),{result:'contained'},409)
    await send('POST',path(987654321),{result:'acknowledged'},404)
    const snapshot=async()=> (await send('GET','audit?event='+reset.event,undefined,200)).data.items[0]
    const original=await snapshot()
    const {page}=officer
    await page.goto(second+'/admin/audit?locale=en')
    await page.locator('.audit-risks').click()
    const card=page.locator('[data-risk="'+reset.id+'"]')
    const accept=async name=>{
        await card.getByRole('button',{name,exact:true}).click()
        await page.locator('.ant-popconfirm').getByRole('button',{name,exact:true}).click()
    }
    await accept('Acknowledge')
    await card.getByText('Acknowledged',{exact:true}).waitFor()
    assert.equal((await read(viewer,'risk=reset&state=acknowledged'))[0].acknowledged.actor,'1')
    await send('POST',path(reset.id),{result:'acknowledged'},409)
    await card.locator('.ant-select').click()
    await page.locator('.ant-select-item-option').filter({hasText:'Contained'}).click()
    await accept('Resolve')
    await card.getByText('Resolved',{exact:true}).waitFor()
    const [closed]=await read(viewer,'risk=reset&state=resolved')
    assert.equal(closed.resolved.result,'contained')
    assert.equal(closed.acknowledged.actor,'1')
    assert.deepEqual(await read(owner,'risk=reset&state=open'),[])
    assert.deepEqual(await read(owner,'risk=reset&state=acknowledged'),[])
    await send('POST',path(reset.id),{result:'verified'},409)
    assert.deepEqual(await snapshot(),original)
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    assert.deepEqual(errors,[])
}finally{await browser.close()}
