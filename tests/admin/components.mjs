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
    const slots=async resource=>(await (await http.get(api+'schemas/'+resource)).json()).data.slots
    const articles=await slots('blog-articles')
    assert.deepEqual(articles.header.map(b=>b.body),['Default','First','Second','Last','Site editor 1'])
    assert.equal(articles.edit[0].body,'Authorized')
    assert.deepEqual((await slots('forum-topics')).header.map(b=>b.body),['Forum only'])
    for(const [resource,label,other] of [['blog-articles','Site editor 1','Forum only'],['forum-topics','Forum only','Site editor 1']]){
        await page.goto(route(resource))
        await page.getByText(label,{exact:true}).first().waitFor()
        assert.equal(await page.getByText(other,{exact:true}).count(),0)
    }
    const title={component:'admin-headline'}
    const schema=await (await http.get(api+'schemas/blog-articles')).json()
    assert.deepEqual(schema.data.fields.find(f=>f.name==='title').control,title)
    assert.deepEqual(schema.data.form.properties.title['x-admin-control'],title)
    const def=JSON.parse(readFileSync(join(root,'schema.json'),'utf8'))
    const draft=def.paths['/blog-articles/drafts/{draft}']
    for(const method of ['put','delete']){
        assert.equal(draft[method].parameters[0].name,'X-CSRF-TOKEN')
        assert.equal(draft[method].parameters[0].required,true)
    }
    assert.deepEqual(draft.put.requestBody.content['application/json'].schema.properties.fields.propertyNames.enum,schema.data.autosave)
    const property=def.paths['/blog-articles'].post.requestBody.content['application/json'].schema.properties.title
    assert.deepEqual(property['x-admin-control'],title)
    assert.equal(property.maxLength,160)
    await page.goto(route('briefing'))
    await page.locator('admin-editor').filter({hasText:'编辑账号 1'}).waitFor()
    assert.equal(await page.locator('#admin').getAttribute('data-components'),'/admin-components.js')
    await verifyOverrides(page,http,headers,api,route)
    const blog=api+'blog-articles'
    const post=await http.post(blog,{headers,data:{title:'Initial',content:'Body'}})
    assert.equal(post.status(),201)
    const {id}= (await post.json()).data
    const edit=route('blog-articles','&edit='+id)
    await page.goto(edit)
    const field=page.locator('admin-headline input')
    await field.waitFor()
    assert.equal(await field.inputValue(),'Initial')
    const autosaved=page.waitForResponse(r=>r.url().includes('/drafts/')&&r.request().method()==='PUT')
    await field.fill('Revised')
    const snapshot=await autosaved
    assert.equal(snapshot.status(),204)
    assert.deepEqual(snapshot.request().postDataJSON().fields,{title:'Revised'})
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
    const submit=def.paths['/blog-articles/{record}/actions/submit'].post
    const result=submit.responses['200'].content['application/json'].schema.properties.data
    assert.equal(result.properties.redirect_resource.const,'blog-reviews')
    await submitForReview(page,http,headers,api,route,deny)
    assert.equal(deny.run('admin.pages.briefing.view').changes,1)
    assert.equal(deny.run('blog.article.update').changes,1)
    assert.equal((await slots('blog-articles')).edit,undefined)
    console.log('模块默认、业务追加顺序、宿主替换、博客论坛隔离与撤权通过')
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

async function verifyOverrides(page,http,headers,api,route) {
    const schema=async (locale)=>(await (await http.get(api+'schemas/blog-articles?locale='+locale)).json()).data
    const fields=(await schema('en')).fields
    assert.equal(fields.find(f=>f.name==='title').label,'Editorial headline')
    assert.equal(fields.find(f=>f.name==='content').label,'Body')
    assert.notEqual((await schema('zh-Hans')).fields.find(f=>f.name==='title').label,'Editorial headline')
    const url=api+'settings/ui_brand'
    const values=async()=>(await (await http.get(url)).json()).data.values
    const original=await values()
    assert.equal(original.title,'编辑部')
    assert.equal(original.primary,'#00796b')
    const update=async(original,values,status)=>{
        const response=await http.patch(url,{headers,data:{original,values}})
        assert.equal(response.status(),status)
    }
    const accent=async(want)=>{
        await page.goto(route('briefing'))
        await page.locator('admin-editor').waitFor()
        await page.waitForFunction(value=>getComputedStyle(document.querySelector('.ant-app')).getPropertyValue('--accent').trim()===value,want)
    }
    await accent(original.primary)
    await update(original,{primary:'not-a-color'},422)
    assert.deepEqual(await values(),original)
    await update(original,{primary:'#974012',title:'Editorial team'},204)
    await accent('#974012')
    assert.equal(await page.locator('#admin').getAttribute('data-primary'),'#974012')
    await page.evaluate(()=>localStorage.setItem('openrust.admin.accent./admin.1','#0f724a'))
    await accent('#0f724a')
    assert.equal((await values()).primary,'#974012')
    await page.evaluate(()=>localStorage.removeItem('openrust.admin.accent./admin.1'))
    await accent('#974012')
    await update(await values(),{primary:original.primary,title:original.title},204)
    await accent(original.primary)
    console.log('宿主翻译、未覆盖字段、跨语言隔离、品牌配置及个人主题优先级通过')
}

async function submitForReview(page,http,headers,api,route,deny) {
    const blog=api+'blog-articles'
    const create=async title=>{
        const response=await http.post(blog,{headers,data:{title,content:'Text'}})
        assert.equal(response.status(),201)
        return (await response.json()).data.id
    }
    const submit=async(id,status)=>{
        const row=page.locator('tr[data-row-key="'+id+'"]')
        await row.getByRole('button',{name:'Submit for review'}).click()
        // 成功后页面立即离开，先读取真实响应再原样交给浏览器。
        const result=Promise.withResolvers()
        await page.route(blog+'/'+id+'/actions/submit',async route=>{
            try {
                const response=await route.fetch()
                const body=await response.json()
                await route.fulfill({response})
                result.resolve({status:response.status(),body})
            } catch(error) {
                result.reject(error)
            }
        },{times:1})
        await page.locator('.ant-popconfirm:visible .ant-btn-primary').click()
        const response=await result.promise
        assert.equal(response.status,status)
        return response.body.data
    }
    const id=await create('Redirect test')
    const list=route('blog-articles','&page=1&per_page=20')
    await page.goto(list,{waitUntil:'networkidle'})
    const update=await http.patch(blog+'/'+id,{headers,data:{title:'Updated before submit',versions:{[id]:1}}})
    assert.equal(update.status(),200)
    await submit(id,409)
    assert.equal(page.url(),list)
    await page.reload({waitUntil:'networkidle'})
    const saved=await submit(id,200)
    assert.equal(saved.redirect_resource,'blog-reviews')
    await page.waitForURL(url=>url.pathname==='/admin/blog-reviews'&&url.searchParams.get('locale')==='en')
    await page.locator('.resource-grid').waitFor()
    assert.equal((await http.get(api+'blog-reviews')).status(),200)
    const second=await create('No redirect')
    await page.goto(list,{waitUntil:'networkidle'})
    // 页面已加载后再撤销审核列表权限。仍可提交，但不能使用旧权限导航。
    assert.equal(deny.run('blog.review.view_any').changes,1)
    assert.deepEqual(await submit(second,200),{id:second})
    await page.waitForLoadState('networkidle')
    assert.equal(page.url(),list)
    assert.equal((await http.get(api+'blog-reviews')).status(),403)
    console.log('博客提交冲突留页、成功跳转审核、撤权后提交不跳转通过')
}
