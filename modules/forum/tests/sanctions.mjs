import assert from 'node:assert/strict'

// 两个独立节点。管理员只作举报人，两位版主分别作出处分和复核。
export async function sanctions({reader,writer,alice,bob,draft,guest,find,origin,replica}){
    const board='forum-boards', reports='forum-reports', cases='forum-appeals'
    const action=(who,path,id,version,name,data={},status=200)=>who.send('POST',path+'/'+id+'/actions/'+name,{versions:{[id]:version},...data},status)
    const create=async name=>(await reader.send('POST',board,{name,visibility:'public'},201)).data.id
    const id=await create('Review board')
    const other=await create('Separate board')
    await action(reader,board,id,1,'assign',{user_id:2})
    // B06 只查询在任版主，不把关系表变成普通表单可写字段。
    const filter='related[moderator_ids]='
    const options=board+'/options/moderator_ids'
    const schema=(await reader.send('GET','schemas/'+board,undefined,200)).data
    const selector=schema.selects.find(s=>s.name==='moderator_ids')
    assert.equal(selector.writable,false)
    assert.equal(selector.filterable,true)
    await reader.send('GET',options,undefined,403)
    await bob.send('GET',options+'?filter=1',undefined,403)
    await bob.send('GET',board+'?tree=1&'+filter+'2',undefined,422)
    await reader.send('GET',board+'?tree=1&'+filter+'0',undefined,422)
    const members=(await reader.send('GET',options+'?filter=1&search=alice',undefined,200)).data
    assert.deepEqual(members,[{id:2,label:'alice'}])
    assert.deepEqual((await reader.send('GET',options+'?filter=1&id=1',undefined,200)).data,[])
    await reader.send('PATCH',board+'/'+id,{versions:{[id]:2},moderator_ids:[]},403)
    const filtered=(await reader.send('GET',board+'?'+filter+'2&per_page=100',undefined,200)).data
    assert(filtered.some(r=>r.id===id)&&!filtered.some(r=>r.id===other))
    const tree=await reader.send('GET',board+'?tree=1&'+filter+'2',undefined,200)
    assert(tree.data.some(r=>r.id===other))
    assert.deepEqual(tree.matched_ids,filtered.map(r=>r.id).sort((a,b)=>a-b))
    assert.deepEqual((await reader.send('GET',board+'?tree=1&'+filter+'1',undefined,200)).matched_ids,[])
    await reader.page.goto(origin+'/admin/forum-boards?locale=en&'+filter+'2')
    await reader.page.locator('.ant-table-tbody').getByText('Review board',{exact:true}).first().waitFor()
    assert.equal(await reader.page.locator('.ant-table-tbody').getByText('Separate board',{exact:true}).count(),0)
    assert(await reader.page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    console.log('Board moderator selector, protected filter, tree, URL and write rejection PASS')
    const token=async who=>(await (await who.page.request.get(origin+'/api/admin/v1/session')).json()).data.csrf_token
    async function post(who,path,form,status){
        const r=await who.page.request.post(replica+'/forum/'+path,{form:{...form,_token:await token(who)},headers:{Accept:'application/json'},maxRedirects:0})
        assert.equal(r.status(),status,path+' '+(await r.text()).slice(0,150))
    }
    const topic=async title=>{
        const key=await draft(title)
        await action(writer,'forum-topics',key,1,'post',{board_id:id})
        return key
    }
    const first=await topic('First infraction')
    const second=await topic('Second infraction')
    const open=await topic('Restricted author')
    const reply=async status=>{
        const r=await writer.page.request.post(origin+'/forum/topics/'+open+'/replies',{data:{content:'Member reply',request_id:'member-sanctions-'+status},headers:{'X-CSRF-TOKEN':await token(writer),Accept:'application/json'}})
        assert.equal(r.status(),status,(await r.text()).slice(0,140))
    }
    await reply(201)
    const close=async key=>{
        await post(reader,'topics/'+key+'/reports/0',{reason:'Moderation'},303)
        const [item]=(await alice.send('GET',reports+'?filter[topic_id]='+key,undefined,200)).data
        for (const [version,name] of [[1,'accept'],[2,'refer'],[3,'close_topic']]){
            await action(alice,reports,item.id,version,name,{decision:'Confirmed'})
        }
        return item.id
    }
    const a=await close(first)
    const b=await close(second)
    const reason={reason:'Reason <em>private</em>',minutes:15}
    await action(bob,reports,a,4,'mute',reason,404)
    await action(alice,reports,a,4,'mute',{...reason,minutes:0},422)
    const csrf=await token(alice)
    const race=await Promise.all([origin,replica].map(site=>alice.page.request.post(
        site+'/api/admin/v1/'+reports+'/'+a+'/actions/mute',
        {headers:{'X-CSRF-TOKEN':csrf},data:{versions:{[a]:4},...reason}})))
    assert.deepEqual(race.map(r=>r.status()).sort(),[200,409])
    await action(alice,reports,a,4,'mute',reason,409)
    await action(alice,reports,b,4,'ban',reason,409)
    const list=async who=>(await who.send('GET',cases+'?filter[user_id]=4&filter[kind]=mute',undefined,200)).data
    assert.deepEqual(await list(bob),[])
    const [entry]=await list(alice)
    assert.equal(entry.board_id,id)
    assert.equal(entry.issuer_id,2)
    assert.equal(entry.report_id,a)
    await find(writer.page,origin,'/topics/'+open)
    await reply(403)
    await post(writer,'topics/'+open+'/replies/1/edit',{content:'No edit',version:'1'},403)
    const draftId=await draft('Test mute scope')
    await action(writer,'forum-topics',draftId,1,'post',{board_id:id},403)
    await action(writer,'forum-topics',draftId,1,'post',{board_id:other})
    const route='appeals/'+entry.id
    await post(reader,route,{version:1,material:'Unrelated'},404)
    await post(writer,route,{version:1,material:'  '},422)
    await find(writer.page,replica,'')
    await writer.page.locator('main a[href$=\"/forum/appeals\"]').click()
    assert.equal(await writer.page.locator('main em').count(),0)
    await writer.page.locator('textarea[name=material]').fill('Please review <script>fail()</script>')
    await writer.page.locator('main button').click()
    await writer.page.getByText(/Please review/).waitFor()
    assert.equal(await writer.page.locator('main script').count(),0)
    await post(writer,route,{version:1,material:'Replacement'},409)
    await action(alice,cases,entry.id,2,'uphold',{reason:'Self'},403)
    await action(alice,cases,entry.id,2,'release',{reason:'Self'},403)
    await action(reader,board,id,2,'assign',{user_id:3})
    const detail=(await bob.send('GET',cases+'/'+entry.id,undefined,200)).data
    assert.equal(detail.appeal,'Please review <script>fail()</script>')
    await action(reader,board,id,3,'remove',{user_id:3})
    await action(bob,cases,entry.id,2,'uphold',{reason:'Revoked'},404)
    await action(reader,board,id,4,'assign',{user_id:3})
    await bob.page.goto(replica+'/admin/forum-appeals?locale=en&record='+entry.id)
    await bob.page.locator('.ant-drawer-footer').getByText('Uphold',{exact:true}).waitFor()
    await action(bob,cases,entry.id,2,'uphold',{reason:'Reviewed by Bob'})
    await action(bob,cases,entry.id,2,'release',{reason:'Late'},409)
    await reply(403)
    await action(alice,cases,entry.id,3,'release',{reason:'Early release'})
    await find(writer.page,origin,'/appeals')
    for(const text of ['Reviewed by Bob','Early release'])assert((await writer.page.locator('main').innerText()).includes(text))
    await post(writer,'topics/'+open+'/replies/1/edit',{content:'Can edit',version:'1'},303)
    await post(writer,'topics/'+open+'/marks/bookmark',{enabled:'1'},303)
    await action(alice,reports,b,4,'ban',reason)
    await post(writer,'topics/'+open+'/marks/follow',{enabled:'1'},404)
    await find(writer.page,origin,'/marks/bookmark')
    assert.deepEqual(await writer.page.locator('main li a').allTextContents(),['Final'])
    await post(writer,'topics/'+open+'/reports/0',{reason:'Unavailable'},404)
    const bannedDraft=await draft('Test ban scope')
    await action(writer,'forum-topics',bannedDraft,1,'post',{board_id:id},404)
    await reply(404)
    for(const path of ['/topics/'+open,'/topics/'+open+'/replies','/boards/'+id+'?search=Restricted'])await find(writer.page,replica,path,404)
    await find(writer.page,replica,'/appeals')
    assert.equal(await writer.page.locator('main form').count(),1)
    await find(writer.page,origin,'/boards/'+other)
    await find(guest,origin,'/topics/'+open)
    await find(reader.page,origin,'/appeals')
    assert.equal(await reader.page.locator('main article').count(),0)
    console.log('Board mute, ban, duplicate and cross-board rejection, private appeal, separate reviewer, stale decision and release PASS')
}
