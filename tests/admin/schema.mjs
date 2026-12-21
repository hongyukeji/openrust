// 开发者和受限成员分别从两个应用实例检查登记的结构。
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,first,second]=process.argv
for(const origin of [first,second])assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const errors=[]
    const a=await signIn(browser,errors,first,'admin@example.test',390)
    const b=await signIn(browser,errors,second,'admin@example.test',1280)
    const role=(await a.send('POST','roles',{name:'Reviewers',abilities:['admin.access','admin.schedule.view']},201)).data.id
    await a.send('PUT','roles/'+role+'/users/2',{},204)
    const other=await signIn(browser,errors,second,'m2@example.test',390)
    await other.send('GET','dashboard/schema',undefined,403)
    await other.send('GET','dashboard/schema/blog',undefined,403)
    for(const [{page},url] of [[a,first],[b,second]]){
        await page.goto(url+'/admin?tab=page-T02&locale=en')
        const combo=name=>page.getByRole('combobox',{name,exact:true})
        await combo('Connection').click()
        await page.locator('.ant-select-item-option[title="Default connection"]').click()
        await combo('Table').click()
        await page.locator('.ant-select-item-option[title="external_links · links"]').click()
        await page.getByText('blog_articles (id)',{exact:true}).waitFor()
        await combo('Table').click()
        await page.locator('.ant-select-item-option[title="blog_articles · blog"]').click()
        const field=page.getByRole('textbox',{name:'Column',exact:true})
        await page.getByText('revision',{exact:true}).first().waitFor()
        await field.fill('REVIS')
        assert.equal(await page.locator('table').first().locator('tr.ant-table-row').count(),1)
        assert.ok(!(await page.locator('body').innerText()).includes('private-contents'))
        await page.getByRole('link',{name:'Open generator'}).click()
        const panel=page.locator('.resource-generator')
        assert.equal(await panel.getByLabel('Model',{exact:true}).inputValue(),'Article')
        assert.equal(await panel.getByLabel('Module',{exact:true}).inputValue(),'Blog')
        assert.equal(await panel.locator('pre').count(),0)
    }
    assert.deepEqual(errors,[])
}finally{await browser.close()}
