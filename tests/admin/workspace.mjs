// admin_links 负责隔离站点和授权，使用浏览器实际登录验证页面间的状态。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'

const {chromium} = createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE || 'playwright')
const origin=process.argv[2]
assert.equal(new URL(origin).hostname,'127.0.0.1')
const browser=await chromium.launch()
try {
    const page=await browser.newPage({locale:'en-US',viewport:{width:1440,height:900}})
    page.setDefaultTimeout(7000)
    const errors=[]
    page.on('pageerror',e=>errors.push(e.message))
    await page.goto(origin+'/admin?locale=en&tab=preferences')
    await page.locator('[autocomplete=username]').fill('admin@example.test')
    await page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    await page.keyboard.press('Enter')
    const prefs=page.locator('form:has(.personal-layout)')
    await prefs.waitFor()
    for(const [choice,side,top] of [['Mixed',true,true],['Top menu',false,true],['Sidebar',true,false]]) {
        await prefs.getByText(choice,{exact:true}).click()
        await page.reload()
        await prefs.waitFor()
        await page.locator('.rail:visible').waitFor({state:side?'visible':'hidden'})
        await page.locator('header .ant-menu-horizontal:visible').waitFor({state:top?'visible':'hidden'})
        assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    }
    await prefs.getByText('Dark mode',{exact:true}).click()
    await page.locator('.ant-app.dark').waitFor()
    const search=page.locator('input[aria-label="Find a page"]')
    const results=page.locator('.search-results')
    const tabs=page.locator('.page-tabs')
    async function find(query) {
        await page.keyboard.press('Control+k')
        await search.fill(query)
        await results.locator('.highlight').waitFor()
    }
    async function open(resource) {
        await search.press('Enter')
        await page.waitForURL('**/admin/'+resource+'?**')
        await results.waitFor({state:'hidden'})
        const title=await page.locator('main.page-body').getAttribute('aria-label')
        await page.locator('header .ant-breadcrumb').getByText(title,{exact:true}).last().waitFor()
        return title
    }
    await find('blog-')
    const href=()=>results.locator('.highlight a').getAttribute('href')
    const first=await href()
    await search.press('ArrowDown')
    assert.notEqual(await href(),first)
    await search.press('ArrowUp')
    assert.equal(await href(),first)
    await search.fill('blog-articles')
    await results.locator('.highlight button').click()
    await results.locator('.highlight [aria-pressed=true]').waitFor()
    const articles=await open('blog-articles')
    const grid=page.locator('.resource-grid')
    await grid.waitFor()
    await page.waitForLoadState('networkidle')
    await find('forum-topics')
    const topics=await open('forum-topics')
    await grid.waitFor()
    await find('forum-boards')
    const boards=await open('forum-boards')
    await grid.waitFor()
    const tab=name=>tabs.getByRole('tab',{name,exact:true})
    async function action(name) {
        await tabs.locator('button:has(.anticon-more)').click()
        await page.getByText(name,{exact:true}).last().click()
    }
    await action('Pin tab')
    await tab(articles).click()
    await action('Close tabs to the right')
    await tab(topics).waitFor({state:'detached'})
    const pinned=tabs.getByRole('tab').filter({hasText:boards})
    await pinned.locator('.anticon-pushpin').waitFor()
    assert.equal(await pinned.locator('button').count(),0)
    await page.reload()
    await grid.waitFor()
    await find('')
    const section=label=>results.locator('section').filter({hasText:label})
    await section('Favorites').getByText(articles,{exact:false}).first().waitFor()
    await section('Recently visited').getByText(topics,{exact:false}).first().waitFor()
    await section('Favorites').locator('button').click()
    await section('Favorites').waitFor({state:'detached'})
    await results.getByText('Clear history',{exact:true}).click()
    await section('Recently visited').waitFor({state:'detached'})
    await search.press('Escape')
    await results.waitFor({state:'hidden'})
    console.log('三种布局、暗色、菜单搜索、面包屑、关闭右侧、固定、收藏和最近访问通过')
    await find('forum-topics')
    await open('forum-topics')
    await grid.waitFor()
    await page.waitForLoadState('networkidle')
    // 点击列表刷新后同时等待字段定义和记录，先结束记录请求不应提前隐藏进度条。
    const schema=url=>url.pathname==='/api/admin/v1/schemas/forum-topics'
    const rows=url=>url.pathname==='/api/admin/v1/forum-topics'
    async function hold(url) {
        const {promise,resolve}=Promise.withResolvers()
        await page.route(url,async route=>{
            const action=await promise
            if(action==='abort')await route.abort()
            else await route.continue()
        })
        return resolve
    }
    const fields=await hold(schema)
    const records=await hold(rows)
    await grid.locator('.anticon-reload').first().click()
    const progress=page.locator('progress.page-progress')
    await progress.waitFor()
    assert.equal(await progress.getAttribute('aria-label'),topics)
    assert.equal(await progress.getAttribute('value'),null)
    const response=page.waitForResponse(r=>rows(new URL(r.url())))
    records('continue')
    assert.equal((await response).status(),200)
    await grid.locator('.ant-spin-spinning').waitFor({state:'hidden'})
    assert(await progress.isVisible())
    fields('abort')
    const retry=page.locator('.ant-alert').getByRole('button',{name:'Retry',exact:true})
    await retry.waitFor()
    await progress.waitFor({state:'detached'})
    await page.unroute(schema)
    await page.unroute(rows)
    await retry.click()
    await grid.waitFor()
    await progress.waitFor({state:'detached'})
    console.log('并发请求、失败及重试时页面加载指示通过')
    await darkPages(page)
    assert.deepEqual(errors,[])
} finally {
    await browser.close()
}

// 以授权菜单为准，新模块加入后也要经过窄屏与桌面暗色检查。
async function darkPages(page) {
    const failures=[]
    page.on('response',r=>{if(r.status()>=400) failures.push([r.status(),r.url()])})
    const rail=page.locator('.rail')
    const groups=rail.locator('.ant-menu-submenu-title')
    await groups.first().waitFor()
    for(const group of await groups.all()) {
        if(await group.getAttribute('aria-expanded')!=='true') await group.click()
    }
    const links=await rail.locator('.ant-menu-item a').evaluateAll(nodes=>nodes.map(a=>[a.getAttribute('href'),a.textContent]))
    assert.equal(new Set(links.map(([url])=>url)).size,links.length)
    assert(links.length>=40)
    for(const name of ['blog-articles','forum-topics','settings','roles']) assert(links.some(([url])=>url.split('?')[0]==='/admin/'+name))
    for(const width of [1440,390]) {
        await page.setViewportSize({width,height:900})
        for(const [href,label] of links) {
            assert(href.startsWith('/admin'))
            const response=await page.goto(origin+href,{waitUntil:'networkidle'})
            assert.equal(response.status(),200,href)
            const main=page.locator('.ant-app.dark main.page-body')
            await main.waitFor()
            assert.equal(await main.getAttribute('aria-label'),label,href)
            assert((await main.innerText()).trim(),href)
            assert.equal(await main.locator('.ant-skeleton:visible,.ant-spin-spinning:visible,.ant-alert-error,.ant-result-error,.ant-result-403').count(),0,href)
            assert(await main.evaluate(node=>getComputedStyle(node).colorScheme==='dark'&&document.documentElement.scrollWidth<=innerWidth),href)
            assert.deepEqual(failures,[])
        }
        console.log(width,links.length,'个暗色菜单页面标题、正文、请求和视口通过')
    }
}
