import assert from 'node:assert/strict'
import http from 'node:http'
const base=process.argv[2]
assert.equal(new URL(base).hostname,'127.0.0.1')
const urls=async path=>{
    const r=await fetch(base+'/blog/sitemap.xml'+path)
    assert.equal(r.status,200)
    return [...(await r.text()).matchAll(/<loc>([^<]+)<\/loc>/g)].map(m=>m[1])
}
assert.deepEqual(await urls(''),[1,2].map(n=>base+'/blog/sitemap.xml?page='+n))
const pages=await Promise.all([urls('?page=1'),urls('?page=2')])
assert.deepEqual(pages.flat(),Array.from({length:1001},(_,i)=>base+'/blog/'+(i+1)))
const feed=await (await fetch(base+'/blog/feed.xml')).text()
assert.equal(feed.match(/<item>/g).length,20)
assert(feed.includes('<title>Article 1001</title>'))
assert(!feed.includes('<title>Article 981</title>'))
const page=await new Promise((resolve,reject)=>{
    http.get(base+'/blog/1',{headers:{Host:'different.test'}},res=>{
        let body=''
        res.on('data',chunk=>body+=chunk)
        res.on('end',()=>resolve(body))
    }).on('error',reject)
})
assert(page.includes(base+'/blog/1'))
assert(!page.includes('different.test'))
console.log('Sitemap 1000+1 entries, latest 20 posts, configured host PASS')
