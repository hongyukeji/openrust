// 在两个独立进程中核对审核、父子隐藏、并发重放和重新授权。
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
    const second=await signIn(browser,errors,replica,'admin@example.test',1280)
    const role=(await send('POST','roles',{name:'Reviewer',abilities:['admin.access','blog.review.view_any','blog.comment.view_any','blog.comment.view','blog.comment.approve','blog.comment.reject','blog.comment.reply','blog.comment.hide','blog.comment.show_comment','blog.review.withdraw']},201)).data.id
    await send('PUT','roles/'+role+'/users/2',{},204)
    const editor=await signIn(browser,errors,replica,'m2@example.test',390)
    const guest=await browser.newPage({javaScriptEnabled:false,locale:'en-US',viewport:{width:390,height:850}})
    const path='blog-comments'
    const change=(as,id,name,version=1,status=200,data={})=>as('POST',path+'/'+id+'/actions/'+name,{versions:{[id]:version},...data},status)
    const read=async(count,bodies)=>{
        const r=await guest.goto(replica+'/blog/1?locale=en')
        assert.equal(r.status(),200,(await guest.locator('body').innerText()).slice(0,180))
        assert.equal(await guest.locator('#comments h2').innerText(),'Comments ('+count+')')
        assert.deepEqual(await guest.locator('.comment p').allInnerTexts(),bodies)
        assert.equal(await guest.locator('#comments form').count(),0)
        assert.equal(await guest.locator('.comment em').count(),0)
        assert(await guest.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    }
    const post=async(view,site,form,status,article=1)=>{
        const token=(await (await view.request.get(site+'/api/admin/v1/session')).json()).data.csrf_token
        const r=await view.request.post(site+'/blog/'+article+'/comments',{form:{_token:token,...form},headers:{Accept:'application/json'},maxRedirects:0})
        assert.equal(r.status(),status,(await r.text()).slice(0,180))
    }
    const body='<em>First</em>'
    const data={content:body,request_id:'a'.repeat(32)}
    await read(0,[])
    await post(guest,origin,data,401)
    await post(page,origin,data,404,3)
    await post(page,origin,{...data,content:'   '},422)
    await post(page,origin,{...data,content:'x'.repeat(4001)},422)
    await Promise.all([post(page,origin,data,303),post(second.page,replica,data,303)])
    await post(page,origin,{...data,content:'Replaced'},409)
    await read(0,[])
    const root=(await editor.send('GET',path,undefined,200)).data[0].id
    await change(send,root,'approve',1,403)
    await post(page,origin,{...data,parent_id:root},404)
    await change(editor.send,root,'approve')
    await change(editor.send,root,'approve',1,409)
    await read(1,[body])
    await post(page,origin,{...data,parent_id:root},404,2)
    await editor.page.goto(replica+'/blog/1?locale=en')
    const row=editor.page.locator('.comment')
    await row.getByText('Reply',{exact:true}).click()
    await row.locator('textarea[name=content]').fill('Child')
    const redirect=editor.page.waitForResponse(r=>r.url().endsWith('/comments')&&r.request().method()==='POST')
    await row.getByRole('button',{name:'Submit for review'}).click()
    assert.equal((await redirect).status(),303)
    await editor.page.waitForURL(/submitted=1/)
    const child=(await send('GET',path,undefined,200)).data.find(c=>c.content==='Child')
    assert.equal(child.parent_id,root)
    await change(send,child.id,'approve')
    await change(editor.send,child.id,'reply',2,200,{body:'Third'})
    const last=(await send('GET',path,undefined,200)).data.find(c=>c.content==='Third')
    assert.equal(last.parent_id,child.id)
    await change(send,last.id,'approve')
    await read(3,[body,'Child','Third'])
    await change(send,child.id,'hide',3)
    await read(1,[body])
    await change(editor.send,root,'hide',2)
    await read(0,[])
    await post(page,origin,{...data,parent_id:last.id},404)
    await change(editor.send,root,'show_comment',3)
    await read(1,[body])
    await change(send,child.id,'show_comment',4)
    await read(3,[body,'Child','Third'])
    await post(page,origin,{content:'Private',request_id:'b'.repeat(32)},303)
    const rejected=(await editor.send('GET',path,undefined,200)).data.find(c=>c.content==='Private')
    await change(editor.send,rejected.id,'reject',1,422)
    await change(editor.send,rejected.id,'reject',1,200,{reason:'Off topic'})
    await read(3,[body,'Child','Third'])
    await editor.page.goto(replica+'/admin/blog-comments?locale=en')
    await editor.page.getByRole('row').filter({hasText:'Child'}).waitFor()
    await send('DELETE','roles/'+role+'/users/2',undefined,204)
    await change(editor.send,root,'hide',4,403)
    await editor.send('GET',path,undefined,403)
    await read(3,[body,'Child','Third'])
    assert.deepEqual(errors,[])
    console.log('Concurrent comment replay, moderation, nested hide and restore, reply UI and revocation PASS')
}finally{await browser.close()}
