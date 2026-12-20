import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,bridge]=process.argv
assert.equal(new URL(origin).hostname,'localhost')
assert.equal(new URL(bridge).hostname,'127.0.0.1')
async function change(action){
    const response=await fetch(bridge+'/'+action,{method:'POST',signal:AbortSignal.timeout(15000)})
    assert.equal(response.status,200)
    return response.json()
}
const browser=await chromium.launch()
try{
    const page=await browser.newPage({isMobile:true,hasTouch:true,viewport:{width:390,height:844}})
    await page.goto(origin+'/up')
    const {token,id}=await change('issue')
    const query=method=>page.evaluate(async ([token,method])=>{
        const response=await fetch('/api/admin/token/v1/blog-articles',{method,credentials:'omit',headers:{
            Authorization:token,Accept:'application/json'
        }})
        return [response.status,response.ok?(await response.json()).data.map(row=>row.id):[]]
    },[token,method])
    assert.deepEqual(await query('GET'),[200,[id]])
    assert.deepEqual(await query('POST'),[403,[]])
    await change('revoke')
    assert.deepEqual(await query('GET'),[200,[id]])
    await change('delete')
    assert.deepEqual(await query('GET'),[401,[]])
}finally{
    await browser.close()
}
