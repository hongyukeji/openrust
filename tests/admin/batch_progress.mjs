// 确认批次列表与跨页边界，不把未跟踪或跳过的成员记为成功。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const origin of [first,second])assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const {send,page}=await signIn(browser,errors,first,'admin@example.test',390)
    const role=(await send('POST','roles',{name:'Readers',abilities:['admin.access']},201)).data.id
    await send('PUT','roles/'+role+'/users/2',{},204)
    const member=await signIn(browser,errors,second,'m2@example.test',1280)
    const endpoint='dashboard/batches'
    await member.send('GET',endpoint,undefined,403)
    await send('GET',endpoint+'?before=bad%2Fid',undefined,422)
    const fetchPage=async suffix=>(await send('GET',endpoint+suffix,undefined,200)).data
    const {items,more}=await fetchPage('')
    assert.equal(items.length,50)
    assert.equal(more,true)
    assert.equal(items[0].progress,67)
    assert.equal(items[0].succeeded,2)
    assert.equal(items[1].processed,1)
    assert.equal(items[1].succeeded,0)
    assert.equal(items[2].succeeded,null)
    const tail=await fetchPage('?before='+items.at(-1).id)
    assert.equal(tail.more,false)
    assert.equal(tail.items.length,2)
    const rows=[...items,...tail.items]
    assert.deepEqual(rows.map(row=>row.name),Array.from({length:52},(_,i)=>'Article '+(52-i)))
    for(const row of rows.slice(3)){
        assert.equal(row.succeeded,1)
        assert.equal(row.progress,33)
    }
    assert.deepEqual((await fetchPage('?before='+rows.at(-1).id)).items,[])
    await page.goto(first+'/admin?tab=batches&locale=en')
    const firstRow=page.locator('tbody tr').filter({has:page.getByText('Article 52',{exact:true})})
    await firstRow.getByText('Article 52',{exact:true}).waitFor()
    assert.match(await firstRow.innerText(),/2\/3/)
    await firstRow.getByText('Article 52',{exact:true}).click()
    const drawer=page.getByRole('dialog')
    await drawer.getByText(items[0].id,{exact:true}).waitFor()
    await page.keyboard.press('Escape')
    await drawer.waitFor({state:'hidden'})
    await page.getByRole('button',{name:'Next',exact:true}).click()
    await page.getByText('Article 1',{exact:true}).waitFor()
    await page.getByRole('button',{name:'Previous',exact:true}).click()
    await firstRow.waitFor()
    // 通过管理员上传真实 CSV，在另一副本核对同一批次的个人记录。
    const api=first+'/api/admin/v1/'
    const token=(await (await page.request.get(api+'session')).json()).data.csrf_token
    const upload=await page.request.post(api+'blog-articles/import/queue',{
        headers:{'X-CSRF-TOKEN':token},
        multipart:{file:{name:'draft.csv',mimeType:'text/csv',buffer:Buffer.from('title,content\r\nBatch article,Workflow\r\n')}}
    })
    assert.equal(upload.status(),202,(await upload.text()).slice(0,200))
    const receipt=(await upload.json()).data
    const peer=await signIn(browser,errors,second,'admin@example.test',1280)
    const path='transfers?direction=import&resource=blog-articles'
    await member.send('GET',path,undefined,403)
    const imports=(await send('POST','roles',{name:'Importers',abilities:['admin.access','blog.article.view_any','blog.article.import']},201)).data.id
    await send('PUT','roles/'+imports+'/users/3',{},204)
    const importer=await signIn(browser,errors,second,'m3@example.test',1280)
    assert.deepEqual((await importer.send('GET',path,undefined,200)).data,[])
    const [transfer]=(await peer.send('GET',path,undefined,200)).data
    assert.equal(transfer.batch,receipt.batch)
    assert.equal(transfer.status,'queued')
    await peer.page.goto(second+'/admin?tab=page-S15&locale=en')
    await peer.page.locator('.all-transfers').getByText(transfer.batch,{exact:true}).waitFor()
    assert.deepEqual(errors,[])
}finally{await browser.close()}
