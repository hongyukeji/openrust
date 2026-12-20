// 仅对已注入写入约束的隔离数据库执行。
import {signIn} from './blog_session.mjs'
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.ADMIN_PLAYWRIGHT_MODULE||'playwright')
const [,,origin,replica]=process.argv
assert.equal(new URL(origin).hostname,'127.0.0.1')
assert.equal(new URL(replica).hostname,'127.0.0.1')

const browser=await chromium.launch()
const errors=[]
try {
    const {send}=await signIn(browser,errors,origin,'admin@example.test',1280)
    const other=await signIn(browser,errors,replica,'admin@example.test',390)
    const before=(await other.send('GET','blog-articles/1',undefined,200)).data
    await send('POST','blog-tags/1/actions/merge',{target_id:2,target_revision:1,versions:{1:1}},409)
    assert.deepEqual((await other.send('GET','blog-articles/1',undefined,200)).data,before)
    assert.deepEqual(errors,[])
    console.log('Injected pivot write failure and independent reader rollback PASS')
}finally{await browser.close()}
