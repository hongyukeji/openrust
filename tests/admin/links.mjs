// 服务器及 SQLite 均由 admin_links 在隔离目录准备。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {DatabaseSync} from 'node:sqlite'
import {createHash} from 'node:crypto'
import {readFileSync} from 'node:fs'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const [, , origin, database] = process.argv
assert.equal(new URL(origin).hostname, '127.0.0.1')
const browser = await chromium.launch()
const db = new DatabaseSync(database)
try {
    const context = await browser.newContext({locale:'en-US',hasTouch:true})
    await verifyEntry(context)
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
        const row = page.locator(`tr[data-row-key="${id}"]`)
        const view = row.getByRole('button',{name:'View',exact:true})
        async function verifyDetail(resize = false) {
            const dialog = page.getByRole('dialog')
            await dialog.getByText('Link body',{exact:true}).first().waitFor()
            assert.equal(new URL(page.url()).searchParams.get('record'),id)
            if (resize) {
                await page.setViewportSize({width:390,height:900})
                await page.waitForFunction(() => {
                    const view = document.querySelector('tr[data-row-key] button[title^="View #"]')
                    return view && !view.closest('td').innerText.includes('Edit')
                })
            }
            await page.keyboard.press('Escape')
            await dialog.waitFor({state:'hidden'})
            const params = new URL(page.url()).searchParams
            assert.equal(params.get('search'),'Link')
            assert(!params.has('record'))
        }
        await page.goto(list)
        await view.waitFor()
        for (const size of [1280,390]) {
            await page.setViewportSize({width:size,height:900})
            if (size===390) {
                await page.waitForFunction(() => {
                    const button = document.querySelector('tr[data-row-key] button[title^="View #"]')
                    const rect = button?.getBoundingClientRect()
                    return rect && rect.left>=0 && rect.right<=innerWidth && rect.height>=44 && rect.width>=44
                })
                await view.tap()
                await verifyDetail()
            } else {
                await row.locator('td').filter({has:page.getByRole('button',{name:'Edit',exact:true})})
                    .getByRole('button',{name:'View',exact:true}).waitFor()
                for (const key of ['Enter','Space']) {
                    await view.press(key)
                    await verifyDetail(key==='Space')
                    await page.waitForFunction(() => document.activeElement?.title?.startsWith('View #'))
                    assert(await view.evaluate(button=>button===document.activeElement))
                }
                await page.setViewportSize({width:1280,height:900})
                await row.getByText('Link test',{exact:true}).first().dblclick()
                await verifyDetail()
            }
        }
        await page.setViewportSize({width,height:900})
        await page.goto(list+'record='+id)
        await page.getByRole('dialog').getByText('Link body',{exact:true}).first().waitFor()
        await page.keyboard.press('Escape')
        await page.getByRole('dialog').waitFor({state:'hidden'})
        assert.equal(new URL(page.url()).searchParams.get('search'),'Link')
        await page.goto(list+'edit='+id)
        await page.locator('input#title').waitFor()
        assert.equal(await page.locator('input#title').inputValue(),'Link test')
        await checkPages(context,page,api,resource,headers,data,origin)
        const drop = db.prepare("DELETE FROM admin_role_permissions WHERE role_id=(SELECT id FROM admin_roles WHERE name='administrator') AND ability=?")
        for (const permission of ['update','create','view']) {
            assert.equal(drop.run(ability+'.'+permission).changes,1)
        }
        for (const query of ['edit='+id,'edit=new','record='+id]) await listOnly(query)
        assert.equal(await page.getByRole('button',{name:/^(New|Create|View|Edit)$/}).count(),0)
        await row.getByText('Link test',{exact:true}).first().dblclick()
        assert.deepEqual(edits,[])
        assert.equal(await page.getByRole('dialog').count(),0)
        const denied = await context.request.patch(api+resource+'/'+id,{headers,data:{title:'Denied',versions:{[id]:1}}})
        assert.equal(denied.status(),403)
        assert.equal((await context.request.get(api+resource+'/'+id)).status(),403)
        console.log(resource,width,'深链接、筛选恢复、撤权及直接访问验证通过')
    }
} finally {
    db.close()
    await browser.close()
}

