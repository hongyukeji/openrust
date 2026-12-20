// 同部门主管派发，当前负责人处理。用不同浏览器上下文复验旧页面和直接请求。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,replica]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
assert.equal(new URL(replica).hostname,'127.0.0.1')

const browser=await chromium.launch()
const errors=[]
try {
    async function signIn(email,width){
        const api=(width===390?replica:origin)+'/api/admin/v1/'
        const ctx=await browser.newContext({locale:'en-US',viewport:{width,height:850}})
        const token=(await (await ctx.request.get(api+'session')).json()).data.csrf_token
        const response=await ctx.request.post(api+'login',{headers:{'X-CSRF-TOKEN':token},data:{email,password:'admin-session-fixture'}})
        assert.equal(response.status(),200)
        const headers={'X-CSRF-TOKEN':(await response.json()).data.csrf_token}
        const page=await ctx.newPage()
        page.on('pageerror',e=>errors.push(e.message))
        page.setDefaultTimeout(12000)
        async function send(method,path,data,status){
            const r=await ctx.request.fetch(api+path,{method,headers,data})
            assert.equal(r.status(),status,method+' '+path)
            if(status===200||status===201)return await r.json()
        }
        return {page,send}
    }
    const root=await signIn('admin@example.test',1280)
    for(const [user,name,abilities] of [[2,'Leads',['admin.access','admin.tasks.dispatch']],[3,'Writers',['admin.access','todo.view_any','todo.create','todo.view']]]){
        await root.send('POST','roles',{name,abilities},201)
        for(const id of user===2?[2]:[3,4,5])await root.send('PUT','roles/'+user+'/users/'+id,{},204)
    }
    for(const [kind,name] of [['departments','Editing'],['departments','Finance'],['positions','Editor']]){
        await root.send('POST','organization/'+kind,{name},201)
    }
    for(const member of ['2/1/1','3/1/1','4/1/1','5/2/1'])await root.send('PUT','organization/members/'+member,{},204)
    const lead=await signIn('m2@example.test',1280), first=await signIn('m3@example.test',390), next=await signIn('m4@example.test',390)
    const title='Review forum guidelines'
    await first.send('POST','todos',{title:'Private draft',status:'pending',content:'Do not share',priority:'normal'},201)
    await lead.send('GET','todos/1',undefined,403)
    const page=lead.page
    const open=page=>page.goto((page===lead.page?origin:replica)+'/admin/team-tasks?locale=en',{waitUntil:'networkidle'})
    const act=(page,name)=>page.getByRole('button',{name,exact:true}).click()
    const submit=async(page,path,status)=>{
        const [reply]=await Promise.all([page.waitForResponse(r=>new URL(r.url()).pathname==='/api/admin/v1/'+path&&r.request().method()!=='GET'),
            page.locator('.ant-drawer button[type=submit]').click()])
        assert.equal(reply.status(),status,path)
        await page.locator('.ant-drawer button[type=submit]').waitFor({state:'detached'})
    }
    const pick=async member=>{
        await page.locator('.ant-drawer .ant-select').last().click()
        await page.locator('.ant-select-item-option-content').filter({hasText:'Member'+member}).click()
    }
    await open(page)
    await page.getByText('Sent by me',{exact:true}).click()
    await act(page,'Assign task')
    await page.locator('#title').fill(title)
    await page.locator('#content').fill('Check the new guidelines')
    await page.locator('#due_at').fill('2038-01-01T12:00')
    await pick(3)
    await submit(page,'team-tasks',201)
    await page.getByText(title,{exact:true}).waitFor()
    assert(!((await page.locator('main').innerText()).includes('Private draft')))
    await act(page,'Remind')
    await submit(page,'team-tasks/1',204)
    await open(first.page)
    await first.page.getByText(/Last reminder/).waitFor()
    await act(first.page,'Submit result')
    await first.page.locator('#result').fill('Stale answer')
    await act(page,'Reassign')
    await pick(4)
    await submit(page,'team-tasks/1',204)
    await submit(first.page,'me/team-tasks/1',404)
    await first.page.getByText(title,{exact:true}).waitFor({state:'detached'})
    await open(next.page)
    await next.page.getByText(title,{exact:true}).waitFor()
    assert(await next.page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    await act(next.page,'Submit result')
    await next.page.locator('#result').fill('Reviewed successfully')
    await submit(next.page,'me/team-tasks/1',204)
    await act(page,'Refresh')
    await page.getByText(/Reviewed successfully/).waitFor()
    assert.equal((await first.send('GET','todos/1',undefined,200)).data.content,'Do not share')
    assert.deepEqual(errors,[])
    console.log('Team assignment, reminder, reassignment, stale mobile view, completion and private tasks PASS')
} finally {await browser.close()}
