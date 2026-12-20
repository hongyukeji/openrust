// 在展开行创建组织下级，检查切换组织或部门后旧任职不可提交。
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
    db.exec("INSERT INTO users(name,email,password) SELECT 'Reader','reader@example.test',password FROM users WHERE id=1")
    const page=await browser.newPage({locale:'en-US',viewport:{width:390,height:840}})
    page.setDefaultTimeout(10000)
    const errors=[]
    page.on('pageerror',e=>errors.push(e.message))
    const http=page.request
    async function login(password) {
        const session=(await (await http.get(api+'session')).json()).data
        return http.post(api+'login',{headers:{'X-CSRF-TOKEN':session.csrf_token},data:{email:'admin@example.test',password}})
    }
    const password='admin-session-fixture'
    assert.equal((await login(password)).status(),200)
    await page.goto(origin+'/admin?locale=en&tab=page-U07')
    const catalog=page.locator('main')
    const row=name=>catalog.locator('tr.ant-table-row').filter({hasText:name})
    const expand=name=>row(name).locator('button.ant-table-row-expand-icon').click()
    const drawer=page.locator('.ant-drawer')
    const create=async(kind,name,expected=201)=>{
        await drawer.locator('#name').fill(name)
        const [r]=await Promise.all([
            page.waitForResponse(r=>r.url()===api+'organization/'+kind&&r.request().method()==='POST'),
            drawer.locator('button[type=submit]').click()
        ])
        assert.equal(r.status(),expected)
        if(expected!==201){
            assert.equal(await drawer.locator('#name').inputValue(),name)
            return
        }
        await drawer.locator('#name').waitFor({state:'detached'})
        return (await r.json()).data.id
    }
    const add=kind=>catalog.locator('.ant-table-title button').filter({hasText:kind}).click()
    await add('Organization')
    const company=await create('companies','Editorial')
    await expand('Editorial')
    await add('Department')
    const selected=async(field,text)=>{
        const control=drawer.locator('.ant-select').filter({has:page.locator('#'+field)})
        assert((await control.innerText()).includes(text),field+' expected '+text)
    }
    await selected('organization_id','Editorial')
    const desk=await create('departments','Local')
    const child=()=>row('Local').getByRole('button',{name:'Add subdepartment'}).click()
    await child()
    await selected('parent_id','Editorial / Local')
    const branch=await create('departments','Field')
    await child()
    await create('departments','Field',409)
    await drawer.locator('.ant-drawer-close').click()
    await drawer.locator('#name').waitFor({state:'detached'})
    await expand('Local')
    await add('Position')
    await selected('department_id','Editorial / Local')
    const post=await create('positions','Editor')
    await row('Editor').filter({hasText:'pos-'+post}).waitFor()
    const directory=(await (await http.get(api+'organization')).json()).data
    assert.equal(directory.departments.find(d=>d.id===desk).organization_id,company)
    assert.equal(directory.departments.find(d=>d.id===branch).parent_id,desk)
    assert.equal(directory.positions.find(p=>p.id===post).department_id,desk)
    assert.equal(directory.departments.length,2)

    await page.goto(origin+'/admin?locale=en&tab=page-U10')
    await page.locator('.assignments-grid').waitFor()
    await page.locator('.assignments-grid tbody tr').filter({hasText:'Reader'}).getByRole('button',{name:'Assign position'}).click()
    const form=drawer.locator('.assignment-editor form')
    const choose=async(field,label)=>{
        await form.locator('#'+field).click()
        await page.locator('.ant-select-dropdown:visible .ant-select-item-option-content').filter({hasText:new RegExp('^'+label+'$')}).click()
        await page.locator('.ant-select-dropdown:visible').waitFor({state:'hidden'})
    }
    const empty=async field=>assert.equal((await form.locator('.ant-select').filter({has:page.locator('#'+field)}).innerText()).trim(),'')
    const pick=async()=>{
        await choose('department','Editorial / Local')
        await choose('position','Editor · pos-'+post)
        await selected('position','Editor · pos-'+post)
    }
    await choose('company','Editorial')
    await pick()
    await choose('department','Editorial / Local / Field')
    await empty('position')
    await pick()
    await choose('company','Default organization')
    await empty('department')
    await empty('position')
    assert(await form.locator('#position').isDisabled())
    await form.locator('button[type=submit]').click()
    await form.locator('.ant-form-item-explain-error').first().waitFor()
    assert.equal(db.prepare('SELECT COUNT(*) AS n FROM admin_assignments').get().n,0)
    await choose('company','Editorial')
    await pick()
    const [assigned]=await Promise.all([
        page.waitForResponse(r=>r.url()===api+'organization/members/2/'+desk+'/'+post&&r.request().method()==='PUT'),
        form.locator('button[type=submit]').click()
    ])
    assert.equal(assigned.status(),204)
    await page.reload()
    const roster=page.locator('.assignments-grid tbody')
    await roster.getByText('Editorial / Local · Editor',{exact:false}).first().waitFor()
    assert(!(await roster.innerText()).includes('Fixture'))
    const job=db.prepare('SELECT department_id,position_id FROM admin_assignments WHERE user_id=2').get()
    assert.equal(job.department_id,desk)
    assert.equal(job.position_id,post)
    assert.equal(db.prepare('SELECT COUNT(*) AS n FROM admin_role_users WHERE user_id=2').get().n,0)
    assert.deepEqual(errors,[])
    console.log('Organization expansion, inline creation, duplicate retention and linked assignment reset PASS')
} finally {
    await browser.close()
    db.close()
}
