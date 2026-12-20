import assert from 'node:assert/strict'

export async function attachments({alice,bob,origin,replica,writer,reader,guest,find,draft}){
    const png=Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=','base64')
    const headers=async client=>({'X-CSRF-TOKEN':(await (await client.page.request.get(origin+'/api/admin/v1/session')).json()).data.csrf_token,Accept:'application/json'})
    const upload=async(client,name)=>{
        const r=await client.page.request.post(origin+'/api/admin/v1/media',{
            headers:await headers(client),multipart:{file:{name,mimeType:'image/png',buffer:png}}
        })
        assert.equal(r.status(),201,(await r.text()).slice(0,180))
        return (await r.json()).data.id
    }
    const root=await upload(writer,'map.png')
    const reply=await upload(writer,'walk.png')
    const other=await upload(reader,'other.png')
    const create=(file,status)=>writer.send('POST','forum-topics',{title:'Private trip',kind:'discussion',content:'Plan',attachment_ids:[file]},status)
    await create(other,422)
    const id=(await create(root,201)).data.id
    const url='/forum/topics/'+id
    const download=async(page,path,status)=>{
        const r=await page.request.get(replica+path,{maxRedirects:0})
        assert.equal(r.status(),status,path)
        if(status===200){
            assert.match(r.headers()['cache-control'],/no-store/)
            assert.match(r.headers()['content-disposition'],/attachment/)
            assert.equal(r.headers()['x-content-type-options'],'nosniff')
            assert.deepEqual(await r.body(),png)
        }
    }
    const topicLink=url+'/files/0/'+root
    const replyLink=url+'/files/1/'+reply
    await download(guest,topicLink,404)
    await writer.send('POST','forum-topics/'+id+'/actions/post',{board_id:1,versions:{[id]:1}},200)
    const post=async(client,attachment_ids,status)=>{
        const r=await client.page.request.post(origin+url+'/replies',{headers:await headers(client),data:{content:'Walk',request_id:'private-file-test-01',attachment_ids}})
        assert.equal(r.status(),status,(await r.text()).slice(0,220))
        if(status<=201)assert.equal((await r.json()).data.floor,1)
    }
    await post(alice,[reply],403)
    await post(writer,[other],422)
    await post(writer,[reply,reply],422)
    await post(writer,[reply],201)
    await post(writer,[reply],200)
    await post(writer,[root],409)
    await find(guest,origin,'/topics/'+id)
    const links=page=>page.locator('main a[download]').evaluateAll(as=>as.map(a=>[a.pathname,a.textContent]))
    assert.deepEqual(await links(guest),[[topicLink,'map.png'],[replyLink,'walk.png']])
    for(const path of [topicLink,replyLink])await download(guest,path,200)
    const page=(await (await guest.request.get(origin+url+'/replies')).json()).data
    assert.deepEqual(page[0].attachments,[{id:reply,name:'walk.png'}])
    await download(guest,url+'/files/0/'+reply,404)
    await download(guest,url+'/files/1/'+other,404)
    for(const file of [root,reply])await writer.send('DELETE','media/'+file,undefined,409)
    const [row]=(await alice.send('GET','forum-replies?filter[topic_id]='+id,undefined,200)).data
    const moderate=(action,version)=>alice.send('POST','forum-replies/'+row.id+'/actions/'+action,{versions:{[row.id]:version}},200)
    await moderate('hide',1)
    await download(writer.page,replyLink,404)
    await moderate('show_reply',2)
    await download(guest,replyLink,200)
    const act=(action,version,args)=>bob.send('POST','forum-moderation/'+id+'/actions/'+action,{...args,versions:{[id]:version}},200)
    await act('move',2,{board_id:2})
    for(const path of [topicLink,replyLink]){
        await download(guest,path,404)
        await download(reader.page,path,200)
    }
    const target=await draft('Merged files')
    await writer.send('POST','forum-topics/'+target+'/actions/post',{board_id:2,versions:{[target]:1}},200)
    await act('merge',3,{target_id:target,target_version:2})
    for(const path of [topicLink,replyLink])await download(writer.page,path,404)
    await find(reader.page,replica,'/topics/'+target)
    const moved=await links(reader.page)
    assert.deepEqual(moved,[['/forum/topics/'+target+'/files/1/'+root,'map.png'],['/forum/topics/'+target+'/files/2/'+reply,'walk.png']])
    for(const [path] of moved){
        await download(guest,path,404)
        await download(reader.page,path,200)
    }
    console.log('Forum files, ownership, rollback, replay, hide, move, merged links, cache and bytes PASS')
    return reply
}
