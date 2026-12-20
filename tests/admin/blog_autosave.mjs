// 临时文字不占用正式版本。另一个进程先提交时，作者仍可在核对后恢复。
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
    const remote=await signIn(browser,errors,replica,'admin@example.test',390)
    const resource='blog-articles'
    const path=resource+'/1'
    const schema=(await send('GET','schemas/'+resource,undefined,200)).data
    assert.deepEqual(schema.autosave,['title','summary','content'])
    const token='a'.repeat(32)
    const drafts=resource+'/drafts/'+token
    const stored=drafts+'?record=1'
    const data={revision:1,fields:{title:'Before'}}
    const id=(await send('POST',resource,{title:'Initial',content:'Body'},201)).data.id
    assert.equal(id,1)
    await send('PUT',stored,data,204)
    assert.deepEqual((await remote.send('GET',stored,undefined,200)).data.draft,data)
    await send('PUT',stored,{...data,fields:{author_id:2}},422)
    await send('PUT',stored,{...data,fields:{tag_ids:[]}},422)
    await send('PUT',drafts,data,422)
    await send('PUT',resource+'/drafts/not-a-key',data,404)
    await send('GET','forum-topics/drafts/'+token,undefined,404)
    await send('DELETE',stored,undefined,204)
    assert.equal((await remote.send('GET',stored,undefined,200)).data.draft,null)
    const role=(await send('POST','roles',{name:'Editor',abilities:['admin.access','blog.article.view_any','blog.article.create','blog.article.update','blog.article.view']},201)).data.id
    const rolePath='roles/'+role+'/users/2'
    await send('PUT',rolePath,{},204)
    const other=await signIn(browser,errors,replica,'m2@example.test',390)
    await other.send('PUT',drafts,{...data,revision:0},204)
    assert.equal((await send('GET',drafts,undefined,200)).data.draft,null)
    await other.send('GET',stored,undefined,404)
    await send('DELETE',rolePath,undefined,204)
    await other.send('GET',drafts,undefined,403)
    const title=page.locator('input#title')
    const edit=origin+'/admin/'+resource+'?locale=en&edit=1'
    page.on('dialog',dialog=>dialog.accept())
    await page.goto(edit)
    await title.fill('Unsaved')
    const saved=page.getByText('Text autosaved for 24 hours',{exact:true})
    await saved.waitFor()
    assert.equal((await remote.send('GET',path,undefined,200)).data.revision,1)
    assert(!await page.evaluate(()=>JSON.stringify([localStorage,sessionStorage]).includes('Unsaved')))
    await remote.send('PATCH',path,{title:'Peer',content:'Peer body',versions:{1:1}},200)
    const submit=page.locator('.editor-actions button[type=submit]')
    const conflict=page.waitForResponse(r=>r.request().method()==='PATCH'&&r.url().endsWith('/'+path))
    await submit.click()
    assert.equal((await conflict).status(),409)
    assert.equal(await title.inputValue(),'Unsaved')
    await saved.waitFor()
    await page.reload()
    await page.getByText('Revision changed. Check the current text before restoring.',{exact:true}).waitFor()
    assert.equal(await title.inputValue(),'Peer')
    await page.getByRole('button',{name:'Restore text',exact:true}).click()
    assert.equal(await title.inputValue(),'Unsaved')
    await saved.waitFor()
    const deleted=page.waitForResponse(r=>r.request().method()==='DELETE'&&r.url().includes('/drafts/'))
    await submit.click()
    assert.equal((await deleted).status(),204)
    await page.waitForURL(url=>!url.searchParams.has('edit'))
    await page.goto(edit)
    await title.waitFor()
    assert.equal(await title.inputValue(),'Unsaved')
    assert.equal(await page.getByRole('button',{name:'Restore text'}).count(),0)
    const mobile=remote.page
    mobile.on('dialog',dialog=>dialog.accept())
    await mobile.goto(replica+'/admin/'+resource+'?locale=en&edit=new')
    await mobile.locator('input#title').fill('Temporary')
    await mobile.getByText('Text autosaved for 24 hours',{exact:true}).waitFor()
    await mobile.reload()
    const discard=mobile.getByRole('button',{name:'Discard autosave',exact:true})
    await discard.click()
    await discard.waitFor({state:'hidden'})
    assert.equal(await mobile.locator('input#title').inputValue(),'')
    assert.deepEqual(errors,[])
    console.log('Per-user autosave, reload, 409 retention, explicit recovery, cleanup and new draft discard PASS')
}finally{await browser.close()}
