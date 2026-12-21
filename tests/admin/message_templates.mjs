// 同一模板键独立维护多语言草稿。发布后，历史文本与收件箱都不随草稿变化。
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
    const base='message-templates'
    const get=async(client,url)=>(await client.send('GET',url,undefined,200)).data
    const grant='admin.messages.manage'
    await actor.send('POST','roles',{name:'Editor',abilities:['admin.access',grant]},201)
    await actor.send('PUT','roles/2/users/2',{},204)
    const other=await signIn(browser,errors,second,'m2@example.test',1280)
    const draft={title:'Review {{name}}',body:'Hello {{name}}, check {{issue}}',variables:['name','issue']}
    const entry={code:'review',locale:'en',channel:'database',draft}
    for(const patch of [{variables:['issue']},{variables:['name','name']},{body:'{{issue}}{bad}'},{body:'{{issue}} {{body.html}}'},{title:'Subject\nHeader'}]){
        await actor.send('POST',base,{...entry,draft:{...draft,...patch}},422)
    }
    await actor.send('POST',base,{...entry,channel:'arbitrary'},422)
    await actor.send('POST',base,{...entry,locale:'../en'},422)
    const {page}=actor
    await page.goto(first+'/admin?tab=page-S11&locale=en')
    const panel=page.locator('.message-templates')
    const drawer=page.locator('.ant-drawer-open')
    const click=(parent,name)=>parent.getByRole('button',{name,exact:true}).click()
    const record=async(method,path,action,status)=>{
        const [r]=await Promise.all([page.waitForResponse(r=>r.url().endsWith('/api/admin/v1/'+path)&&r.request().method()===method),action()])
        assert.equal(r.status(),status)
    }
    await click(panel,'New template')
    await drawer.locator('#code').fill(entry.code)
    await drawer.locator('#title').fill(draft.title)
    await drawer.locator('#body').fill(draft.body)
    for(const name of draft.variables){
        await drawer.locator('#variables').fill(name)
        await drawer.locator('#variables').press('Enter')
    }
    await record('POST',base,()=>drawer.locator('button[type=submit]').click(),201)
    await drawer.waitFor({state:'hidden'})
    const [item]=await get(peer,base)
    assert.deepEqual(item.draft,draft)
    assert.equal(item.enabled,false)
    assert.equal(item.locale,'en')
    const path=base+'/'+item.id
    await peer.send('POST',base,{...entry,locale:'EN'},409)
    await other.send('GET',path+'/versions',undefined,404)
    await other.send('PATCH',path,{action:'publish',revision:1},404)
    const values={name:'Editor',issue:'{{name}}'}
    for(const bad of [{name:'Missing'},{...values,extra:'Surprise'},{...values,name:'\r\nBcc: a'},{...values,issue:''}]){
        await peer.send('POST',path+'/preview',{revision:1,values:bad},422)
    }
    await click(panel,'Preview')
    for(const [field,value] of Object.entries(values))await drawer.locator('#'+field).fill(value)
    await click(drawer,'Preview')
    await drawer.getByText('Hello Editor, check {{name}}',{exact:true}).waitFor()
    await click(drawer,'Send to myself')
    const ok=()=>page.locator('.ant-popconfirm .ant-btn-primary').click()
    await record('POST',path+'/test',ok,204)
    await drawer.getByText('Test accepted',{exact:true}).waitFor()
    await drawer.locator('button.ant-drawer-close').click()
    await drawer.waitFor({state:'hidden'})
    const inbox='notifications?type=admin.template'
    assert.deepEqual(await get(other,inbox),[])
    await actor.send('POST',path+'/test',{revision:1,values,to:'other@example.test'},422)
    await actor.send('POST',path+'/test',{revision:1,values,member:2},422)
    await actor.send('POST',path+'/test',{revision:1,values},429)
    const privateMail=await other.send('POST',base,{...entry,channel:'mail'},201)
    await other.send('POST',base+'/'+privateMail.data.id+'/test',{revision:1,values},403)
    const [sent]=await get(peer,inbox)
    assert.equal(sent.body,'Hello Editor, check {{name}}')
    await click(panel,'Publish version')
    await record('PATCH',path,ok,204)
    await panel.getByText('Enabled',{exact:true}).first().waitFor()
    await peer.send('PATCH',path,{action:'publish',revision:1},409)
    const zh={title:'审阅 {{name}}',body:'请检查 {{issue}}',variables:draft.variables}
    await peer.send('POST',base,{...entry,locale:'zh-Hans',draft:zh},201)
    const localized=await get(peer,base+'?locale=zh-Hans&enabled=0&channel=database')
    assert.equal(localized.length,1)
    assert.deepEqual(localized[0].draft,zh)
    assert.equal((await get(peer,base+'?enabled=1')).length,1)
    const next={...draft,body:'Revised {{issue}}'}
    await peer.send('PATCH',path,{action:'edit',revision:2,draft:next},204)
    await peer.send('POST',path+'/preview',{revision:2,values},409)
    assert.deepEqual((await get(actor,path+'/versions')).map(v=>v.definition),[draft])
    await peer.send('PATCH',path,{action:'publish',revision:3},204)
    await actor.send('PATCH',path,{action:'enable',revision:4,enabled:false},204)
    assert.deepEqual(await get(actor,base+'?enabled=1'),[])
    await actor.send('PATCH',path,{action:'enable',revision:5,enabled:true},204)
    assert.deepEqual((await get(peer,path+'/versions')).map(v=>v.definition),[next,draft])
    await peer.page.goto(second+'/admin/message-templates?locale=en')
    await click(peer.page.locator('.message-templates'),'Versions')
    await peer.page.locator('.ant-drawer-open').getByText(draft.body,{exact:true}).waitFor()
    await peer.page.locator('.ant-drawer-open').getByText(next.body,{exact:true}).waitFor()
    assert.equal((await get(actor,inbox))[0].body,sent.body)
    assert.deepEqual(errors,[])
    console.log('模板声明、语言与渠道、预览、本人试发、版本发布、启停与跨账号隔离通过')
}finally{
    await browser.close()
}
