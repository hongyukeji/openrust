// 举报人和被举报人不得处理本案，多份举报只隐藏一次。
import {signIn} from './blog_session.mjs'
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,replica]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
assert.equal(new URL(replica).hostname,'127.0.0.1')

const browser=await chromium.launch()
const errors=[]
try {
    const {send,page}=await signIn(browser,errors,origin,'admin@example.test',390)
    const path='blog-comment-reports'
    const grants=['admin.access','blog.report.view_any','blog.report.view','blog.report.dismiss','blog.report.uphold','blog.comment.view_any','blog.comment.view']
    const role=(await send('POST','roles',{name:'Case reviewer',abilities:grants},201)).data.id
    for(const id of [2,3,4])await send('PUT','roles/'+role+'/users/'+id,{},204)
    const reader=await signIn(browser,errors,replica,'m2@example.test',390)
    const peer=await signIn(browser,errors,origin,'m2@example.test',1280)
    const author=await signIn(browser,errors,origin,'m3@example.test',390)
    const extra=await signIn(browser,errors,origin,'m4@example.test',390)
    const report=async(view,site,id,reason,status)=>{
        const token=(await (await view.request.get(site+'/api/admin/v1/session')).json()).data.csrf_token
        const r=await view.request.post(site+'/blog/1/comments/'+id+'/reports',{headers:{Accept:'application/json'},form:{_token:token,reason},maxRedirects:0})
        assert.equal(r.status(),status,(await r.text()).slice(0,160))
    }
    const decide=(as,id,name,decision,status)=>as('POST',path+'/'+id+'/actions/'+name,{versions:{[id]:1},decision},status)
    const visible=async n=>{
        await page.goto(origin+'/blog/1?locale=en')
        assert.equal(await page.locator('.comment').count(),n)
        assert(!(await page.locator('body').innerText()).includes('Private reason'))
    }
    await report(author.page,origin,1,'Self',404)
    await report(reader.page,replica,1,'   ',422)
    await report(reader.page,replica,1,'x'.repeat(501),422)
    await Promise.all([report(reader.page,replica,1,'Private reason',303),report(peer.page,origin,1,'Private reason',303)])
    const [first]=(await send('GET',path,undefined,200)).data
    assert.equal(first.reporter_id,2)
    await reader.send('GET',path+'/'+first.id,undefined,404)
    await author.send('GET',path+'/'+first.id,undefined,404)
    await decide(reader.send,first.id,'dismiss','Mine',404)
    await decide(extra.send,first.id,'uphold','No hiding grant',403)
    await decide(send,first.id,'dismiss',' ',422)
    const form=reader.page.locator('#comment-2 .report')
    await reader.page.goto(replica+'/blog/1?locale=en')
    await form.locator('summary').click()
    await form.locator('textarea').fill('Second')
    await form.locator('button').click()
    await reader.page.waitForURL(/reported=1/)
    await report(extra.page,origin,1,'Third',303)
    const rows=(await send('GET',path,undefined,200)).data
    assert.equal(rows.length,3)
    const second=rows.find(row=>row.reason==='Second')
    const third=rows.find(row=>row.reason==='Third')
    await page.goto(origin+'/admin/'+path+'?locale=en')
    await page.getByRole('row').filter({hasText:'Private reason'}).waitFor()
    const detail=(await send('GET',path+'/'+first.id+'?blocks=1',undefined,200)).blocks
    assert.equal(detail[0].body,'Root')
    await decide(send,second.id,'dismiss','Valid reply',200)
    await visible(2)
    if(!process.env.REQUIRE_MYSQL&&!process.env.REQUIRE_POSTGRES){
        await decide(send,first.id,'uphold','Rollback',500)
        await visible(2)
        assert.equal((await send('GET',path+'/'+first.id,undefined,200)).data.revision,1)
    }
    await decide(send,first.id,'uphold','Confirmed',200)
    await decide(send,first.id,'uphold','Duplicate',409)
    await decide(send,third.id,'uphold','Already hidden',200)
    await visible(0)
    await report(reader.page,replica,2,'Parent hidden',404)
    assert.deepEqual(errors,[])
    console.log('Reporter and author isolation, moderation permissions, duplicate reports and branch counters PASS')
}finally{await browser.close()}
