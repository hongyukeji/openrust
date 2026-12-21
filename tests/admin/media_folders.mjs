// 两个副本共享私有盘。拖入多种文件，验证筛选、批量移动、引用与删除的原子性。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const site of [first,second])assert.equal(new URL(site).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const {page,send}=await signIn(browser,errors,first,'admin@example.test',1440)
    const peer=await signIn(browser,errors,second,'admin@example.test',390)
    const origin=first+'/admin?locale=en&tab=page-S09'
    const files=page.locator('.media-library')
    const button=name=>page.getByRole('button',{name,exact:true})
    const rows=files.locator('tbody tr.ant-table-row')
    const list=async params=>(await peer.send('GET','media?'+params,undefined,200)).data
    const png='iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='
    await page.goto(origin)
    const drop=button('Click or drop files to upload')
    await page.locator('button:not([disabled])').filter({hasText:'Click or drop files to upload'}).waitFor()
    const transfer=await page.evaluateHandle(base64=>{
        const dt=new DataTransfer()
        dt.items.add(new File([Uint8Array.from(atob(base64),c=>c.charCodeAt(0))],'editorial.png',{type:'image/png'}))
        for(const name of ['summer','winter'])dt.items.add(new File(['%PDF-1.4\n%%EOF\n'],name+'.pdf',{type:'application/pdf'}))
        return dt
    },png)
    const statuses=[]
    page.on('response',r=>{
        if(r.request().method()==='POST'&&r.url().endsWith('/media'))statuses.push(r.status())
    })
    await drop.dispatchEvent('drop',{dataTransfer:transfer})
    await rows.nth(2).waitFor()
    assert.deepEqual(statuses,[201,201,201])
    const report=page.locator('.upload-report')
    await report.getByText(/3\/3/).waitFor()
    assert.equal(await report.locator('p').count(),3)
    await report.locator('.ant-modal-footer .ant-btn-primary').click()
    await report.waitFor({state:'hidden'})
    const [img]=await list('user_id=1&type=image&usage=unused&search=editorial')
    const pdf=await list('type=pdf')
    assert.equal(pdf.length,2)
    assert.deepEqual(img.conversions,['png','jpg','webp','avif'])
    for(const file of pdf)assert.deepEqual(file.conversions,[])
    assert.equal(await files.getByRole('button',{name:'Convert'}).count(),1)
    await files.getByRole('button',{name:'Convert'}).click()
    const [download]=await Promise.all([
        page.waitForEvent('download'),
        page.getByRole('link',{name:'AVIF',exact:true}).click()
    ])
    assert.equal(download.suggestedFilename(),'media.avif')
    assert.equal(await download.failure(),null)
    const converted=await peer.page.request.get(second+'/api/admin/v1/media/'+img.id+'/convert/avif')
    assert.equal(converted.status(),200)
    assert.equal(converted.headers()['content-type'],'image/avif')
    assert.equal(converted.headers()['cache-control'],'private, no-store')
    assert.deepEqual(await page.evaluate(async src=>{
        const image=new Image()
        image.src=src
        await image.decode()
        return [image.naturalWidth,image.naturalHeight]
    },'data:image/avif;base64,'+(await converted.body()).toString('base64')),[1,1])
    await send('GET','media/'+pdf[0].id+'/convert/png',undefined,422)
    const all=[img.id,...pdf.map(r=>r.id)]
    for(const [i,id] of all.entries()){
        const response=await peer.page.request.get(second+'/api/admin/v1/media/'+id)
        assert.equal(response.status(),200)
        if(!i)assert.deepEqual(await response.body(),Buffer.from(png,'base64'))
    }
    const search=async value=>{
        const form=page.locator('.page-body form')
        await form.locator('input[id$="_name"]').fill(value)
        const [r]=await Promise.all([
            page.waitForResponse(r=>r.url().includes('/media?')&&new URL(r.url()).searchParams.get('search')===value),
            form.locator('button.ant-btn-primary').click()
        ])
        return (await r.json()).data
    }
    assert.equal((await search('summer')).length,1)
    const pick=row=>row.locator('input[type=checkbox]').check()
    await pick(rows.filter({hasText:'summer.pdf'}))
    await button('Move to (1)').waitFor()
    assert.equal((await search('missing')).length,0)
    await rows.first().waitFor({state:'detached'})
    assert.equal(await button('Move to (1)').count(),0)
    await page.reload()
    await rows.nth(2).waitFor()
    console.log('拖放批传、跨副本读取、筛选及单选清除通过')

    const folders='media/folders'
    await send('POST',folders,{name:'../'},422)
    await button('New folder').click()
    await page.locator('.ant-modal input').fill('Proofs')
    const ok=()=>page.locator('.ant-modal-footer .ant-btn-primary:visible').click()
    await ok()
    await page.locator('.media-folders').getByText('Proofs',{exact:true}).first().waitFor()
    const [folder]=(await peer.send('GET',folders,undefined,200)).data
    const destination=folders+'/'+folder.id
    await peer.send('POST',folders,{name:' Proofs '},409)
    await peer.send('POST',destination+'/move',{ids:[img.id,img.id]},422)
    await peer.send('POST',destination+'/move',{ids:[img.id,999999]},404)
    assert.equal((await list('folder_id=0')).length,3)
    await page.locator('.media-folders .ant-select').click()
    await page.locator('.ant-select-item-option:visible').filter({hasText:'Unfiled'}).click()
    await rows.nth(2).waitFor()
    await files.locator('thead input[type=checkbox]').first().check()
    await button('Move to (3)').click()
    await page.locator('.ant-modal .ant-select').click()
    const popup=await page.locator('.ant-modal [role=combobox]').getAttribute('aria-controls')
    assert.ok(popup)
    await page.locator(`.ant-select-dropdown:has([id="${popup}"])`).getByTitle('Proofs',{exact:true}).click()
    const [moved]=await Promise.all([page.waitForResponse(r=>r.url().endsWith('/move')),ok()])
    assert.equal(moved.status(),204)
    assert.equal((await list('folder_id='+folder.id)).length,3)
    await peer.send('DELETE',destination,{},409)
    const group='settings/website'
    const original=(await peer.send('GET',group,undefined,200)).data.values
    const logo='media:'+img.id
    await peer.send('PATCH',group,{original,values:{logo}},204)
    const [used]=await list('usage=used')
    assert.deepEqual(used.references,['website.logo'])
    await send('DELETE','media',{ids:all},409)
    await send('DELETE','media',{ids:[pdf[0].id,999999]},404)
    assert.equal((await list('folder_id='+folder.id)).length,3)
    await page.reload()
    await rows.filter({hasText:'website.logo'}).waitFor()
    await files.locator('thead input[type=checkbox]').first().check()
    await button('Delete selected (3)').waitFor()
    assert.ok(await button('Delete selected (3)').isDisabled())
    await peer.send('PATCH',group,{original:{...original,logo},values:{logo:original.logo}},204)
    await page.reload()
    await rows.nth(2).waitFor()
    await files.locator('thead input[type=checkbox]').first().check()
    await button('Delete selected (3)').click()
    const dialog=page.locator('.delete-media')
    for(const name of ['editorial.png','summer.pdf','winter.pdf'])assert.ok((await dialog.textContent()).includes(name))
    const [deleted]=await Promise.all([page.waitForResponse(r=>r.url().endsWith('/media')&&r.request().method()==='DELETE'),ok()])
    assert.equal(deleted.status(),204)
    assert.deepEqual(await list('folder_id='+folder.id),[])
    for(const id of all)assert.equal((await peer.page.request.get(second+'/api/admin/v1/media/'+id)).status(),404)
    await peer.send('DELETE',destination,{},204)
    assert.deepEqual(errors,[])
    console.log('多选、整批移动、目录保护、引用拒绝、解除后批删与原地址失效通过')
}finally{
    await browser.close()
}
