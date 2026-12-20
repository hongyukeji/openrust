import assert from 'node:assert/strict'

// 两个额外进程用同一隔离站点、紧配额和关键词。复用原有会话，避免重登清空浏览器状态。
export async function posting({reader,writer,alice,draft,guest,find,origin}){
    const {FORUM_LIMIT_A:a,FORUM_LIMIT_B:b}=process.env
    for(const host of [a,b])assert.equal(new URL(host).hostname,'127.0.0.1')
    const id=await draft('Posting tests')
    await writer.send('POST','forum-topics/'+id+'/actions/post',{board_id:1,versions:{[id]:1}},200)
    const url='/forum/topics/'+id+'/replies'
    const headers={'X-CSRF-TOKEN':(await (await reader.page.request.get(a+'/api/admin/v1/session')).json()).data.csrf_token,Accept:'application/json'}
    const request=(site,path,data)=>reader.page.request.post(site+path,{headers,data})
    const post=async(site,key,content,status)=>{
        const response=await request(site,url,{request_id:'quota-request-code-'+key,content})
        assert.equal(response.status(),status,(await response.text()).slice(0,160))
        if(status<300)return (await response.json()).data
    }
    const text='One https://example.test/'
    assert.deepEqual(await post(a,1,text,201),{floor:1})
    assert.deepEqual(await post(b,1,text,200),{floor:1})
    assert.deepEqual(await post(b,2,'HTTP://example.test/a https://example.test/b',201),{floor:2,state:'pending'})
    const submit=async(site,title)=>{
        const r=await request(site,'/api/admin/v1/forum-topics',{title,kind:'question',content:'Body'})
        assert.equal(r.status(),201,(await r.text()).slice(0,160))
        const key=(await r.json()).data.id
        const send=await request(site,'/api/admin/v1/forum-topics/'+key+'/actions/post',{board_id:1,versions:{[key]:1}})
        return [send.status(),key]
    }
    const results=await Promise.all([submit(a,'PROMOTION'),submit(b,'广告测试')])
    assert.deepEqual(results.map(r=>r[0]).sort(),[200,429])
    for(const [status,key] of results){
        const row=(await reader.send('GET','forum-topics/'+key,undefined,200)).data
        assert.equal(row.state,status===200?'pending':'draft')
        await find(guest,origin,'/topics/'+key,404)
    }
    await post(b,3,'Over quota',429)
    const edit=await reader.page.request.post(a+url+'/1/edit',{headers,form:{version:1,content:'Over quota'},maxRedirects:0})
    assert.equal(edit.status(),429)
    assert.deepEqual(await post(a,1,text,200),{floor:1})
    const rows=(await alice.send('GET','forum-replies?filter[topic_id]='+id,undefined,200)).data
    assert.equal(rows.length,2)
    await find(guest,origin,'/topics/'+id)
    assert.deepEqual(await guest.locator('#replies article p').allTextContents(),[text])
    console.log('Shared author quota, replay, URL threshold, keyword review, simultaneous posting and rollback PASS')
}
