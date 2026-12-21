// 在验收进程独占的临时根目录协调两个真实实例的互斥测试。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const origin of [first,second])assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const a=await signIn(browser,errors,first,'admin@example.test',390)
    const b=await signIn(browser,errors,second,'admin@example.test',1280)
    const role=(await a.send('POST','roles',{name:'Schedule readers',abilities:['admin.access','admin.schedule.view']},201)).data.id
    await a.send('PUT','roles/'+role+'/users/2',{},204)
    const viewer=await signIn(browser,errors,second,'m2@example.test',1280)
    const path='dashboard/schedule'
    const state=async c=>(await c.send('GET',path,undefined,200)).data
    const data=await state(a)
    assert.equal(data.heartbeat.status,'unknown')
    const task=name=>data.tasks.find(t=>t.name===name)
    const id=task('Rebuild index').id
    const run=path+'/'+id+'/run'
    const history=path+'/'+id+'/history'
    assert.equal(task('Rebuild index').manual,true)
    assert.equal(task('Rebuild index').has_mutex,false)
    assert.equal(task('Automatic only').manual,false)
    await viewer.send('POST',run,{},403)
    await a.send('POST',run,{command:'inspire'},422)
    await a.send('POST',path+'/'+task('Automatic only').id+'/run',{},404)
    await a.send('POST',path+'/'+task('Failure path').id+'/run',{},409)
    await a.send('POST',path+'/'+'0'.repeat(64)+'/run',{},404)
    await a.send('GET',history+'?before=-1',undefined,422)
    const fs=await import('node:fs/promises')
    const {setTimeout:wait}=await import('node:timers/promises')
    await fs.writeFile('hold','yes',{flag:'wx'})
    const firstRun=a.send('POST',run,{},204)
    try{
        for(let i=0;i<100;i++){
            if(await fs.stat('entered').catch(()=>null))break
            await wait(50)
        }
        assert.equal(await fs.readFile('entered','utf8'),'yes')
        assert.equal((await state(b)).tasks.find(t=>t.id===id).has_mutex,true)
        await b.send('POST',run,{},409)
    }finally{
        await fs.unlink('hold')
        await firstRun
    }
    const rows=(await viewer.send('GET',history,undefined,200)).data
    assert.deepEqual(rows.map(r=>r.status),['succeeded','skipped'])
    assert.equal(rows[1].reason,'policy_or_mutex')
    assert.deepEqual((await b.send('GET',history+'?before='+rows[0].id,undefined,200)).data,[rows[1]])
    assert(!JSON.stringify(rows).includes('private-'))
    const show=async client=>{
        await client.page.goto((client===a?first:second)+'/admin?tab=schedule&locale=en')
        const row=client.page.locator('tbody tr').filter({hasText:'Rebuild index'})
        await row.waitFor()
        return row
    }
    const read=await show(viewer)
    const search=viewer.page.getByPlaceholder('Scheduled tasks')
    await search.fill('automatic')
    await viewer.page.getByText('Automatic only',{exact:true}).waitFor()
    await read.waitFor({state:'hidden'})
    await search.fill('')
    await viewer.page.getByRole('combobox',{name:'Result',exact:true}).click()
    await viewer.page.locator('.ant-select-item-option').filter({hasText:'succeeded'}).click()
    await viewer.page.getByText('Automatic only',{exact:true}).waitFor({state:'hidden'})
    await read.waitFor()
    assert.equal(await read.getByRole('button',{name:'Run now'}).count(),0)
    await read.getByRole('button',{name:'Run history'}).click()
    await viewer.page.getByRole('dialog').getByText('skipped',{exact:true}).waitFor()
    const row=await show(a)
    await row.getByRole('button',{name:'Run now'}).click()
    const [reply]=await Promise.all([a.page.waitForResponse(r=>r.request().method()==='POST'&&r.url().endsWith('/'+run)),a.page.locator('.ant-popconfirm button.ant-btn-primary').click()])
    assert.equal(reply.status(),204)
    const after=await state(b)
    assert.equal(after.tasks.find(t=>t.id===id).has_mutex,false)
    assert.equal(after.heartbeat.status,'unknown')
    assert.equal(after.tasks.find(t=>t.id===id).last.status,'succeeded')
    assert.equal(after.tasks.find(t=>t.id===id).last.source,'manual')
    assert(!JSON.stringify(after).includes('private-'))
    assert.deepEqual(errors,[])
}finally{await browser.close()}
