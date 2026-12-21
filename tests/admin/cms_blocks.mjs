// 实际编辑抽屉的拖拽、键盘和并发写入。只连接测试内核的回环地址。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const site = 'http://localhost:' + Number(process.argv[2])
const id = Number(process.argv[3])
const resource = 'cms-entries/' + id
const browser = await chromium.launch()
try {
    const errors = []
    const {page, send} = await signIn(browser, errors, site, 'admin@example.test', 1440)
    const read = async () => (await send('GET',resource,undefined,200)).data
    const original = await read()
    const preview=async (width,expected)=>{
        const data=await send('GET',resource+'?blocks=1',undefined,200)
        const path=data.blocks.find(b=>b.body?.startsWith('/api/admin/v1/cms-preview/')).body
        const preview=await page.context().newPage()
        await preview.setViewportSize({width,height:844})
        const response=await preview.goto(site+path)
        assert.equal(response.status(),200)
        assert.match(response.headers()['cache-control'],/no-store/)
        assert.equal(response.headers()['x-robots-tag'],'noindex, nofollow')
        assert.deepEqual(await preview.locator('main > p, main > h2').allTextContents(),expected)
        assert.equal(await preview.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),true)
        await preview.close()
        const visitor=await browser.newPage()
        const guest=await visitor.request.get(site+path,{headers:{Accept:'application/json'}})
        assert.equal(guest.status(),401)
        const published=await visitor.goto(site+'/cms/pages/editor')
        assert.equal(published.status(),404)
        assert.equal((await visitor.locator('body').innerText()).includes('Highlights'),false)
        await visitor.close()
        console.log('Private draft preview and guest denial',width,'PASS')
    }
    await preview(1440,['First','Second'])
    const ids = row => row.page_blocks.map(child=>child.id)
    const table = page.locator('[data-child=page_blocks]')
    const handles = table.locator('.child-handle')
    const open = async (first) => {
        const response=await page.goto(site+'/admin/cms-entries?locale=en&edit='+id)
        assert.equal(response.status(),200)
        await handles.first().waitFor()
        assert.equal(await handles.count(),2)
        assert.equal(await page.locator('#page_blocks_0_block_input').inputValue(),first)
        await table.evaluate(el=>el.scrollIntoView({block:'center',behavior:'instant'}))
    }
    const save = async (status) => {
        const [reply] = await Promise.all([
            page.waitForResponse(r=>r.url().endsWith('/'+resource)&&r.request().method()==='PATCH'),
            page.locator('.editor-actions button[type=submit]').click()
        ])
        assert.equal(reply.status(),status)
        if(status===200) await page.waitForURL(url=>!url.href.includes('edit='))
    }
    await open('First')
    await handles.first().hover()
    const [from,to]=await Promise.all((await handles.all()).map(h=>h.boundingBox()))
    const x=from.x+from.width/2
    await page.mouse.down()
    await page.mouse.move(x,from.y+from.height+8,{steps:4})
    await page.waitForSelector('[data-child=page_blocks] [aria-pressed=true]')
    await page.mouse.move(x,to.y+to.height,{steps:12})
    await page.mouse.up()
    await page.waitForFunction(()=>document.querySelector('#page_blocks_0_block_input')?.value==='Second')
    await save(200)
    await preview(390,['Second','First'])
    const dragged=await read()
    assert.deepEqual(ids(dragged),ids(original).reverse())
    await open('Second')
    async function keyboard(){
        await handles.first().press('Space')
        await page.waitForFunction(()=>{
            const el=document.querySelector('[data-child=page_blocks] .child-row:has(.child-handle[aria-pressed=true])')
            return el?.style.transform && !el.getAnimations().length
        })
        await page.keyboard.press('ArrowDown')
        await page.waitForFunction(()=>{
            const [a,b]=document.querySelectorAll('[data-child=page_blocks] .child-row')
            return a.getBoundingClientRect().top>b.getBoundingClientRect().top
        })
        await page.keyboard.press('Space')
        await page.waitForFunction(()=>document.querySelector('#page_blocks_0_block_input')?.value==='First')
    }
    await keyboard()
    page.once('dialog',dialog=>dialog.accept())
    await page.locator('.editor-actions button').last().click()
    await page.waitForURL(url=>!url.href.includes('edit='))
    assert.deepEqual(await read(),dragged)
    await open('Second')
    await keyboard()
    await save(200)
    assert.deepEqual(ids(await read()),ids(original))
    await page.setViewportSize({width:390,height:844})
    await open('First')
    await table.getByRole('button',{name:'Move down'}).first().click()
    const current=await read()
    await send('PATCH',resource,{versions:{[id]:current.revision},title:'Parallel'},200)
    await save(409)
    const after=await read()
    assert.equal(after.title,'Parallel')
    assert.deepEqual(ids(after),ids(original))
    assert.deepEqual(errors,[])
    console.log('CMS blocks: pointer, cancel, keyboard, stable IDs, narrow edit and conflict PASS')
} finally {
    await browser.close()
}
