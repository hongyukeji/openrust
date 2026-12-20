// 服务器及 SQLite 均由 admin_links 在隔离目录准备。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {DatabaseSync} from 'node:sqlite'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [, , origin, database] = process.argv
assert.equal(new URL(origin).hostname, '127.0.0.1')
const browser = await chromium.launch()
const db = new DatabaseSync(database)
try {
    const context = await browser.newContext({locale:'en-US'})
    const api = origin + '/api/admin/v1/'
    const session = await context.request.get(api+'session')
    const login = await context.request.post(api+'login', {
        headers:{'X-CSRF-TOKEN':(await session.json()).data.csrf_token},
        data:{email:'admin@example.test',password:'admin-session-fixture'},
    })
    assert.equal(login.status(),200)
    const headers = {'X-CSRF-TOKEN':(await login.json()).data.csrf_token}
    const page = await context.newPage()
    page.setDefaultTimeout(8000)
    for (const [resource, ability, width] of [['blog-articles','blog.article',1280],['forum-topics','forum.topic',390]]) {
        await page.setViewportSize({width,height:900})
        const data = {title:'Link test',content:'Link body'}
        if (resource==='forum-topics') data.kind='discussion'
        const saved = await context.request.post(api+resource,{headers,data})
        assert.equal(saved.status(),201)
        const id = String((await saved.json()).data.id)
        const list = origin+'/admin/'+resource+'?locale=en&search=Link&'
        const edits = []
        page.on('request',request=>{
            if (request.url().startsWith(api+resource+'/')) edits.push(request.url())
        })
        async function listOnly(query) {
            edits.length=0
            await page.goto(list+query,{waitUntil:'networkidle'})
            await page.getByText('Link test',{exact:true}).first().waitFor()
            assert.deepEqual(edits,[],query)
            const args = new URL(page.url()).searchParams
            assert.equal(args.get('search'),'Link')
            assert(!args.has('record') && !args.has('edit'),page.url())
            assert.equal(await page.getByRole('dialog').count(),0)
            assert.equal(await page.locator('input#title').count(),0)
        }
        for (const query of ['record='+id+'e0','record=0'+id,'record='+id+'&record=2',
                              'edit='+id+'&record=2','edit=new&edit='+id,'edit=9007199254740993']) {
            await listOnly(query)
        }
        await page.goto(list+'record='+id)
        await page.getByRole('dialog').getByText('Link body',{exact:true}).first().waitFor()
        await page.keyboard.press('Escape')
        await page.getByRole('dialog').waitFor({state:'hidden'})
        assert.equal(new URL(page.url()).searchParams.get('search'),'Link')
        await page.goto(list+'edit='+id)
        await page.locator('input#title').waitFor()
        assert.equal(await page.locator('input#title').inputValue(),'Link test')
        const drop = db.prepare("DELETE FROM admin_role_permissions WHERE role_id=(SELECT id FROM admin_roles WHERE name='administrator') AND ability=?")
        for (const permission of ['update','create','view']) {
            assert.equal(drop.run(ability+'.'+permission).changes,1)
        }
        for (const query of ['edit='+id,'edit=new','record='+id]) await listOnly(query)
        assert.equal(await page.getByRole('button',{name:/^(New|Create|View|Edit)$/}).count(),0)
        const denied = await context.request.patch(api+resource+'/'+id,{headers,data:{title:'Denied',versions:{[id]:1}}})
        assert.equal(denied.status(),403)
        assert.equal((await context.request.get(api+resource+'/'+id)).status(),403)
        console.log(resource,width,'深链接、筛选恢复、撤权及直接访问验证通过')
    }
} finally {
    db.close()
    await browser.close()
}
