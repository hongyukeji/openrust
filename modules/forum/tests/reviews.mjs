import assert from 'node:assert/strict'

export async function reviews({file,alice,bob,origin,replica,writer,send,guest,find,draft}){
    const desk='forum-moderation'
    const replies='forum-replies'
    const boards='forum-boards'
    const action=(client,resource,id,version,name,status=200,data={})=>
        client.send('POST',resource+'/'+id+'/actions/'+name,{...data,versions:{[id]:version}},status)
    const board=(await send('POST',boards,{name:'Review desk',visibility:'public',review_required:true},201)).data.id
    await action({send},boards,board,1,'assign',200,{user_id:2})
    const topic=async title=>{
        const id=await draft(title)
        await action(writer,'forum-topics',id,1,'post',200,{board_id:board})
        return id
    }
    const id=await topic('Moderated entry')
    const path='/topics/'+id
    const url=origin+'/forum'+path
    const read=async (client,resource,id)=>(await client.send('GET',resource+'/'+id,undefined,200)).data
    const list=async(client,resource,args)=>(await client.send('GET',resource+'?filter[state]=pending&'+args,undefined,200)).data
    const token=async client=>(await (await client.page.request.get(origin+'/api/admin/v1/session')).json()).data.csrf_token
    const reply=async(client,key,status,quoted_floor)=>{
        const r=await client.page.request.post(url+'/replies',{data:{request_id:'review-request-'+key,content:'Review text '+key,quoted_floor,attachment_ids:key==='second'?[file]:undefined},headers:{'X-CSRF-TOKEN':await token(client),Accept:'application/json'}})
        assert.equal(r.status(),status,(await r.text()).slice(0,220))
        if(status<300)return (await r.json()).data
    }
    await find(guest,replica,path,404)
    await find(guest,origin,'/boards/'+board+'?search=Moderated')
    assert.equal(await guest.locator('#topics li').count(),0)
    await reply(writer,'too-early',409)
    assert.deepEqual((await list(alice,desk,'filter[board_id]='+board)).map(row=>row.id),[id])
    await action(bob,desk,id,2,'approve',404)
    await action(alice,desk,id,2,'lock',404)
    await alice.page.goto(origin+'/admin/forum-moderation?locale=en&record='+id)
    for(const label of ['Approve','Reject'])await alice.page.locator('.ant-drawer-footer').getByText(label,{exact:true}).waitFor()
    assert(await alice.page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    await action(alice,desk,id,2,'approve')
    await action(alice,desk,id,2,'reject',409)
    await find(guest,replica,path)
    const rejected=await topic('Rejected entry')
    await action(alice,desk,rejected,2,'reject')
    assert.equal((await read(writer,'forum-topics',rejected)).state,'rejected')
    await find(guest,origin,'/topics/'+rejected,404)
    await action(alice,desk,rejected,3,'approve',404)
    const own=await reply(alice,'own',201)
    assert.deepEqual(own,{floor:1,state:'pending'})
    assert.deepEqual(await reply(alice,'own',200),own)
    await reply(writer,'quote',422,1)
    const args='filter[topic_id]='+id
    const [first]=await list(alice,replies,args)
    await action(alice,replies,first.id,1,'approve',403)
    await action(alice,replies,first.id,1,'show_reply',404)
    await action(bob,replies,first.id,1,'approve',404)
    await action({send},boards,board,2,'assign',200,{user_id:3})
    await action(bob,replies,first.id,1,'reject')
    assert.equal((await read(alice,replies,first.id)).state,'rejected')
    assert.deepEqual(await reply(writer,'second',201),{floor:2,state:'pending'})
    await find(guest,origin,path)
    assert.equal(await guest.locator('#replies article').count(),0)
    const download=async status=>assert.equal((await guest.request.get(url+'/files/2/'+file)).status(),status)
    await download(404)
    const [second]=await list(bob,replies,args)
    await bob.page.goto(replica+'/admin/forum-replies?locale=en&record='+second.id)
    await bob.page.locator('.ant-drawer-footer').getByText('Approve',{exact:true}).waitFor()
    await action(bob,replies,second.id,1,'approve')
    await download(200)
    await find(writer.page,replica,path)
    const edit=writer.page.locator('#floor-2 .edit')
    await edit.locator('summary').click()
    await edit.locator('textarea').fill('Revised content')
    await edit.locator('button').click()
    await writer.page.waitForURL(/submitted=1/)
    assert.match(await writer.page.locator('main [role=status]').innerText(),/review|审核|審核/)
    await find(guest,origin,path)
    assert.equal(await guest.locator('#replies article').count(),0)
    await download(404)
    await action(bob,replies,second.id,2,'approve',409)
    // 关闭先审后发不自动放行历史待审内容，再开启仍能审核。
    const toggle=async(revision,review_required)=>send('PATCH',boards+'/'+board,{review_required,versions:{[board]:revision}},200)
    await toggle(3,false)
    await download(404)
    assert.equal((await read(alice,replies,second.id)).state,'pending')
    await toggle(4,true)
    const race=async(client,site,decision)=>{
        const r=await client.page.request.post(site+'/api/admin/v1/'+replies+'/'+second.id+'/actions/'+decision,{headers:{'X-CSRF-TOKEN':await token(client)},data:{versions:{[second.id]:3}}})
        return r.status()
    }
    const results=await Promise.all([race(alice,origin,'approve'),race(bob,replica,'reject')])
    assert.deepEqual([...results].sort(),[200,409])
    const approved=results[0]===200
    await download(approved?200:404)
    assert.equal((await read(alice,replies,second.id)).state,approved?'visible':'rejected')
    await find(guest,replica,path)
    assert.deepEqual(await guest.locator('#replies article p').allTextContents(),approved?['Revised content']:[])
    console.log('Board review, topic and reply decisions, current roles, no self approval, edited version and concurrent outcomes PASS')
}
