// 主管、普通成员与另一部门分开登录。第二副本读取工作台并检查撤回。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,replica]=process.argv
for(const site of [origin,replica])assert.equal(new URL(site).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const root=await signIn(browser,errors,origin,'admin@example.test',1280)
    const permission='admin.announcements.manage'
    const base='announcements'
    const api='/api/admin/v1/'
    for(const [name,abilities,users] of [['Editorial',['admin.access',permission],[2]],['Staff',['admin.access'],[3,4,5]]]){
        await root.send('POST','roles',{name,abilities},201)
        for(const id of users)await root.send('PUT','roles/'+(name==='Editorial'?2:3)+'/users/'+id,{},204)
    }
    for(const [kind,name] of [['departments','Editing'],['departments','Finance'],['positions','Editor'],['positions','Writer']]){
        await root.send('POST','organization/'+kind,{name},201)
    }
    const assign=(method,path)=>root.send(method,'organization/members/'+path,{},204)
    for(const path of ['2/1/1','3/1/1','3/1/2','5/2/1'])await assign('PUT',path)
    const lead=await signIn(browser,errors,origin,'m2@example.test',1280)
    const reader=await signIn(browser,errors,replica,'m3@example.test',390)
    const outsider=await signIn(browser,errors,replica,'m5@example.test',1280)
    const get=async(actor,path)=>(await actor.send('GET',path,undefined,200)).data
    const feed=actor=>get(actor,'me/announcements')
    const history=()=>get(lead,base)
    assert.deepEqual((await get(lead,base+'/departments')).map(d=>d.id),[1])
    assert.deepEqual((await get(root,base+'/departments')).map(d=>d.id),[0,1,2])
    const now=()=>Math.floor(Date.now()/1000)
    const draft={title:'Review window',content:'Check <b>release</b>',pinned:true,department_id:1,starts_at:0,expires_at:now()+86400}
    await reader.send('GET',base,undefined,403)
    await reader.send('POST',base,draft,403)
    await reader.page.goto(replica+'/admin?tab=page-S10&locale=en')
    await reader.page.locator('.ant-alert-warning').filter({hasText:'Access denied'}).waitFor()
    await reader.page.goto(replica+'/admin/announcements?locale=en')
    await reader.page.locator('.ant-alert-warning').filter({hasText:'Access denied'}).waitFor()
    assert.equal(await reader.page.locator('.announcements').count(),0)
    for(const department_id of [0,2])await lead.send('POST',base,{...draft,department_id},403)
    await lead.send('POST',base,{...draft,expires_at:now()-1},422)
    await lead.send('POST',base,{...draft,status:'published'},422)
    const {page}=lead
    await root.page.goto(origin+'/admin?tab=page-S10&locale=en')
    await root.page.locator('.announcements').waitFor()
    await root.page.getByRole('button',{name:'New announcement',exact:true}).click()
    const adminDrawer=root.page.locator('.ant-drawer-open')
    await adminDrawer.waitFor()
    assert.equal(await adminDrawer.getByText('All admin members',{exact:true}).count(),0)
    await adminDrawer.locator('button[type=submit]').click()
    await adminDrawer.locator('.ant-form-item-has-error:has(#department_id)').waitFor()
    await root.page.keyboard.press('Escape')
    await page.goto(origin+'/admin/announcements?locale=en')
    await page.locator('.announcements').waitFor()
    assert.ok((await page.locator('a[href*="/admin/announcements"]').count())>0)
    const panel=page.locator('.announcements')
    const click=(parent,name)=>parent.getByRole('button',{name,exact:true}).click()
    const drawer=page.locator('.ant-drawer-open')
    await click(panel,'New announcement')
    await drawer.locator('#title').fill('Draft notice')
    await drawer.locator('#content').fill(draft.content)
    await drawer.locator('#pinned').check()
    const expires=new Date(Date.now()+86400000)
    await drawer.locator('#end').fill(new Date(+expires-expires.getTimezoneOffset()*60000).toISOString().slice(0,19))
    const save=async(method,path,status)=>{
        const [response]=await Promise.all([
            page.waitForResponse(r=>r.url().endsWith(api+path)&&r.request().method()===method),
            drawer.locator('button[type=submit]').click()
        ])
        assert.equal(response.status(),status)
        await drawer.waitFor({state:'hidden'})
    }
    await save('POST',base,201)
    const path=base+'/1'
    const change=(action,revision,extra={},status=204)=>lead.send('PATCH',path,{action,revision,...extra},status)
    const preview=()=>get(lead,path+'/audience')
    await click(panel,'Edit')
    await drawer.locator('#title').fill(draft.title)
    await save('PATCH',path,204)
    await panel.getByText(draft.title,{exact:false}).last().waitFor()
    await change('edit',1,{draft},409)
    await root.send('GET',path+'/audience',undefined,404)
    await root.send('PATCH',path,{action:'publish',revision:2,count:2},404)
    assert.deepEqual(await feed(reader),[])
    assert.deepEqual((await preview()).sample.map(v=>v.id),[2,3])
    await assign('PUT','4/1/1')
    await change('publish',2,{count:2},409)
    assert.equal((await history())[0].status,'draft')
    assert.deepEqual(await feed(reader),[])
    await click(panel,'Preview audience')
    const modal=page.locator('.ant-modal')
    await modal.getByText(/Recipients 3/).waitFor()
    await modal.getByText('Member4 #4',{exact:true}).waitFor()
    await click(modal,'Publish')
    await panel.getByRole('button',{name:'Withdraw',exact:true}).waitFor()
    await change('publish',2,{count:3},409)
    await change('edit',3,{draft},409)
    await reader.send('PATCH',path,{action:'withdraw',revision:3},403)
    assert.deepEqual(await feed(outsider),[])
    await assign('PUT','5/1/1')
    assert.deepEqual(await feed(outsider),[])
    const [received]=await feed(reader)
    assert.equal(received.content,draft.content)
    assert.ok(received.pinned&&!('recipient_count' in received))
    console.log('草稿、目录授权、任职去重、人数变化回滚、发布与新增成员隔离通过')
    await reader.page.goto(replica+'/admin?locale=en')
    const notices=reader.page.locator('.announcement-feed')
    await notices.locator('.ant-collapse-header').filter({hasText:draft.title}).click()
    await notices.getByText(draft.content,{exact:true}).waitFor()
    assert.equal(await notices.locator('p b').count(),0)
    assert.ok(await reader.page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    const send=async values=>{
        const id=(await lead.send('POST',base,{...draft,pinned:false,...values},201)).data.id
        const route=base+'/'+id
        const {count,revision}=await get(lead,route+'/audience')
        await lead.send('PATCH',route,{action:'publish',count,revision},204)
        return id
    }
    const scheduled=await send({title:'Scheduled',starts_at:now()+3600})
    const ordinary=await send({title:'Ordinary'})
    assert.deepEqual((await feed(reader)).map(n=>n.id),[1,ordinary])
    assert.deepEqual((await get(lead,base+'?status=published&from='+(now()+600))).map(n=>n.id),[scheduled])
    await assign('DELETE','4/1/1')
    const former=await signIn(browser,errors,replica,'m4@example.test',390)
    assert.deepEqual(await feed(former),[])
    await click(panel,'Withdraw')
    await page.locator('.ant-popconfirm .ant-btn-primary').click()
    await panel.getByText(/Withdrawn /).waitFor()
    await click(notices,'Refresh')
    await notices.getByText('Ordinary',{exact:true}).waitFor()
    assert.equal(await notices.locator('.ant-collapse-header').filter({hasText:draft.title}).count(),0)
    assert.deepEqual((await feed(reader)).map(n=>n.id),[ordinary])
    await change('withdraw',3,{},409)
    const [retained]=await get(lead,base+'?status=withdrawn')
    assert.equal(retained.content,draft.content)
    assert.equal(retained.recipient_count,3)
    assert.ok(retained.withdrawn_at>=retained.published_at)
    await root.send('POST','organization/departments',{name:'Unstaffed'},201)
    const vacant=(await root.send('POST',base,{...draft,department_id:3},201)).data.id
    const vacancy=base+'/'+vacant
    assert.equal((await get(root,vacancy+'/audience')).count,0)
    await root.send('PATCH',vacancy,{action:'publish',revision:1,count:0},422)
    const siteId=(await root.send('POST',base,{...draft,department_id:0},201)).data.id
    const site=base+'/'+siteId
    const sitePreview=await get(root,site+'/audience')
    assert.equal(sitePreview.count,5)
    await root.send('PATCH',site,{action:'publish',revision:1,count:5},204)
    assert.deepEqual((await feed(former)).map(n=>n.id),[siteId])
    assert.deepEqual((await feed(outsider)).map(n=>n.id),[siteId,ordinary])
    const temporary=await send({title:'Expires soon',starts_at:now()+2,expires_at:now()+6})
    const visible=async()=> (await feed(reader)).some(row=>row.id===temporary)
    const waitUntil=async predicate=>{
        const limit=Date.now()+10000
        while(!await predicate()){
            assert.ok(Date.now()<limit,'公告未按期切换')
            await new Promise(resolve=>setTimeout(resolve,150))
        }
    }
    await waitUntil(visible)
    await waitUntil(async()=>!await visible())
    assert.equal((await history()).find(n=>n.id===temporary).status,'published')
    console.log('全站覆盖无任职成员、到期下架和历史保留通过')
    assert.deepEqual(errors,[])
    console.log('移动工作台、置顶、定时隔离、离职、撤回与历史通过')
}finally{
    await browser.close()
}