// 每页一条。重新载入第一条时，保留勾选时的版本，避免替用户接受并发修改。
async function checkPages(context,page,api,resource,headers,data,origin) {
    const ids = {}
    for (const n of [3,1,2]) {
        const created = await context.request.post(api+resource,{headers,data:{...data,title:'Order'+n}})
        assert.equal(created.status(),201)
        ids[n]=(await created.json()).data.id
    }
    assert.equal((await context.request.get(api+resource+'?sort=password')).status(),422)
    await page.setViewportSize({width:1280,height:900})
    await page.goto(origin+'/admin/'+resource+'?locale=en&search=Order&per_page=1&sort=title')
    const box = n => page.locator(`tr[data-row-key="${ids[n]}"]`).getByRole('checkbox')
    const bulk = page.getByRole('button',{name:'Selected records'})
    await box(1).check()
    await page.locator('.ant-pagination-next button').click()
    await box(2).check()
    assert.match(await bulk.textContent(),/2 \/ 100/)
    const changed = await context.request.patch(api+resource+'/'+ids[1],{
        headers,data:{title:'Order1 revised',versions:{[ids[1]]:1}},
    })
    assert.equal(changed.status(),200)
    await page.locator('.ant-pagination-prev button').click()
    await page.getByText('Order1 revised',{exact:true}).first().waitFor()
    assert(await box(1).isChecked())
    await bulk.click()
    await page.getByRole('menuitem',{name:'Move to trash'}).click()
    const failed = page.waitForResponse(r=>r.url().startsWith(api+resource+'/bulk/delete'))
    await page.locator('.ant-modal-confirm:visible .ant-btn-primary').click()
    const reply = await failed
    assert.equal(reply.status(),409)
    assert.deepEqual(reply.request().postDataJSON().versions,{[ids[1]]:1,[ids[2]]:1})
    for (const n of [1,2]) assert.equal((await context.request.get(api+resource+'/'+ids[n])).status(),200)
    await page.locator('th.ant-table-column-sort').first().click()
    await box(3).waitFor()
    assert(!await box(3).isChecked())
    assert(await bulk.isDisabled())
    assert.equal(new URL(page.url()).searchParams.get('sort'),'-title')
    console.log(resource,'排序、分页、跨页勾选和版本冲突通过')
}

// 从实际页面读取 URL，核对嵌入资源、条件请求及未命中版本的行为。
async function verifyEntry(context) {
    const page = await context.newPage()
    page.setDefaultTimeout(8000)
    const labels = {
        en:'Sign in', 'zh-Hans':'登录', 'zh-Hant':'登入', ja:'ログイン', ko:'로그인',
        fr:'Se connecter', de:'Anmelden', es:'Iniciar sesión', pt:'Iniciar sessão',
        it:'Accedi', ru:'Войти', ar:'تسجيل الدخول', hi:'साइन इन करें', id:'Masuk',
        vi:'Đăng nhập', th:'เข้าสู่ระบบ', tr:'Giriş yap', nl:'Aanmelden',
    }
    for (const [locale,label] of Object.entries(labels)) {
        await page.goto(origin+'/admin?locale='+locale)
        const login = page.locator('button[type=submit]').first()
        await login.waitFor()
        assert.equal(await login.innerText(),label)
        assert.equal(await page.locator('html').getAttribute('lang'),locale)
        assert.equal(await page.locator('html').getAttribute('dir'),locale==='ar'?'rtl':'ltr')
    }
    for (const [file,attr] of [['app.css','href'],['admin.js','src']]) {
        const path = '/vendor/admin/'+file
        const locator = page.locator(`[${attr}*="${path}"]`)
        const url = await locator.getAttribute(attr)
        const bytes = readFileSync('vendor/openrust-admin/resources/assets/'+file)
        const version = createHash('sha256').update(bytes).digest('hex').slice(0,16)
        assert.equal(url,origin+path+'?id='+version)
        const fresh = await context.request.get(url)
        assert.equal(fresh.status(),200)
        assert.deepEqual(await fresh.body(),bytes)
        assert.equal(fresh.headers().etag,'"'+version+'"')
        assert.match(fresh.headers()['cache-control'],/immutable/)
        const cached = await context.request.get(url,{headers:{'If-None-Match':fresh.headers().etag}})
        assert.equal(cached.status(),304)
        const stale = await context.request.get(origin+path+'?id=stale')
        assert.equal(stale.status(),200)
        assert.equal(stale.headers()['cache-control'],'no-cache')
    }
    await page.close()
    console.log('18 种登录语言、方向、资源版本和缓存复验通过')
}
