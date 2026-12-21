// 真正提交与取消计划，独立 Worker 由 Rust 夹具在确认后启动。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const site of [first,second])assert.equal(new URL(site).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const actor=await signIn(browser,errors,first,'admin@example.test',1280)
    const peer=await signIn(browser,errors,second,'admin@example.test',390)
    const {page}=actor
    const send=async(client,path,data,status=200)=>(await client.send('POST',path,data,status))?.data
    const base='deliveries'
    const preview=base+'/preview'
    const get=async(client,path)=>(await client.send('GET',path,undefined,200)).data
    await send(actor,'roles',{name:'Editorial',abilities:['admin.access']},201)
    for(const id of [2,3])await actor.send('PUT','roles/2/users/'+id,{},204)
    for(const [kind,name] of [['departments','Editing'],['positions','Editor']]){
        await send(actor,'organization/'+kind,{name},201)
    }
    await actor.send('PUT','organization/members/2/1/1',{},204)
    const other=await signIn(browser,errors,second,'m2@example.test',390)
    await other.send('GET',base,undefined,403)
    const draft={title:'Published',body:'Hello {{name}}',variables:['name']}
    const {id}=await send(actor,'message-templates',{code:'review',locale:'en',channel:'database',draft},201)
    const endpoint='message-templates/'+id
    const plan={template:id,version:1,audience:{users:[2],roles:[2],departments:[1]},values:{name:'Private'}}
    await send(actor,preview,plan,409)
    await actor.send('PATCH',endpoint,{action:'publish',revision:1},204)
    await actor.send('PATCH',endpoint,{action:'edit',draft:{...draft,body:'Never {{name}}'},revision:2},204)
    for(const audience of [{},{users:[5]},{departments:[8]}])await send(actor,preview,{...plan,audience},422)
    const snapshot=await send(actor,preview,plan)
    assert.equal(snapshot.count,2)
    assert.equal(snapshot.body,'Hello Private')
    await send(other,base,{ticket:snapshot.ticket},403)
    await send(actor,base,{ticket:snapshot.ticket.slice(3)},422)
    await actor.send('DELETE','roles/2/users/3',{},204)
    await send(peer,base,{ticket:snapshot.ticket},409)
    await actor.send('PUT','roles/2/users/3',{},204)
    const later=await send(actor,preview,{...plan,scheduled_at:Math.floor(Date.now()/1000)+3600})
    await send(peer,base+'/test',{ticket:later.ticket},204)
    const scheduled=await send(peer,base,{ticket:later.ticket},202)
    const click=(parent,name)=>parent.getByRole('button',{name,exact:true}).first().click()
    const confirm=p=>p.locator('.ant-popconfirm .ant-btn-primary').click()
    await peer.page.goto(second+'/admin?tab=page-S13&locale=en')
    await click(peer.page.locator('.deliveries'),'Cancel schedule')
    await confirm(peer.page)
    await peer.page.getByText('Cancelled',{exact:true}).first().waitFor()
    await send(actor,base+'/'+scheduled.id+'/cancel',{},409)
    assert.equal((await get(actor,base+'?status=cancelled')).length,2)
    await page.goto(first+'/admin?tab=page-S12&locale=en')
    const panel=page.locator('.send-message')
    async function pick(kind,label){
        await panel.locator('.pick-'+kind).click()
        await page.locator('.ant-select-dropdown:not(.ant-select-dropdown-hidden) .ant-select-item-option').filter({hasText:label}).first().click()
        await page.keyboard.press('Escape')
    }
    await pick('templates','review')
    await panel.locator('#values_name').fill('Private')
    await pick('roles','Editorial')
    await pick('departments','Editing')
    await pick('users','Member2')
    const response=path=>page.waitForResponse(r=>r.url().endsWith('/api/admin/v1/'+path)&&r.request().method()==='POST')
    const [result]=await Promise.all([response(preview),click(panel,'Preview audience')])
    assert.equal(result.status(),200)
    const {ticket,count}= (await result.json()).data
    assert.equal(count,2)
    await panel.getByText('Hello Private',{exact:true}).waitFor()
    await click(panel,'Confirm delivery')
    const [saved,,repeat]=await Promise.all([response(base),confirm(page),send(peer,base,{ticket},202)])
    assert.equal(saved.status(),202)
    const batch=(await saved.json()).data.id
    assert.equal(batch,repeat.id)
    assert.equal((await send(actor,base,{ticket},202)).id,batch)
    const rows=await get(peer,base+'?status=queued&code=review')
    assert.deepEqual(rows.map(s=>s.user_id).sort(),[2,3])
    assert(!JSON.stringify(rows).includes('Private'))
    assert(!JSON.stringify(rows).includes('@example.test'))
    await send(actor,base+'/'+batch+'/cancel',{},409)
    await send(actor,base+'/'+batch+'/retry/'+rows[0].id,{attempt:1},409)
    await actor.send('PATCH',endpoint,{action:'publish',revision:3},204)
    await send(actor,preview,plan,409)
    await actor.send('DELETE','roles/2/users/3',{},204)
    assert.deepEqual(errors,[])
}finally{await browser.close()}
