import {mark,list} from './marks.mjs'
import assert from 'node:assert/strict'

export async function merge({alice,bob,origin,replica,writer,guest,find,draft}){
    const desk='forum-moderation'
    const action=(who,id,version,name,data={},status=200)=>who.send('POST',desk+'/'+id+'/actions/'+name,{versions:{[id]:version},...data},status)
    const combine=(who,id,destination,status=200,version=2,target_version=2)=>action(who,id,version,'merge',{target_id:destination,target_version},status)
    const topic=async(title,board_id=1)=>{
        const id=await draft(title)
        await writer.send('POST','forum-topics/'+id+'/actions/post',{board_id,versions:{[id]:1}},200)
        return id
    }
    const detail=async(who,id)=>(await who.send('GET',desk+'/'+id,undefined,200)).data
    const replies=async id=>(await bob.send('GET','forum-replies?filter[topic_id]='+id,undefined,200)).data
    const url=id=>'/topics/'+id
    const token=(await (await writer.page.request.get(replica+'/api/admin/v1/session')).json()).data.csrf_token
    const reply=async(id,key,status=201,quoted_floor)=>{
        const r=await writer.page.request.post(replica+'/forum'+url(id)+'/replies',{headers:{Accept:'application/json','X-CSRF-TOKEN':token},data:{request_id:'merge-request-id-'+key,content:'Content '+key,quoted_floor}})
        assert.equal(r.status(),status,(await r.text()).slice(0,180))
        if(status===201)return (await r.json()).data.floor
    }
    await action(alice,1001,5,'recount')
    const restored=await detail(alice,1001)
    assert.equal(restored.reply_count,32)
    assert.equal(restored.last_reply_at,'2026-12-20T00:00:00Z')
    await action(alice,1001,6,'recount')
    const from=await topic('Old question')
    const to=await topic('Destination',2)
    await mark(writer,origin,url(from),'follow')
    await mark(writer,replica,url(from),'bookmark')
    await mark(writer,origin,url(to),'bookmark')
    await combine(alice,from,to,404)
    await combine(bob,from,to,409,2,99)
    await combine(bob,from,from,422)
    assert.equal(await reply(from,'parent'),1)
    assert.equal(await reply(from,'quoted',201,1),2)
    assert.equal(await reply(from,'hidden'),3)
    const original=await replies(from)
    const hidden=original.find(row=>row.floor===3)
    await bob.send('POST','forum-replies/'+hidden.id+'/actions/hide',{versions:{[hidden.id]:1}},200)
    assert.equal(await reply(to,'before'),1)
    await action(bob,to,2,'lock')
    await combine(bob,from,to,409,2,3)
    await action(bob,to,3,'unlock')
    await combine(bob,from,to,200,2,4)
    await combine(bob,from,to,404)
    const current=await detail(bob,to)
    assert.equal(current.reply_count,5)
    assert.equal(current.revision,5)
    const rows=await replies(to)
    const shifted=rows.find(row=>row.floor===4)
    assert.equal(shifted.id,original.find(row=>row.floor===2).id)
    assert.equal(shifted.quoted_floor,3)
    assert.equal(rows.find(row=>row.id===hidden.id).state,'hidden')
    assert.equal(rows.find(row=>row.floor===2).author_id,4)
    assert.equal(await reply(to,'after'),6)
    await reply(from,'after',409)
    await find(guest,origin,url(from),404)
    const redirect=async(target,offset)=>{
        const r=await writer.page.request.get(replica+'/forum'+url(from),{maxRedirects:0})
        assert.equal(r.status(),302)
        const location=new URL(r.headers().location,replica)
        assert.equal(location.pathname,'/forum'+url(target))
        assert.equal(location.search,'?after='+(offset-1))
        assert.equal(location.hash,'#floor-'+offset)
        assert.match(r.headers()['cache-control'],/no-store/)
        await find(writer.page,replica,url(from))
        assert.match(await writer.page.locator('#floor-'+offset+' p').innerText(),/^Old question/)
    }
    await redirect(to,2)
    await find(writer.page,origin,'/boards/2?search=Old%20question')
    assert.deepEqual(await writer.page.locator('#topics li a').allTextContents(),['Destination'])
    const third=await topic('Final',2)
    await combine(bob,to,third,200,5,2)
    await redirect(third,3)
    for(const kind of ['follow','bookmark'])await list(writer,replica,find,kind,['Final'])
    await mark(writer,origin,url(from),'follow','1',404)
    console.log('Follow transfer and bookmark deduplication through two merges PASS')
    assert.equal((await detail(bob,third)).reply_count,7)
    const src=await topic('Conflict source')
    const dest=await topic('Conflict target')
    for(const id of [src,dest])await reply(id,'collision')
    await combine(bob,src,dest,409)
    for(const id of [src,dest]){
        assert.equal((await detail(bob,id)).revision,2)
        assert.equal((await replies(id)).length,1)
        await find(guest,origin,url(id))
    }
    console.log('Merge, private redirects, quote and key preservation, stats, alias flattening and conflict rollback PASS')
}
