// 在分页前按目标与时间筛选，监控入口不授予额外权限。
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
    const role=(await send('POST','roles',{name:'Viewers',abilities:['admin.access','admin.queue.view']},201)).data.id
    await send('PUT','roles/'+role+'/users/2',{},204)
    const viewer=await signIn(browser,errors,second,'m2@example.test',1280)
    const query=async(kind,scope)=>(await send('GET','dashboard/'+kind+'?'+scope,undefined,200)).data
    const target='connection=database&queue=default'
    const rows=(await query('failures',target)).items
    assert.equal(rows.length,2)
    assert(!JSON.stringify(rows).includes('private-'))
    const from=Date.parse('2026-12-01T00:00:00Z')/1000
    const match=target+'&job=blog.review&failed_from='+from+'&failed_before='+(from+86400)
    const [found]=(await query('failures',match)).items
    assert.deepEqual((await query('failures',match)).items,[found])
    assert.equal(found.job,'blog.review')
    assert.equal(found.exception,'[redacted]')
    assert.deepEqual((await query('failures',target+'&job=Blog.review')).items,[])
    assert.deepEqual((await query('failures',target+'&job=blog%25')).items,[])
    assert.deepEqual((await query('failures',target+'&page=2')).items,[])
    const scoped=await query('batches',target)
    assert.deepEqual(scoped.items.map(r=>r.name),['Batch 2','Batch 1'])
    assert.equal(scoped.more,false)
    assert.deepEqual((await query('batches',target+'&before='+scoped.items[0].id)).items,[scoped.items[1]])
    for(const kind of ['failures','batches']){
        const other=await query(kind,'connection=database&queue=work')
        assert.equal(other.items.length,50)
        assert.equal(other.more,true)
        const tail=await query(kind,'connection=database&queue=work&'+(kind==='batches'?'before='+other.items.at(-1).id:'page=2'))
        assert.equal(tail.items.length,2)
        assert.equal(tail.more,false)
        await viewer.send('GET','dashboard/'+kind+'?'+target,undefined,403)
    }
    for(const invalid of ['batches?queue=work','failures?job=','failures?failed_from=1&failed_before=1','failures?failed_before=abc']){
        await send('GET','dashboard/'+invalid,undefined,422)
    }
    await send('GET','dashboard/batches?connection=unused&queue=default',undefined,404)
    await viewer.page.goto(second+'/admin?tab=queue&locale=en')
    await viewer.page.getByText('No activity recorded',{exact:true}).first().waitFor()
    assert.equal(await viewer.page.getByRole('link',{name:'Job batches',exact:true}).count(),0)
    for(const [kind,name] of [['failures','Failed jobs'],['batches','Job batches']]){
        await page.goto(first+'/admin?tab=queue&locale=en')
        await page.getByText('No activity recorded',{exact:true}).first().waitFor()
        const link=page.locator('a[href*="tab='+kind+'"]').filter({hasText:name}).last()
        await link.click()
        const url=new URL(page.url())
        assert.equal(url.searchParams.get('queue'),'default')
        assert.equal(url.searchParams.get('connection'),'database')
        const table=page.locator('tbody tr.ant-table-row')
        await table.nth(1).waitFor()
        assert.equal(await table.count(),2)
        if(kind==='failures'){
            await page.getByLabel('Exact job name').fill('blog.review')
            await page.getByRole('button',{name:'Apply',exact:true}).click()
            await table.nth(1).waitFor({state:'detached'})
            await table.first().getByText('blog.review',{exact:true}).click()
            await page.getByRole('dialog').getByText('[redacted]',{exact:true}).waitFor()
            await page.keyboard.press('Escape')
            await page.getByRole('dialog').waitFor({state:'hidden'})
        }
        await page.getByRole('button',{name:'Reset',exact:true}).click()
        await table.nth(49).waitFor()
    }
    assert.deepEqual(errors,[])
}finally{await browser.close()}
