import assert from 'node:assert/strict'

// 作者使用表单编辑，版主查历史。复用真实登录，分别从两个站点提交同一版本。
export async function edits({alice,bob,origin,replica,writer,guest,find,draft}){
    const id=await draft('Editing a reply')
    const url='/topics/'+id
    const root='/forum'+url+'/replies'
    const post=(who,site,body)=>who.page.request.post(site+root,{data:body,headers:{'X-CSRF-TOKEN':token,Accept:'application/json'}})
    const session=async(page,site)=>(await (await page.request.get(site+'/api/admin/v1/session')).json()).data.csrf_token
    const token=await session(writer.page,origin)
    const form=async(who,site,version,content)=>{
        const r=await who.page.request.post(site+root+'/1/edit',{form:{version,content,_token:await session(who.page,site)},maxRedirects:0,headers:{Accept:'application/json'}})
        return r.status()
    }
    const action=(version,name,args={})=>bob.send('POST','forum-moderation/'+id+'/actions/'+name,{...args,versions:{[id]:version}},200)
    await writer.send('POST','forum-topics/'+id+'/actions/post',{board_id:1,versions:{[id]:1}},200)
    const payload={request_id:'edited-reply-test-1',content:'Original text'}
    assert.equal((await post(writer,origin,payload)).status(),201)
    const [row]=(await alice.send('GET','forum-replies?filter[topic_id]='+id,undefined,200)).data
    const history=(who,status=200)=>who.send('GET','forum-replies/'+row.id+'?blocks=1',undefined,status)
    await find(guest,origin,url)
    assert.equal(await guest.locator('.edit').count(),0)
    assert.equal(await form(alice,origin,1,'No'),404)
    assert.equal(await form(writer,replica,1,' '),422)
    await find(writer.page,replica,url)
    const editor=writer.page.locator('#floor-1 .edit')
    await editor.locator('summary').click()
    const text='First edit <em>safe</em>'
    assert.equal(await editor.locator('textarea').inputValue(),payload.content)
    await editor.locator('textarea').fill(text)
    await editor.locator('button').click()
    await writer.page.waitForURL(/after=0#floor-1/)
    assert.equal(await writer.page.locator('#floor-1 p').innerText(),text)
    assert.equal(await writer.page.locator('#floor-1 p em').count(),0)
    assert.equal((await post(writer,replica,payload)).status(),200)
    assert.equal((await post(writer,origin,{...payload,content:text})).status(),409)
    assert.deepEqual((await Promise.all([form(writer,origin,2,'Race A'),form(writer,replica,2,'Race B')])).sort(),[303,409])
    const [timeline]=(await history(alice)).blocks
    assert.equal(timeline.type,'timeline')
    assert.deepEqual(timeline.items.map(([,body])=>body),[text,payload.content])
    await find(guest,origin,url)
    assert.match(await guest.locator('#floor-1 p').innerText(),/^Race [AB]$/)
    assert(!(await guest.locator('main').innerText()).includes(payload.content))
    await action(2,'lock')
    assert.equal(await form(writer,origin,3,'Locked'),409)
    await action(3,'move',{board_id:2})
    await history(alice,404)
    assert.equal((await history(bob)).blocks[0].items.length,2)
    await action(4,'unlock')
    await bob.send('POST','forum-replies/'+row.id+'/actions/hide',{versions:{[row.id]:3}},200)
    assert.equal(await form(writer,replica,4,'Bypass'),404)
    console.log('Reply author edit, stale form, private versions, replay, moderation and move PASS')
}
