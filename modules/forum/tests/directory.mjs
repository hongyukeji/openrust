import {inbox} from './inbox.mjs'
import {marks,mark,list} from './marks.mjs'
// 现场复用两个 HTTP 进程中的成员、管理员及跨版迁移后的主题。
import {posting} from './posting.mjs'
import {reviews} from './reviews.mjs'
import {attachments} from './attachments.mjs'
import {edits} from './edits.mjs'
import {merge} from './merge.mjs'
import {highlights} from './highlights.mjs'
import {reports} from './reports.mjs'
import {signIn} from '../../../tests/admin/blog_session.mjs'
import {sanctions} from './sanctions.mjs'
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,replica]=process.argv
for(const site of [origin,replica])assert.equal(new URL(site).hostname,'127.0.0.1')
const browser=await chromium.launch()
const errors=[]
try{
    const guest=await browser.newPage({locale:'en-US',javaScriptEnabled:false,viewport:{width:390,height:844}})
    const reader=await signIn(browser,errors,origin,'admin@example.test',390)
    const {send}=reader
    const writer=await signIn(browser,errors,replica,'editor@example.test',1280)
    const find=async(page,site,path,status=200)=>{
        const r=await page.goto(site+'/forum'+path+(path.includes('?')?'&':'?')+'locale=en')
        assert.equal(r.status(),status,path+' '+(await page.locator('body').innerText()).slice(0,160))
        if(status===200){
            assert.match(r.headers()['cache-control'],/no-store/)
            assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
        }
    }
    await find(guest,origin,'')
    assert.deepEqual(await guest.locator('main li a').allTextContents(),['Design'])
    await guest.getByText('Design',{exact:true}).click()
    assert.equal(await guest.locator('main li a').count(),0)
    await find(guest,origin,'/boards/2',404)
    await find(guest,origin,'/topics/1',404)
    await find(writer.page,replica,'/boards/1')
    await writer.page.getByText('UX',{exact:true}).click()
    await writer.page.getByText('Theme',{exact:true}).click()
    assert.equal(await writer.page.locator('#replies article').count(),2)
    assert.equal(await writer.page.locator('h1 small').innerText(),'Read only')
    await find(writer.page,replica,'/topics/3',404)
    await find(writer.page,replica,'/boards/3',404)
    const p=writer.page
    await find(guest,origin,'/topics/1001',404)
    await find(p,replica,'/boards/1000')
    assert.equal(await p.locator('main section:first-of-type li').count(),30)
    assert.equal(await p.locator('#topics li').count(),20)
    assert.equal(await p.locator('#topics li a').first().textContent(),'Topic 21')
    await p.locator('main > a[rel=next]').click()
    assert.deepEqual(await p.locator('main section:first-of-type li a').allTextContents(),['Board 32'])
    await p.locator('main > a[rel=prev]').click()
    await p.locator('#topics [rel=next]').click()
    assert.deepEqual(await p.locator('#topics li a').allTextContents(),['Topic 1'])
    await p.locator('#topics li a').click()
    assert.equal(await p.locator('#replies article').count(),30)
    assert.equal(await p.locator('#floor-2').count(),0)
    await p.locator('#replies [rel=next]').click()
    assert.deepEqual(await p.locator('#replies article p').allTextContents(),['Floor 32'])
    await p.locator('#replies > a').click()
    assert.equal(await p.locator('#floor-1 p').innerText(),'Floor 1')
    const board=async(name,parent_id,visibility)=>(await send('POST','forum-boards',{name,parent_id,visibility},201)).data.id
    const root=await board('Private group',0,'members')
    const child=await board('Nested group',root,'public')
    const leaf=await board('Accessible leaf',child,'public')
    const patch=(id,v,values,status=200)=>send('PATCH','forum-boards/'+id,{versions:{[id]:v},...values},status)
    const draft=async title=>(await writer.send('POST','forum-topics',{title,content:'<script>bad()</script> '+'a'.repeat(540),kind:'discussion'},201)).data.id
    const post=(id,status=200)=>writer.send('POST','forum-topics/'+id+'/actions/post',{board_id:leaf,versions:{[id]:1}},status)
    const text='Safe & <em>visible</em>'
    const id=await draft(text)
    await post(id)
    const url='/topics/'+id
    await find(guest,origin,'/boards/'+leaf,404)
    await find(guest,replica,url,404)
    await find(guest,origin,url+'/replies',404)
    await find(writer.page,replica,url)
    assert.equal(await writer.page.locator('nav a').count(),4)
    await patch(root,1,{parent_id:leaf},422)
    await patch(child,1,{parent_id:1})
    await find(guest,origin,'/boards/1')
    await guest.getByText('Nested group',{exact:true}).click()
    await guest.getByText('Accessible leaf',{exact:true}).click()
    await guest.getByText(text,{exact:true}).click()
    assert.equal(await guest.locator('main script, h1 em').count(),0)
    assert((await guest.locator('main article p').first().innerText()).startsWith('<script>'))
    await find(guest,replica,url)
    await patch(leaf,1,{locked:true})
    await patch(leaf,1,{locked:false},409)
    const filtered=await send('GET','forum-boards?filter[parent_id]='+child+'&filter[locked]=true',undefined,200)
    assert.deepEqual(filtered.data.map(b=>b.id),[leaf])
    const byLock=async (flag,status=200)=>send('GET','forum-boards?filter[parent_id]='+child+'&filter[locked]='+flag,undefined,status)
    assert.deepEqual((await byLock('false')).data,[])
    await byLock('unknown',422)
    await send('GET','forum-boards?filter[parent_id]=invalid',undefined,422)
    await find(guest,origin,url)
    assert.equal(await guest.locator('h1 small').innerText(),'Read only')
    const other=await draft('Next draft')
    await post(other,409)
    const reply=async status=>{
        const token=(await (await writer.page.request.get(replica+'/api/admin/v1/session')).json()).data.csrf_token
        const r=await writer.page.request.post(replica+'/forum'+url+'/replies',{headers:{Accept:'application/json','X-CSRF-TOKEN':token},data:{request_id:'board-visibility-test',content:'Reply after unlocking'}})
        assert.equal(r.status(),status,(await r.text()).slice(0,220))
    }
    await reply(409)
    await patch(leaf,2,{locked:false})
    assert.deepEqual((await byLock('0')).data.map(b=>b.id),[leaf])
    await reply(201)
    await post(other)
    await find(guest,origin,url)
    assert.equal(await guest.locator('#floor-1 p').innerText(),'Reply after unlocking')
    await marks({writer,reader,guest,origin,replica,url,find,text})
    await patch(child,2,{visibility:'closed'})
    await list(writer,origin,find,'bookmark',[])
    await mark(writer,replica,url,'follow','1',404)
    await find(writer.page,replica,url,404)
    await find(guest,origin,url+'/replies',404)
    await reply(404)
    await patch(child,3,{visibility:'public'})
    await list(writer,replica,find,'bookmark',[text])
    await mark(writer,origin,url,'bookmark','0')
    console.log('Locked topic marks, duplicate creation, independent cancellation, private list, ancestor closed and restored PASS')
    await find(guest,origin,url)
    await find(guest,origin,url+'?after=-1',422)
    await find(guest,origin,'?page=0',422)
    const {alice,bob}=await reports({browser,errors,origin,replica,writer,reader,send,guest,draft,find})
    await highlights({alice,bob,origin,replica,send,writer,guest,find})
    await merge({alice,bob,origin,replica,send,writer,guest,find,draft})
    await edits({alice,bob,origin,replica,writer,guest,find,draft})
    const file=await attachments({alice,bob,origin,replica,writer,reader,guest,find,draft})
    await reviews({file,alice,bob,origin,replica,writer,send,guest,find,draft})
    await posting({reader,writer,alice,draft,guest,find,origin})
    await inbox({reader,writer,alice,bob,guest,find,origin,replica})
    await sanctions({reader,writer,alice,bob,draft,guest,find,origin,replica})
    assert.deepEqual(errors,[])
    console.log('Nested boards, membership, moved and locked topics, closure, two replicas and script-free reading PASS')
}finally{await browser.close()}