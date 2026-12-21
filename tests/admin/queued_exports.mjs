// 跨实例查看本人任务，真实 Worker 在两次页面验收之间执行。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second,phase]=process.argv
for(const origin of [first,second])assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const actor=await signIn(browser,errors,first,'admin@example.test',1280)
    const peer=await signIn(browser,errors,second,'admin@example.test',390)
    const list=async(client,filters)=>(await client.send('GET','transfers?'+filters,undefined,200)).data
    const open=async()=>{
        await peer.page.goto(second+'/admin?tab=page-S15&locale=en')
        const panel=peer.page.locator('.all-transfers')
        await panel.getByPlaceholder('Resource path').fill('blog-articles')
        await panel.getByText(/blog-articles ·/).first().waitFor()
        assert(await panel.evaluate(node=>document.documentElement.scrollWidth<=innerWidth))
        return panel
    }
    if(phase==='download'||phase==='xlsx'){
        const panel=await open()
        const [file]=await Promise.all([peer.page.waitForEvent('download'),panel.getByRole('button',{name:'Download result'}).first().click()])
        assert.equal(file.suggestedFilename(),'blog-articles.'+(phase==='xlsx'?'xlsx':'csv'))
        const stream=await file.createReadStream()
        const data=[]
        for await(const chunk of stream)data.push(chunk)
        const bytes=Buffer.concat(data)
        if(phase==='xlsx'){
            assert.equal(bytes.subarray(0,2).toString(),'PK')
            assert(bytes.includes('xl/worksheets/sheet1.xml'))
        }else{
            const text=bytes.toString()
            assert(text.includes('Alpha'))
            assert(!text.includes('Beta'))
        }
    }else{
        for(const title of ['Alpha','Beta'])await actor.send('POST','blog-articles',{title,content:'Content'},201)
        const {page}=actor
        await page.goto(first+'/admin/blog-articles?locale=en&search=Alpha',{waitUntil:'networkidle'})
        const [queued]=await Promise.all([page.waitForResponse(r=>r.url().includes('/blog-articles/export/queue?')),page.getByRole('button',{name:'Queue export CSV',exact:true}).click()])
        assert.equal(queued.status(),202)
        const receipt=(await queued.json()).data
        const row=(await list(peer,'resource=blog-articles&direction=export&status=queued'))[0]
        assert.equal(row.id,receipt.id)
        assert.equal(row.direction,'export')
        assert.equal(row.format,'csv')
        assert(!row.download)
        await peer.send('POST','blog-articles/exports/'+row.id+'/download',{},409)
        assert(!('file_key' in row || 'criteria' in row))
        for(const filter of ['status=failed','resource=forum-topics','direction=import','from='+(row.created_at+100),'until='+(row.created_at-1)]){
            assert.deepEqual(await list(peer,filter),[])
        }
        const pending=async stage=>assert.equal((await list(peer,'resource=blog-articles'))[0].status,'queued',stage)
        await pending('after filters')
        await open()
        await pending('after opening transfer history')
        const another=await actor.send('POST','forum-topics/export/queue?format=xlsx',{},202)
        await pending('after dispatching another job')
        await peer.send('POST','forum-topics/exports/'+another.data.id+'/cancel',{attempt:1},204)
        assert.equal((await list(actor,'status=cancelled')).length,1)
        await pending('after cancelling another job')
    }
    assert.deepEqual(errors,[])
}finally{await browser.close()}
