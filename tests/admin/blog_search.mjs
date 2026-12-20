// 两个 HTTP 进程分别关闭和启用公开 API，网页均直接输出 HTML。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,replica]=process.argv
for(const base of [origin,replica])assert.equal(new URL(base).hostname,'127.0.0.1')
const browser=await chromium.launch()
try{
    const page=await browser.newPage({viewport:{width:390,height:844},javaScriptEnabled:false})
    page.setDefaultTimeout(8000)
    const api='/api/v1/articles'
    const term='中文 & 100%_!'
    assert.equal((await page.request.get(origin+api+'?search=abc')).status(),404)
    const list=async(q,n=1)=>{
        const response=await page.request.get(replica+api+'?'+new URLSearchParams({search:q,page:String(n)}))
        assert.equal(response.status(),200,JSON.stringify(q))
        assert.match(response.headers()['cache-control'],/no-store/)
        const json=await response.json()
        assert(!JSON.stringify(json).includes('草稿正文'))
        for(const row of json.data){
            assert(!('content' in row))
            assert.notEqual(row.id,23)
        }
        return json
    }
    for(const [q,total] of [['草稿正文',0],['仅摘要',1],['标题检索',1],['其他正文',1],['%',21],['_',21],['!',21],['   ',22],['',22],['100%X!',0]]){
        assert.equal((await list(q)).meta.total,total,q)
    }
    const first=await list(term), second=await list(term,2)
    assert.equal(first.meta.total,21)
    assert.equal(first.data.length,20)
    assert.equal(second.data.length,1)
    assert.equal(new Set([...first.data,...second.data].map(row=>row.id)).size,21)
    for(const query of ['search[]=x','search='+'a'.repeat(101),'search=%00','search=a%00b']){
        for(const path of [api,'/blog'])assert.equal((await page.request.get(replica+path+'?'+query)).status(),422,query)
    }
    await page.goto(origin+'/blog')
    await page.getByRole('searchbox').fill(term)
    await page.getByRole('search').getByRole('button').click()
    await page.waitForURL(url=>url.searchParams.get('search')===term)
    assert.equal(await page.locator('article').count(),20)
    await page.locator('a[rel=next]').click()
    await page.waitForURL(url=>url.searchParams.get('page')==='2')
    assert.equal(new URL(page.url()).searchParams.get('search'),term)
    assert.equal(await page.getByRole('searchbox').inputValue(),term)
    assert.equal(await page.locator('article').count(),1)
    await page.locator('a[rel=prev]').click()
    await page.waitForURL(url=>url.searchParams.get('page')==='1')
    assert.equal(await page.locator('article').count(),20)
    const special='"><em>空</em>'
    await page.goto(replica+'/blog?'+new URLSearchParams({search:special}))
    assert.equal(await page.getByRole('searchbox').inputValue(),special)
    assert.equal(await page.locator('article,em').count(),0)
    assert((await page.locator('main p').textContent()).trim())
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    console.log('Published-only search, Chinese, literal wildcards and mobile pagination PASS')
}finally{await browser.close()}
