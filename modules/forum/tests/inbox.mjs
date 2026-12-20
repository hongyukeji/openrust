import assert from 'node:assert/strict'
import {mark} from './marks.mjs'

export async function inbox({reader,writer,alice,bob,guest,find,origin,replica}){
    const action=(client,resource,id,version,name,data={})=>client.send('POST',resource+'/'+id+'/actions/'+name,{...data,versions:{[id]:version}},200)
    const board=(await reader.send('POST','forum-boards',{name:'Inbox tests',visibility:'members',review_required:true},201)).data.id
    await action(reader,'forum-boards',board,1,'assign',{user_id:2})
    const topic=(await writer.send('POST','forum-topics',{title:'Inbox topic',content:'Private draft @#1 @#1 @#4 @#999 an@#3 /@#3 @#3abc',kind:'discussion'},201)).data.id
    const path='/topics/'+topic
    const token=async who=>(await (await who.page.request.get(origin+'/api/admin/v1/session')).json()).data.csrf_token
    const unread=async()=>(await reader.send('GET','notifications?unread=1&type=forum.interaction',undefined,200)).meta.total
    const check=async(who,n,mention)=>{
        await find(who.page,replica,'/inbox?unread=1')
        const links=who.page.locator('main article a')
        assert.equal(await links.count(),n)
        if(n){
            assert.equal((await links.first().innerText()).trim(),mention?'Someone mentioned you':'New reply to a followed topic')
            assert(!(await who.page.locator('main').innerText()).includes('Private'))
            return links.first().getAttribute('href')
        }
    }
    await find(guest,origin,'/inbox',401)
    await find(reader.page,origin,'/inbox?unread=2',422)
    await action(writer,'forum-topics',topic,1,'post',{board_id:board})
    await check(reader,0)
    await action(alice,'forum-moderation',topic,2,'approve')
    const notice=await check(reader,1,true)
    assert.equal(await unread(),1)
    await check(writer,0)
    await check(bob,0)
    await find(bob.page,origin,notice.slice('/forum'.length),404)
    const forbidden=await bob.page.request.post(origin+notice+'/read',{form:{_token:await token(bob)},maxRedirects:0})
    assert.equal(forbidden.status(),404)
    await reader.page.locator('article a').click()
    await reader.page.waitForURL('**/forum'+path)
    await check(reader,1,true)
    await reader.page.locator('article button').click()
    await reader.page.waitForURL('**/forum/inbox')
    assert.equal(await unread(),0)
    await mark(reader,origin,path,'follow')
    await mark(bob,replica,path,'follow')
    const headers={'X-CSRF-TOKEN':await token(writer),Accept:'application/json'}
    const post=async(site,status)=>{
        const response=await writer.page.request.post(site+'/forum'+path+'/replies',{headers,data:{content:'Private reply @#1 @#1 @#4',request_id:'inbox-duplicate-request'}})
        assert.equal(response.status(),status,(await response.text()).slice(0,140))
    }
    await post(origin,201)
    await post(replica,200)
    await check(reader,0)
    const [r]=(await alice.send('GET','forum-replies?filter[topic_id]='+topic,undefined,200)).data
    await action(alice,'forum-replies',r.id,1,'approve')
    await post(origin,200)
    const link=await check(reader,1,true)
    await check(bob,1,false)
    assert.equal(await unread(),1)
    await reader.page.locator('article a').click()
    await reader.page.waitForURL('**/forum'+path+'?after=0#floor-1')
    assert.equal(await reader.page.locator('#floor-1 p').innerText(),'Private reply @#1 @#1 @#4')
    await action(alice,'forum-replies',r.id,2,'hide')
    await find(reader.page,origin,link.slice('/forum'.length),404)
    await reader.send('PUT','notifications/'+link.split('/').pop()+'/read',{},204)
    await check(reader,0)
    // 本场景单独启用了审核。恢复此版块，随后只对原有审核夹具检查迁移回滚保护。
    await reader.send('PATCH','forum-boards/'+board,{versions:{[board]:2},review_required:false},200)
    assert.equal((await reader.send('GET','forum-boards/'+board,undefined,200)).data.review_required,false)
    console.log('Mentions, follow overlap, self and draft exclusion, duplicate requests, hidden target, private reads and shared inbox PASS')
}
