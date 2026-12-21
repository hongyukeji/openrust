// 在独立上下文登录同一账号，审计关联号只串起其中一次登录的操作。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const origin of [first,second])assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const email='admin@example.test'
    const client=await browser.newContext()
    const api=first+'/api/admin/v1/'
    const token=(await (await client.request.get(api+'session')).json()).data.csrf_token
    const failed=await client.request.post(api+'login',{headers:{'X-CSRF-TOKEN':token},data:{email,password:'invalid-fixture-password'}})
    assert([401,422].includes(failed.status()),String(failed.status()))
    const user=await signIn(browser,errors,first,email,1280)
    const query=async(actor,path)=>(await actor.send('GET','audit?'+path,undefined,200)).data.items
    const password='event=admin.api.login&channel=password'
    const [row,denied]=await query(user,password)
    assert.equal(row.actor,'1')
    assert.match(row.session_ref,/^[a-zA-Z0-9]{32}$/)
    assert(row.platform)
    assert.equal(denied.status,failed.status())
    assert.equal(denied.actor,null)
    assert.equal(denied.ip,'127.0.0.1')
    assert.equal(row.ip,'127.0.0.1')
    const cookies=await user.page.context().cookies()
    assert(!cookies.some(c=>c.value===row.session_ref||c.value.includes(row.session_ref)))
    assert(!denied.session_ref)
    assert(!JSON.stringify(denied).includes('invalid-fixture-password'))
    const peer=await signIn(browser,errors,second,email,390)
    assert.notEqual((await query(peer,password))[0].session_ref,row.session_ref)
    for(const other of ['sms_code','email_code','passkey','socialite','two_factor']){
        assert.deepEqual(await query(peer,'event=admin.api.login&channel='+other),[])
    }
    const ref='session_ref='+row.session_ref
    for(const path of ['audit?session_ref=bad','audit?channel=passkey','audit?event=admin.api.login&channel=unknown','me/activity?'+ref]){
        await peer.send('GET',path,undefined,422)
    }
    await user.send('POST','blog-articles',{title:'Session marker',content:'fixture'},201)
    const token2=(await user.send('GET','session',undefined,200)).data.csrf_token
    const changes={title:'Private marker',versions:{1:1}}
    const headers={'X-CSRF-TOKEN':token2,'X-Request-ID':'audit-fixture-001'}
    const edit=await user.page.request.patch(api+'blog-articles/1',{headers,data:changes})
    assert.equal(edit.status(),200,await edit.text())
    assert.equal(edit.headers()['x-request-id'],'audit-fixture-001')
    await user.send('PATCH','blog-articles/1',changes,409)
    await user.send('POST','logout',{},204)
    const entries=await query(peer,ref)
    assert.equal(entries[0].event,'admin.api.logout')
    assert.equal(entries.at(-1).id,row.id)
    assert(entries.some(e=>e.event.startsWith('admin.api.blog-articles.')))
    assert(entries.every(e=>e.session_ref===row.session_ref&&e.actor==='1'))
    const changed=entries.find(e=>e.request_id==='audit-fixture-001')
    assert.equal(changed.status,200)
    assert.equal(changed.record,1)
    assert.deepEqual(changed.targets,['blog-articles:1'])
    assert.equal(changed.changes.old.revision,1)
    assert.equal(changed.changes.attributes.revision,2)
    assert(changed.changes.attributes.redacted.includes('title'))
    assert(entries.some(e=>e.status===409&&!e.changes&&!e.targets))
    assert(!JSON.stringify(entries).includes('Private marker'))
    const {page}=peer
    await page.goto(second+'/admin/audit?tab=logins&locale=en')
    const target=page.locator('tr').filter({has:page.locator('[title="admin.api.login"]')})
    await target.nth(1).locator('button').first().click()
    const link=page.locator('.audit-session')
    assert((await link.textContent()).includes(row.session_ref.slice(0,8)))
    await Promise.all([page.waitForResponse(r=>r.url().includes(ref)&&r.status()===200),link.click()])
    await page.locator('tr [title="admin.api.logout"]').first().waitFor()
    assert.equal(await target.count(),1)
    const editRows=page.locator('tr').filter({has:page.locator('[title="'+changed.event+'"]')})
    await editRows.filter({hasText:'200'}).last().locator('button').first().click()
    await page.getByText('audit-fixture-001',{exact:true}).waitFor()
    await page.getByText(/Redacted.*title/).waitFor()
    await page.keyboard.press('Escape')
    const [download]=await Promise.all([page.waitForEvent('download'),page.getByRole('button',{name:'Export page CSV'}).click()])
    const bytes=[]
    for await(const part of await download.createReadStream())bytes.push(part)
    const csv=Buffer.concat(bytes).toString()
    assert(csv.includes('audit-fixture-001'))
    assert(!csv.includes(row.session_ref))
    assert(!csv.includes('Private marker'))
    assert.equal(csv.trim().split('\r\n').length,entries.length+1)
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    assert.deepEqual(errors,[])
}finally{await browser.close()}
