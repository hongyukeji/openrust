// 从浏览器解析服务端输出，同时验证两个副本使用配置的域名和同一发布范围。
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {signIn} from './blog_session.mjs'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,replica]=process.argv
for(const site of [origin,replica])assert.equal(new URL(site).hostname,'127.0.0.1')
const browser=await chromium.launch()
const errors=[]
try{
    const {send}=await signIn(browser,errors,origin,'admin@example.test',390)
    const role=(await send('POST','roles',{name:'Reviewer',abilities:['admin.access','blog.review.view_any','blog.review.publish','blog.review.withdraw']},201)).data.id
    await send('PUT','roles/'+role+'/users/2',{},204)
    const editor=await signIn(browser,errors,replica,'m2@example.test',1280)
    const guest=await browser.newPage({javaScriptEnabled:false})
    async function get(site,path,status=200){
        const r=await guest.request.get(site+'/blog/'+path,{maxRedirects:0})
        assert.equal(r.status(),status,path+' '+(await r.text()).slice(0,150))
        if(status===200||status===301)assert.match(r.headers()['cache-control'],/no-store/)
        return r
    }
    async function xml(site,path){
        const response=await get(site,path)
        assert.match(response.headers()['content-type'],path==='feed.xml'?/^application\/rss\+xml/:/^application\/xml/)
        const data=await guest.evaluate(text=>{
            const doc=new DOMParser().parseFromString(text,'application/xml')
            if(doc.querySelector('parsererror'))throw Error(doc.documentElement.textContent.slice(0,160))
            const all=selector=>Array.from(doc.querySelectorAll(selector),e=>e.textContent)
            return {urls:all('loc'),titles:all('item title'),links:all('item link'),dates:all('pubDate'),modified:all('lastmod'),summaries:all('item description')}
        },await response.text())
        return data
    }
    const title='Notes & </script><script>bad()</script>'
    const summary='Testing <img src=x> & news'
    async function publish(id,title,summary){
        const created=await send('POST','blog-articles',{title,summary,content:'Content '+id},201)
        assert.equal(Number(created.data.id),id)
        await send('POST','blog-articles/'+id+'/actions/submit',{versions:{[id]:1}},200)
        const entry=(await editor.send('GET','blog-reviews',undefined,200)).data.find(e=>Number(e.article_id)===id)
        assert(entry)
        const base='blog-reviews/'+entry.id+'/actions/'
        await editor.send('POST',base+'publish',{versions:{[entry.id]:entry.review_version}},200)
        return ()=>editor.send('POST',base+'withdraw',{versions:{[entry.id]:entry.review_version+1}},200)
    }
    await get(origin,'old-notes',404)
    await get(replica,'001',404)
    assert.deepEqual((await xml(origin,'feed.xml')).links,[])
    const withdraw=await publish(1,title,summary)
    await guest.goto(origin+'/blog/1')
    assert.equal(await guest.locator('link[hreflang]').count(),0)
    await publish(2,'另一种语言','摘要')
    await send('PATCH','blog-articles/1',{title:'Private draft',versions:{1:2}},200)
    for(const site of [origin,replica]){
        const target=site+'/blog/'
        const old=await get(site,'old-notes?redirect=https://example.test/',301)
        assert.equal(old.headers().location,target+'1')
        assert.equal((await guest.goto(site+'/blog/1?locale=en&page=1')).status(),200)
        assert.equal(await guest.locator('link[rel=canonical]').getAttribute('href'),target+'1')
        assert.equal(await guest.locator('link[type="application/rss+xml"]').getAttribute('href'),target+'feed.xml')
        assert.equal(await guest.locator('meta[name=description]').getAttribute('content'),summary)
        assert.equal(await guest.locator('script:not([type="application/ld+json"])').count(),0)
        const data=JSON.parse(await guest.locator('script[type="application/ld+json"]').textContent())
        assert.equal(data['@type'],'BlogPosting')
        assert.equal(data.url,target+'1')
        assert.equal(data.headline,title)
        assert(Number.isFinite(Date.parse(data.datePublished)))
        for(const id of [1,2]){
            await guest.goto(site+'/blog/'+id)
            assert.equal(await guest.locator('link[hreflang]').count(),2)
            assert.equal(await guest.locator('link[hreflang=en]').getAttribute('href'),target+'1')
            assert.equal(await guest.locator('link[hreflang=zh-Hans]').getAttribute('href'),target+'2')
        }
        const index=await xml(site,'sitemap.xml')
        assert.deepEqual(index.urls,[target+'1',target+'2'])
        assert.equal(index.modified.length,2)
        await get(site,'sitemap.xml?page=0',422)
        await get(site,'sitemap.xml?page=2',404)
        const feed=await xml(site,'feed.xml')
        assert.deepEqual(feed.titles,['另一种语言',title])
        assert.deepEqual(feed.links,[target+'2',target+'1'])
        assert.equal(feed.summaries[1],'Testing &lt;img src=x&gt; &amp; news')
        assert.equal(feed.dates.length,2)
        assert(feed.dates.every(d=>Number.isFinite(Date.parse(d))))
    }
    await withdraw()
    for(const site of [origin,replica]){
        const target=site+'/blog/'
        await get(site,'1',404)
        await get(site,'old-notes',404)
        assert.deepEqual((await xml(site,'sitemap.xml')).urls,[target+'2'])
        assert.deepEqual((await xml(site,'feed.xml')).links,[target+'2'])
        await guest.goto(site+'/blog/2')
        assert.equal(await guest.locator('link[hreflang]').count(),0)
    }
    assert.deepEqual(errors,[])
    console.log('Canonical, aliases, schema, published translations, feed, sitemap and withdrawal PASS')
}finally{await browser.close()}