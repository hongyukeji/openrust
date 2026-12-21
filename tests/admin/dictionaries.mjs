// 使用论坛已绑定的主题类型，在两个常驻进程间复验修订、排序与停用。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const site of [first,second])assert.equal(new URL(site).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const admin=await signIn(browser,errors,first,'admin@example.test',1280)
    const peer=await signIn(browser,errors,second,'admin@example.test',390)
    const path='dashboard/dictionaries'
    const form={code:'forum_kind',label:'主题类型',en:'Topic kind',enabled:true}
    const saved=(await admin.send('POST',path,form,201)).data
    const item=path+'/'+saved.id
    const list=async()=>(await peer.send('GET',path,undefined,200)).data
    const read=async()=>(await list()).items.find(d=>d.id===saved.id)
    assert.deepEqual((await list()).bindings.forum_kind.references,['forum-topics.kind'])
    await peer.send('POST',path,form,409)
    await peer.send('DELETE',item,{revision:1},409)
    const original=await read()
    const sample={title:'Earlier discussion',content:'Body',kind:'question'}
    const topic='forum-topics'
    const id=(await admin.send('POST',topic,sample,201)).data.id
    const schema=async()=>(await peer.send('GET','schemas/forum-topics?locale=en',undefined,200)).data
    assert.deepEqual((await schema()).form.properties.kind.enum,['question','discussion'])
    const {page}=admin
    await page.goto(first+'/admin?locale=en&tab=page-S07')
    const type=page.locator('.dictionary-page tbody tr').filter({hasText:'forum_kind'})
    assert.ok((await type.textContent()).includes('forum-topics.kind'))
    assert.ok(await type.getByRole('button').last().isDisabled())
    await type.getByRole('button').first().click()
    const rows=page.locator('.dictionary-page tr.ant-table-row')
    await rows.filter({hasText:'question'}).waitFor()
    const search=page.locator('.dictionary-page input.ant-input').first()
    await search.fill('question')
    assert.equal(await rows.count(),1)
    assert.equal(await rows.first().getAttribute('draggable'),'false')
    await search.fill('')
    await rows.nth(1).waitFor()
    const [reply]=await Promise.all([
        page.waitForResponse(r=>r.url().endsWith('/'+item)&&r.request().method()==='PUT'),
        rows.first().locator('td').nth(1).dragTo(rows.last().locator('td').nth(1))
    ])
    assert.equal(reply.status(),200)
    const sorted=await read()
    assert.equal(sorted.revision,2)
    assert.deepEqual(sorted.entries.map(r=>r.value),['discussion','question'])
    await peer.send('PUT',item,original,422)
    await peer.send('PUT',item,{...form,entries:original.entries,revision:original.revision},409)
    await page.reload()
    await rows.first().filter({hasText:'discussion'}).waitFor()
    console.log('字典类型冲突、绑定保护、筛选锁定、拖动保存与跨进程读回通过')

    const entries=sorted.entries
    Object.assign(entries[1],{enabled:false,label:'问答',en:'Questions',color:'#006688'})
    entries[0].en='Community'
    await peer.send('PUT',item,{...form,revision:2,entries},200)
    await page.locator('.dictionary-page').getByRole('button',{name:'Refresh',exact:true}).click()
    await rows.last().filter({hasText:'Questions'}).waitFor()
    const next=await schema()
    const kind=next.fields.find(f=>f.name==='kind')
    assert.deepEqual(next.form.properties.kind.enum,['discussion'])
    assert.deepEqual(next.form.properties.kind['x-enum-labels'],['Community'])
    assert.deepEqual(kind.disabled_options,['question'])
    assert.equal(kind.colors.question,'#006688')
    assert.equal((await admin.send('GET',topic+'?filter[kind]=question',undefined,200)).meta.total,1)
    await admin.send('POST',topic,sample,422)
    await admin.send('PATCH',topic+'/'+id,{title:'Edited',versions:{[id]:1}},200)
    assert.equal((await peer.send('GET',topic+'/'+id,undefined,200)).data.kind,'question')
    await peer.page.goto(second+'/admin/forum-topics?locale=en&edit=new')
    await peer.page.locator('.ant-form-item:has(#kind) .ant-select').click()
    await peer.page.locator('.ant-select-item-option-disabled').filter({hasText:'Questions'}).waitFor()
    assert.equal(await peer.page.locator('.ant-select-item-option:not(.ant-select-item-option-disabled)').filter({hasText:'Community'}).count(),1)
    assert.deepEqual(errors,[])
    console.log('跨端刷新、旧值回显和保留、停用项写入与移动表单拒绝通过')
}finally{
    await browser.close()
}
