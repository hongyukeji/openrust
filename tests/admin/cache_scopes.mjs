// 验证只读角色和精确失效操作。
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
    const role=(await a.send('POST','roles',{name:'Observers',abilities:['admin.access','admin.system.view']},201)).data.id
    await a.send('PUT','roles/'+role+'/users/2',{},204)
    const viewer=await signIn(browser,errors,second,'m2@example.test',1280)
    const read='dashboard/cache'
    const expire=read+'/front-page/invalidate'
    for(const [client,url] of [[a,first],[viewer,second]]){
        const {data}=await client.send('GET',read,undefined,200)
        assert.deepEqual(data.scopes,['front-page'])
        assert.equal(data.store,'database')
        assert.equal(data.configured_driver,'database')
        assert.equal(data.probe.status,'ok')
        assert.ok(data.probe.ms>=0)
        assert.equal(data.configuration_cached,true)
        assert.equal(data.hit_rate,null)
        assert(!JSON.stringify(data).includes('private-'))
        await client.page.goto(url+'/admin?tab=cache&locale=en')
        await client.page.getByText('front-page',{exact:true}).waitFor()
        await client.page.getByText('Hit rate',{exact:true}).waitFor()
        assert.equal(await client.page.getByRole('button',{name:'Invalidate'}).count(),client===a?1:0)
    }
    await viewer.page.getByRole('button',{name:'refresh-blog'}).click()
    await viewer.page.getByText('Locked',{exact:true}).waitFor()
    assert.deepEqual((await viewer.send('GET',read+'/refresh-feed/lock',undefined,200)).data,{locked:false})
    assert.deepEqual((await a.send('GET',read+'/refresh-blog/lock',undefined,200)).data,{locked:true})
    await a.send('GET',read+'/front-page/lock',undefined,404)
    await a.send('POST',read+'/refresh-blog/invalidate',{},404)
    await viewer.send('GET','dashboard/packages',undefined,403)
    for(const [client,url] of [[a,first],[viewer,second]]){
        const {data}=await client.send('GET','dashboard/system',undefined,200)
        assert.equal(data.application_version,'1.0.0+fixture')
        assert.equal(data.environment,'testing')
        assert.ok(data.metrics.uptime>0&&data.package_count>0)
        assert(!/private-|:\/\/|aaaaaaaaaaaaaaaa/.test(JSON.stringify(data)))
        await client.page.context().grantPermissions(['clipboard-read','clipboard-write'],{origin:url})
        await client.page.goto(url+'/admin?tab=system&locale=en')
        await client.page.bringToFront()
        await client.page.getByText('1.0.0+fixture',{exact:true}).waitFor()
        await client.page.locator('.ant-typography-copy').click()
        await client.page.locator('.ant-typography-copy-success').waitFor()
        const report=JSON.parse(await client.page.evaluate(()=>navigator.clipboard.readText()))
        assert.deepEqual(Object.keys(report).sort(),['admin','application_version','arch','build','environment','framework','os','os_version','package_count','route_count','uptime'])
        for(const key of Object.keys(report))if(key!=='uptime')assert.deepEqual(report[key],data[key])
        assert.ok(report.uptime>=data.metrics.uptime)
    }
    await a.page.goto(first+'/admin?tab=cache&locale=en')
    await viewer.send('POST',expire,{},403)
    await a.send('POST',read+'/unlisted/invalidate',{},404)
    await a.send('POST',expire,{key:'other'},422)
    await a.send('POST',expire+'?key=other',{},422)
    await a.page.getByRole('button',{name:'Invalidate'}).click()
    const [reply]=await Promise.all([a.page.waitForResponse(r=>r.request().method()==='POST'&&r.url().endsWith('/'+expire)),a.page.locator('.ant-popconfirm button.ant-btn-primary').click()])
    assert.equal(reply.status(),204)
    await a.page.getByText('Invalidated · front-page').waitFor()
    await a.send('POST',expire,{},204)
    assert.deepEqual(errors,[])
}finally{await browser.close()}
