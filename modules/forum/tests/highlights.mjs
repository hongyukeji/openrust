import assert from 'node:assert/strict'

// 两个 HTTP 进程分别写入和查询，验证置顶分组交界处的游标和会员搜索范围。
export async function highlights({alice,bob,origin,replica,send,writer,guest,find}){
    const desk='forum-moderation'
    const path='/boards/1000'
    const page=writer.page
    const titles=()=>page.locator('#topics li a').allTextContents()
    const change=(who,action,rev,enabled,status=200)=>who.send('POST',desk+'/1001/actions/'+action,{versions:{1001:rev},enabled},status)
    await send('POST','forum-boards/1000/actions/assign',{user_id:2,versions:{1000:1}},200)
    await change(bob,'pin',1,true,404)
    await change(writer,'pin',1,true,403)
    const ids=Array.from({length:20},(_,i)=>1001+i)
    await alice.send('POST',desk+'/bulk/pin',{ids,versions:Object.fromEntries(ids.map(id=>[id,1])),enabled:true},200)
    await change(alice,'feature',1,true,409)
    await change(alice,'feature',2,true)
    await change(alice,'feature',3,true,409)
    const flagged=(await alice.send('GET',desk+'?filter[featured]=true&filter[pinned]=true',undefined,200)).data
    assert.deepEqual(flagged.map(x=>x.id),[1001])
    await find(guest,origin,path+'?search=Rust',404)
    await find(guest,origin,'/boards/1?search=Rust')
    assert.equal(await guest.locator('#topics li').count(),0)
    await find(page,replica,path)
    assert.deepEqual(await titles(),ids.slice().reverse().map(id=>'Topic '+(id-1000)))
    assert.equal(await page.locator('#topics li small').count(),21)
    const form=page.locator('form[role=search]')
    const search=async text=>{
        await form.locator('input[type=search]').fill(text)
        await form.locator('button').click()
    }
    await search('中文检索 & Rust')
    assert.equal((await titles()).length,20)
    await page.locator('#topics a[rel=next]').click()
    assert.deepEqual(await titles(),['Topic 21'])
    assert.equal(await form.locator('input[type=search]').inputValue(),'中文检索 & Rust')
    await search('隐藏线索')
    assert.deepEqual(await titles(),[])
    for(const term of ['可见线索','%_!','Topic 1X']){
        await search(term)
        assert.deepEqual(await titles(),term==='Topic 1X'?[]:['Topic 1'])
    }
    await form.locator('[name=featured]').check()
    await search('Topic')
    assert.deepEqual(await titles(),['Topic 1'])
    await page.locator('#topics li a').click()
    assert.equal(await page.locator('main > small').count(),2)
    await change(alice,'pin',3,false)
    await change(alice,'feature',4,false)
    await find(page,origin,path+'?featured=1')
    assert.deepEqual(await titles(),[])
    await find(page,origin,path+'?search='+('x'.repeat(101)),422)
    await find(page,origin,path+'?featured=bad',422)
    console.log('Pinned cursor boundary, featured filter, Chinese and literal matching and current audience PASS')
}
