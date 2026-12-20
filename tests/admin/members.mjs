// 验证宿主开放标识后，成员抽屉、精确查询和实际登录使用同一份数据。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {DatabaseSync} from 'node:sqlite'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,path]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
const api=origin+'/api/admin/v1/'
const db=new DatabaseSync(path,{timeout:5000})
const browser=await chromium.launch()
try {
    db.exec(`ALTER TABLE users ADD COLUMN username VARCHAR(64);
ALTER TABLE users ADD COLUMN phone VARCHAR(64);
CREATE UNIQUE INDEX users_username ON users(username);
CREATE UNIQUE INDEX users_phone ON users(phone);
UPDATE users SET username='root', phone='13800000001' WHERE id=1;`)
    const page=await browser.newPage({locale:'en-US',viewport:{width:390,height:850}})
    const errors=[]
    page.on('pageerror',e=>errors.push(e.message))
    page.setDefaultTimeout(10000)
    const http=page.request
    async function login(client,login,password,status){
        const session=(await (await client.get(api+'session')).json()).data
        const res=await client.post(api+'login',{headers:{'X-CSRF-TOKEN':session.csrf_token},data:{login,password}})
        assert.equal(res.status(),status)
        if(status===200)return {'X-CSRF-TOKEN':(await res.json()).data.csrf_token}
    }
    const headers=await login(http,'admin@example.test','admin-session-fixture',200)
    async function post(endpoint,data,status){
        const response=await http.post(api+endpoint,{headers,data})
        assert.equal(response.status(),status,endpoint)
        return (await response.json()).data
    }
    const role=await post('roles',{name:'Desk editor',abilities:['admin.access']},201)
    const password='New!Account7843'
    const email='reader.'+'x'.repeat(41)+'@example.test'
    const {id}=await post('roles/members',{name:'Reader',email,username:'reader_2',phone:'13800000002',
        password,password_confirmation:password,role_id:role.id},201)
    const endpoint='roles/members/'+id
    const original=db.prepare('SELECT name,username,phone,email FROM users WHERE id=?')
    const read=()=>({...original.get(id)})
    const before=read()
    const url=origin+'/admin?locale=en&tab=page-U01'
    await page.goto(url)
    const drawer=page.locator('.ant-drawer:visible')
    async function edit(name){
        await page.locator('.member-grid tbody tr').filter({hasText:name}).getByRole('button',{name:'Edit',exact:true}).click()
        await drawer.locator('.member-detail strong').filter({hasText:name}).waitFor()
        assert.equal(await drawer.locator('bdi').first().innerText(),email)
        assert(await drawer.locator('.member-detail').evaluate(e=>e.scrollWidth<=e.clientWidth+1))
    }
    await edit('Reader')
    const form=drawer.locator('form:has(#username)')
    const field=key=>form.locator('#'+key)
    assert.equal(await field('username').inputValue(),before.username)
    assert.equal(await field('phone').inputValue(),before.phone)
    const save=async status=>{
        const [reply]=await Promise.all([
            page.waitForResponse(r=>r.url()===api+endpoint&&r.request().method()==='PATCH'),
            form.getByRole('button',{name:'Save',exact:true}).click()
        ])
        assert.equal(reply.status(),status)
    }
    await field('name').fill('Editor')
    await field('username').fill('root')
    await field('phone').fill('13800000003')
    await save(409)
    assert.deepEqual(read(),before)
    assert.equal(await field('name').inputValue(),'Editor')
    await field('username').fill('editor_2')
    await field('phone').fill('13800000001')
    await save(409)
    assert.deepEqual(read(),before)
    await field('phone').fill('13800000003')
    await save(204)
    await drawer.waitFor({state:'hidden'})
    const after={name:'Editor',username:'editor_2',phone:'13800000003',email}
    assert.deepEqual(read(),after)
    await page.reload()
    await edit(after.name)
    for(const key of ['username','phone'])assert.equal(await field(key).inputValue(),after[key])
    for(const key of ['username','phone']){
        for(const [value,status] of [[before[key],401],[after[key],200]]){
            const {items}=await post('roles/members/lookup',{login:value},200)
            assert.deepEqual(items.map(i=>i.id),status===200?[id]:[])
            const client=await browser.newContext()
            await login(client.request,value,password,status)
            if(status===200){
                assert.equal((await (await client.request.get(api+'me')).json()).data.id,id)
                assert.equal((await client.request.get(api+'roles/members')).status(),403)
            }
            await client.close()
        }
    }
    assert.equal((await http.patch(api+'roles/members/1',{headers,data:{name:'Self'}})).status(),403)
    assert.equal(original.get(1).name,'Fixture')
    db.prepare('DELETE FROM admin_role_users WHERE user_id=?').run(id)
    await field('name').fill('Stale')
    await save(403)
    assert.deepEqual(read(),after)
    assert.deepEqual(errors,[])
    console.log('Member detail, conflicts, saved identifiers, credential change and stale editor PASS')
}finally{
    db.close()
    await browser.close()
}
