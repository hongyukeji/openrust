// 修订历史按版本向前续取。并发写入后仍只按当前作者范围读取。
import {signIn} from './blog_session.mjs'
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,replica]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
assert.equal(new URL(replica).hostname,'127.0.0.1')

const browser=await chromium.launch()
const errors=[]
try {
    const {send,page}=await signIn(browser,errors,origin,'admin@example.test',1280)
    const mobile=await signIn(browser,errors,replica,'admin@example.test',390)
    const path='blog-articles/1'
    const read=(client,cursor)=>client('GET',path+'?blocks=1'+(cursor?'&block_cursor='+cursor:''),undefined,200)
    const check=(result,start,count)=>{
        assert.equal(result.blocks.length,1)
        assert.equal(result.blocks[0].type,'timeline')
        const labels=Array.from({length:count},(_,i)=>[start-i===2?'#2 ← #1':'#'+(start-i),'2026-12-21'])
        assert.deepEqual(result.blocks[0].items,labels)
        assert.doesNotMatch(JSON.stringify(result),/Hidden body|Other date|Private|editor_id|Old /)
    }
    const first=await read(send)
    check(first,42,20)
    const token=first.next_block_cursor
    assert(token)
    const encoded=data=>Buffer.from(JSON.stringify(data)).toString('base64url')
    for(const bad of ['block_cursor=bad','block_cursor[]=1',...[
        {revision:23,_pointsToNextItems:false},{id:2,_pointsToNextItems:true},{revision:0,_pointsToNextItems:true},
        {revision:17,extra:2,_pointsToNextItems:true},{revision:44,_pointsToNextItems:true},{revision:'23',_pointsToNextItems:true}
    ].map(data=>'block_cursor='+encoded(data))]){
        await send('GET',path+'?blocks=1&'+bad,undefined,422)
    }
    await send('GET',path+'?block_cursor='+token,undefined,422)
    await send('GET','blog-articles/2?blocks=1&block_cursor='+token,undefined,404)
    const view=async (client,site)=>{
        await client.goto(site+'/admin/blog-articles?locale=en&record=1')
        const area=client.locator('[data-slot="record"]')
        const more=area.getByRole('button',{name:'Load more',exact:true})
        await more.waitFor()
        return {area,more}
    }
    const desk=await view(page,origin)
    await mobile.send('PATCH',path,{versions:{1:42},title:'Edited'},200)
    const second=await read(mobile.send,token)
    check(second,22,20)
    const last=await read(send,second.next_block_cursor)
    check(last,2,2)
    assert.equal(last.next_block_cursor,undefined)
    await desk.more.click()
    await desk.area.getByText('#43',{exact:true}).waitFor()
    assert.equal(await desk.area.getByText('#23',{exact:true}).count(),0)
    for(const {area,more} of [desk,await view(mobile.page,replica)]){
        await more.click()
        await area.getByText('#4',{exact:true}).waitFor()
        await more.click()
        await area.getByText('#2 ← #1',{exact:true}).waitFor()
        assert.equal(await more.count(),0)
        for(let i=1;i<=43;i++)assert.equal(await area.getByText(i===2?'#2 ← #1':'#'+i,{exact:true}).count(),1)
    }
    assert(await mobile.page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    // 已发出的游标不授予下一页权限。
    const role=(await send('POST','roles',{name:'Reader',abilities:['admin.access','blog.article.view']},201)).data.id
    const memberPath='roles/'+role+'/users/2'
    await send('PUT',memberPath,{},204)
    const other=await signIn(browser,errors,replica,'m2@example.test',390)
    const otherPath='blog-articles/2?blocks=1'
    const otherPage=await other.send('GET',otherPath,undefined,200)
    assert.equal(otherPage.blocks[0].items[0][1],'Other date')
    assert(otherPage.next_block_cursor)
    await send('DELETE',memberPath,undefined,204)
    await other.send('GET',otherPath+'&block_cursor='+otherPage.next_block_cursor,undefined,403)
    assert.deepEqual(errors,[])
    console.log('Revision paging, concurrent update, privacy, desktop and mobile PASS')
}finally{await browser.close()}
