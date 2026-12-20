import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {readFileSync} from 'node:fs'
import {join} from 'node:path'
import {DatabaseSync} from 'node:sqlite'

const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [, , origin, root]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
const api=origin+'/api/admin/v1/'
const db=new DatabaseSync(join(root,'links.sqlite'),{timeout:5000})
const browser=await chromium.launch()
try {
    const page=await browser.newPage({locale:'en-US'})
    page.setDefaultTimeout(6000)
    const http=page.request
    const csrf=(await (await http.get(api+'session')).json()).data.csrf_token
    const login=await http.post(api+'login',{headers:{'X-CSRF-TOKEN':csrf},data:{email:'admin@example.test',password:'admin-session-fixture'}})
    assert.equal(login.status(),200)
    const headers={'X-CSRF-TOKEN':(await login.json()).data.csrf_token}
    const route=(name,query='')=>origin+'/admin/'+name+'?locale=en'+query
    const errors=[]
    page.on('pageerror',err=>errors.push(err.message))
    const title={component:'admin-headline'}
    const schema=await (await http.get(api+'schemas/blog-articles')).json()
    assert.deepEqual(schema.data.fields.find(f=>f.name==='title').control,title)
    assert.deepEqual(schema.data.form.properties.title['x-admin-control'],title)
    const def=JSON.parse(readFileSync(join(root,'schema.json'),'utf8'))
    const property=def.paths['/blog-articles'].post.requestBody.content['application/json'].schema.properties.title
    assert.deepEqual(property['x-admin-control'],title)
    assert.equal(property.maxLength,160)
    await page.goto(route('briefing'))
    await page.locator('admin-editor').filter({hasText:'编辑账号 1'}).waitFor()
    assert.equal(await page.locator('#admin').getAttribute('data-components'),'/admin-components.js')
    const blog=api+'blog-articles'
    const post=await http.post(blog,{headers,data:{title:'Initial',content:'Body'}})
    assert.equal(post.status(),201)
    const {id}= (await post.json()).data
    const edit=route('blog-articles','&edit='+id)
    await page.goto(edit)
    const field=page.locator('admin-headline input')
    await field.waitFor()
    assert.equal(await field.inputValue(),'Initial')
    await field.fill('Revised')
    const saved=page.waitForResponse(r=>r.url()===blog+'/'+id&&r.request().method()==='PATCH')
    await page.locator('.editor-actions button[type=submit]').click()
    assert.equal((await saved).status(),200)
    const item=async()=>(await (await http.get(blog+'/'+id)).json()).data
    assert.equal((await item()).title,'Revised')
    assert.equal((await http.patch(blog+'/'+id,{headers,data:{title:'x'.repeat(161),versions:{[id]:(await item()).revision}}})).status(),422)
    assert.equal((await item()).title,'Revised')
    await page.route(origin+'/admin-components.js',route=>route.abort(),{times:1})
    await page.goto(edit)
    await page.locator('.ant-alert-warning').filter({hasText:'admin-headline'}).waitFor()
    assert.equal(await page.locator('input#title').inputValue(),'Revised')
    console.log('宿主页面、受控字段、元数据、原文读写和加载失败回退通过')
    const forum=api+'forum-topics'
    const question={title:'Question',kind:'question',content:'Body'}
    assert.equal((await http.post(forum,{headers,data:{...question,kind:'unknown'}})).status(),422)
    assert.equal((await http.post(forum,{headers,data:question})).status(),201)
    const nav=api+'cms-header'
    const entry=await http.post(nav,{headers,data:{title:'Before',visible:false}})
    assert.equal(entry.status(),201)
    const key=(await entry.json()).data.id
    await page.goto(route('cms-header'))
    await page.locator('tr[data-row-key="'+key+'"]').getByRole('button',{name:'Edit',exact:true}).click()
    const toggle=page.locator('#visible')
    await toggle.waitFor()
    assert.equal(await toggle.getAttribute('aria-checked'),'false')
    await toggle.click()
    await page.getByRole('dialog').locator('input#title').fill('After')
    const changed=page.waitForResponse(r=>r.url()===nav+'/'+key&&r.request().method()==='PATCH')
    await page.locator('.drawer-actions button[type=submit]').click()
    const updated=await changed
    assert.equal(updated.status(),200)
    assert.equal(updated.request().postDataJSON().visible,true)
    const read=async()=>(await (await http.get(nav+'/'+key)).json()).data
    assert.equal((await read()).title,'After')
    assert.equal(Number((await read()).visible),1)
    await page.goto(route('cms-header'))
    await page.locator('tr[data-row-key="'+key+'"]').getByRole('button',{name:'Edit',exact:true}).click()
    await page.locator('#visible[aria-checked=true]').waitFor()
    assert.equal((await http.post(nav,{headers,data:{title:'Invalid',visible:'invalid'}})).status(),422)
    console.log('论坛枚举与 CMS 文字和开关联验通过')
    const deny=db.prepare("DELETE FROM admin_role_permissions WHERE role_id=(SELECT id FROM admin_roles WHERE name='administrator') AND ability=?")
    assert.equal(deny.run('admin.pages.briefing.view').changes,1)
    assert.equal(deny.run('blog.article.update').changes,1)
    assert.equal((await http.get(api+'schemas/briefing')).status(),403)
    assert.equal((await http.patch(blog+'/'+id,{headers,data:{title:'Denied',versions:{[id]:(await item()).revision}}})).status(),403)
    await page.goto(edit,{waitUntil:'networkidle'})
    assert.equal(await field.count(),0)
    assert.equal((await item()).title,'Revised')
    assert.deepEqual(errors,[])
    console.log('撤权后不能读取页面或编辑字段，通过')
} finally {
    db.close()
    await browser.close()
}
