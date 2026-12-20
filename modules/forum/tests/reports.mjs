// 使用实际版主授权，覆盖不同副本重复提交、撤权和同一楼层的多份举报。
import {signIn} from '../../../tests/admin/blog_session.mjs'
import assert from 'node:assert/strict'

export async function reports({browser,errors,origin,replica,writer,reader,send,guest,draft,find}){
    const login=(who,site=origin,width=1280)=>signIn(browser,errors,site,who+'@example.test',width)
    const alice=await login('alice',origin,390)
    const bob=await login('bob',replica)
    const topic=await draft('Case for moderators')
    const root='/forum/topics/'+topic
    const path='forum-reports'
    const action=(client,resource,id,revision,op,body={},status=200)=>client('POST',resource+'/'+id+'/actions/'+op,{versions:{[id]:revision},...body},status)
    await action(writer.send,'forum-topics',topic,1,'post',{board_id:1})
    const request=async(page,site,endpoint,body,status)=>{
        const token=(await (await page.request.get(site+'/api/admin/v1/session')).json()).data.csrf_token
        const data=endpoint==='/replies'?{data:body,headers:{'X-CSRF-TOKEN':token}}:{form:{...body,_token:token}}
        const r=await page.request.post(site+root+endpoint,{...data,headers:{...data.headers,Accept:'application/json'},maxRedirects:0})
        assert.equal(r.status(),status,endpoint+' '+(await r.text()).slice(0,180))
    }
    const report=(client,site,n,reason,status=303)=>request(client.page,site,'/reports/'+n,{reason},status)
    await request(writer.page,replica,'/replies',{content:'Reply evidence',request_id:'reply-case-fixture'},201)
    await find(guest,origin,'/topics/'+topic)
    assert.equal(await guest.locator('.report').count(),0)
    await request(guest,origin,'/reports/0',{reason:'Guest'},401)
    await report(writer,replica,0,'Self',404)
    await report(writer,replica,1,'Self reply',404)
    await report(reader,origin,2,'Missing',404)
    await report(reader,origin,0,' ',422)
    await report(reader,origin,0,'X'.repeat(501),422)
    await Promise.all([report(reader,origin,0,'Private reason'),report(reader,replica,0,'Private reason')])
    await report(reader,origin,0,'Changed',409)
    const list=async(client,query='')=>(await client.send('GET',path+query,undefined,200)).data
    const detail=async(client,id,status=200)=>(await client.send('GET',path+'/'+id,undefined,status))?.data
    const decide=(client,id,version,op,status=200)=>action(client.send,path,id,version,op,{decision:'Review '+op},status)
    const [first]=await list(alice)
    assert.equal((await list(alice)).length,1)
    assert.equal(first.reporter_id,1)
    assert.equal(first.floor,0)
    assert.equal(first.evidence,undefined)
    assert.equal((await detail(alice,first.id)).evidence,'<script>bad()</script> '+'a'.repeat(540))
    await detail(reader,first.id,404)
    await detail(writer,first.id,404)
    await detail(bob,first.id,404)
    await decide(bob,first.id,1,'accept',404)
    await alice.page.goto(origin+'/admin/forum-reports?locale=en&record='+first.id)
    await alice.page.locator('.ant-drawer-footer').getByText('Accept',{exact:true}).waitFor()
    assert(await alice.page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    await decide(alice,first.id,1,'accept')
    await decide(alice,first.id,1,'dismiss',409)
    await decide(alice,first.id,2,'refer')
    if(process.env.FORUM_TEST_DRIVER==='sqlite'){
        await action(alice.send,path,first.id,3,'close_topic',{decision:'Rollback'},500)
        assert.equal((await detail(alice,first.id)).revision,3)
        await find(reader.page,origin,'/topics/'+topic)
        assert.equal(await reader.page.locator('h1 small').count(),0)
    }
    await decide(alice,first.id,3,'close_topic')
    assert.equal((await detail(alice,first.id)).state,'topic_locked')
    await find(reader.page,origin,'/topics/'+topic)
    assert.equal(await reader.page.locator('h1 small').innerText(),'Read only')
    assert(!(await reader.page.locator('body').innerText()).includes('Private reason'))
    const form=reader.page.locator('#floor-1 .report')
    await form.locator('summary').click()
    await form.locator('textarea').fill('First complaint')
    await form.locator('button').click()
    await reader.page.waitForURL(/reported=1/)
    await reader.page.locator('p[role=status]').waitFor()
    await report(alice,origin,1,'Second complaint')
    const [second]=await list(alice,'?search=complaint&filter[board_id]=1&filter[state]=pending')
    assert.equal((await list(alice)).length,2)
    await decide(alice,second.id,1,'accept')
    const assign=async(id,user_id)=>{
        const board=(await send('GET','forum-boards/'+id,undefined,200)).data
        await action(send,'forum-boards',id,board.revision,'assign',{user_id})
    }
    await assign(1,4)
    await detail(writer,second.id,404)
    await decide(writer,second.id,2,'refer',404)
    await assign(1,3)
    await action(bob.send,'forum-moderation',topic,3,'move',{board_id:2})
    await detail(alice,second.id,404)
    await decide(alice,second.id,2,'refer',404)
    const third=(await list(bob)).find(item=>item.reporter_id===2)
    await decide(bob,second.id,2,'refer')
    await decide(bob,third.id,1,'accept')
    await decide(bob,third.id,2,'refer')
    const close=async(client,site)=>{
        const token=(await (await client.page.request.get(site+'/api/admin/v1/session')).json()).data.csrf_token
        const r=await client.page.request.post(site+'/api/admin/v1/'+path+'/'+second.id+'/actions/close_reply',{headers:{'X-CSRF-TOKEN':token},data:{decision:'Review',versions:{[second.id]:3}}})
        return r.status()
    }
    assert.deepEqual((await Promise.all([close(bob,replica),close(bob,origin)])).sort(),[200,409])
    const done=await detail(bob,second.id)
    assert.equal(done.state,'reply_hidden')
    assert.equal(done.reviewer_id,3)
    assert.equal(done.evidence,'Reply evidence')
    assert(done.resolved_at)
    await find(reader.page,origin,'/topics/'+topic)
    assert.equal(await reader.page.locator('#floor-1').count(),0)
    await report(reader,replica,1,'Hidden',404)
    const [reply]=(await bob.send('GET','forum-replies?filter[topic_id]='+topic,undefined,200)).data
    assert.equal(reply.revision,2)
    await action(bob.send,'forum-replies',reply.id,2,'show_reply')
    await decide(bob,third.id,3,'close_reply',409)
    await decide(bob,third.id,3,'dismiss')
    await find(reader.page,origin,'/topics/'+topic)
    assert.equal(await reader.page.locator('#floor-1 p').innerText(),'Reply evidence')
    await report(alice,origin,0,'Fourth')
    const [last]=await list(bob,'?filter[state]=pending')
    await decide(bob,last.id,1,'dismiss')
    assert.equal((await detail(bob,last.id)).state,'dismissed')
    console.log('Report UI, deduplication, private evidence, reauthorization, conflicting decisions and restore PASS')
    return {alice,bob}
}
