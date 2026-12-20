// 两位管理员拥有相同角色，验证私人待办按所有者隔离。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {DatabaseSync} from 'node:sqlite'

const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,database]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
const db=new DatabaseSync(database,{timeout:5000})
const api=origin+'/api/admin/v1/'
const browser=await chromium.launch()
try {
    db.exec(`INSERT INTO users(name,email,password) SELECT 'Peer','other@example.test',password FROM users WHERE id=1;
INSERT INTO admin_role_users(role_id,user_id) SELECT role_id,2 FROM admin_role_users WHERE user_id=1;`)
    async function signIn(email) {
        const context=await browser.newContext({locale:'en-US',viewport:{width:1280,height:850}})
        const token=(await (await context.request.get(api+'session')).json()).data.csrf_token
        const response=await context.request.post(api+'login',{headers:{'X-CSRF-TOKEN':token},data:{email,password:'admin-session-fixture'}})
        assert.equal(response.status(),200)
        return {context,headers:{'X-CSRF-TOKEN':(await response.json()).data.csrf_token}}
    }
    const {context}=await signIn('admin@example.test')
    const peer=await signIn('other@example.test')
    const page=await context.newPage()
    page.setDefaultTimeout(8000)
    const errors=[]
    page.on('pageerror',e=>errors.push(e.message))
    const expectWrite=async (method,path,click,status=200)=>{
        const response=page.waitForResponse(r=>new URL(r.url()).pathname==='/api/admin/v1/'+path&&r.request().method()===method)
        const [r]=await Promise.all([response,click()])
        assert.equal(r.status(),status,method+' '+path)
        if(method==='PATCH') {
            const stored=(await (await context.request.get(api+path)).json()).data
            assert.equal(stored.id,id)
            assert.equal(stored.status,row().status)
            assert.equal(stored.priority,row().priority)
            assert.equal(stored.content,row().content)
            assert.equal(stored.title,title)
        }
        return r
    }
    const title='Review draft'
    const home=origin+'/admin?locale=en'
    await page.goto(home)
    const card=page.locator('.task-card')
    const field=card.locator('.task-create input')
    await field.fill('    ')
    assert(await card.locator('button[type=submit]').isDisabled())
    await field.fill(title)
    const created=await expectWrite('POST','todos',()=>field.press('Enter'),201)
    const id=(await created.json()).data.id
    const path='todos/'+id
    const row=()=>db.prepare('SELECT * FROM admin_todos WHERE id=?').get(id)
    assert.equal(row().owner_id,1)
    const item=card.locator('.task-row').filter({hasText:title})
    await item.waitFor()
    const other=peer.context.request
    assert.equal((await (await other.get(api+'todos')).json()).meta.total,0)
    assert.equal((await other.get(api+path)).status(),404)
    assert.equal((await other.patch(api+path,{headers:peer.headers,data:{title:'stolen'}})).status(),404)
    assert.equal((await other.delete(api+path,{headers:peer.headers})).status(),404)
    assert.equal(row().title,title)

    await expectWrite('PATCH',path,()=>item.getByRole('checkbox').click())
    assert.equal(row().status,'done')
    await card.getByText('Completed',{exact:true}).click()
    await item.waitFor()
    await expectWrite('PATCH',path,()=>item.getByRole('checkbox').click())
    assert.equal(row().status,'pending')
    console.log('同角色隔离、工作台创建、完成与重开通过')

    const edit=origin+'/admin/todos?locale=en&edit='+id
    await page.goto(edit)
    const editor=page.locator('.editor')
    const body=editor.locator('textarea#content')
    await body.fill('**Review**\n\n<em data-raw>plain</em>')
    await editor.getByText('Preview',{exact:true}).click()
    await editor.locator('article.markdown strong').waitFor()
    assert.equal(await editor.locator('[data-raw]').count(),0)
    await page.locator('.ant-form-item').filter({has:page.locator('#priority')}).locator('.ant-select').click()
    await page.locator('.ant-select-item-option:visible').filter({hasText:/Urgent|紧急/}).first().click()
    const save=()=>page.getByRole('button',{name:'Save',exact:true}).click()
    await expectWrite('PATCH',path,save)
    assert.equal(row().priority,'urgent')
    await page.goto(home)
    await item.getByRole('button',{name:title,exact:true}).click()
    await page.locator('.ant-drawer article.markdown strong').waitFor()
    const query='?filter%5Bpriority%5D=urgent&filter%5Bstatus%5D='
    for(const status of ['done','pending']) {
        const expected=status==='done'?0:1
        const result=await context.request.get(api+'todos'+query+status)
        assert.equal((await result.json()).meta.total,expected)
        await page.goto(origin+'/admin/todos'+query+status+'&locale=en',{waitUntil:'networkidle'})
        assert.equal(await page.locator('.resource-grid .ant-table-row').filter({hasText:title}).count(),expected)
    }
    for(const [query,expected] of [['filter%5Bpriority%5D=normal',0],['search=Review',1],['search=not-present',0]]) {
        const found=await context.request.get(api+'todos?'+query)
        assert.equal(found.status(),200)
        assert.equal((await found.json()).meta.total,expected)
    }
    await page.setViewportSize({width:390,height:844})
    await page.goto(edit)
    await body.waitFor()
    assert.match(await body.inputValue(),/Review/)
    await body.fill('')
    await expectWrite('PATCH',path,save)
    assert.equal(row().content,null)
    await page.setViewportSize({width:1280,height:850})
    await page.goto(origin+'/admin/todos?locale=en')
    const record=page.locator('.resource-grid .ant-table-row').filter({hasText:title})
    await record.getByRole('button',{name:'Delete',exact:true}).click()
    await expectWrite('DELETE',path,()=>page.locator('.ant-popconfirm button.ant-btn-primary').click())
    assert.equal(row(),undefined)
    assert.equal((await context.request.get(api+path)).status(),404)
    assert.deepEqual(errors,[])
    console.log('内容预览、优先级与状态筛选、窄屏清空与删除通过')
} finally {
    await browser.close()
    db.close()
}
