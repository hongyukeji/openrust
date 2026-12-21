// 轮询活动、任务积压和操作审计必须分别验证。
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
    const role=(await send('POST','roles',{name:'Observers',abilities:['admin.access','admin.queue.view','admin.failures.view']},201)).data.id
    await send('PUT','roles/'+role+'/users/2',{},204)
    const observer=await signIn(browser,errors,second,'m2@example.test',1280)
    await observer.send('POST','dashboard/queue/pause',{},403)
    await send('GET','dashboard/queue?connection=database&queue=not-registered',undefined,404)
    await send('GET','dashboard/queue?minutes=7',undefined,422)
    for(const [site,client] of [[first,page],[second,observer.page]]){
        await client.goto(site+'/admin?tab=queue&locale=en')
        await client.getByText('No activity recorded',{exact:true}).first().waitFor()
        await client.getByText('Pending',{exact:true}).first().waitFor()
        if(site===second)assert.equal(await client.getByRole('button',{name:'Pause',exact:true}).count(),0)
    }
    const id='22222222-2222-4222-9222-000000000261'
    const missing='22222222-2222-4222-9222-000000000262'
    const rows=(await observer.send('GET','dashboard/failures',undefined,200)).data.items
    assert.equal(rows.length,1)
    assert.equal(rows[0].id,id)
    assert.equal(rows[0].exception,'[redacted]')
    assert(!JSON.stringify(rows).includes('hidden-'))
    const action='dashboard/failures/delete'
    await observer.send('POST',action,{ids:[id]},403)
    await send('POST',action,{ids:[id,id]},422)
    const expected=[{id,status:'deleted'},{id:missing,status:'missing'}]
    assert.deepEqual((await send('POST',action,{ids:[id,missing]},200)).data.items,expected)
    const reader=await signIn(browser,errors,second,'admin@example.test',1280)
    const events=(await reader.send('GET','audit?event=admin.api.failures.delete',undefined,200)).data.items
    const record=events.find(row=>row.status===200)
    assert.equal(record.actor,'1')
    assert.deepEqual(record.results,expected)
    assert(!JSON.stringify(events).includes('hidden-'))
    assert.deepEqual((await observer.send('GET','dashboard/failures',undefined,200)).data.items,[])
    assert.deepEqual(errors,[])
}finally{await browser.close()}
