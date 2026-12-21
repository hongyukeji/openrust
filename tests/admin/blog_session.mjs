// 共享两个隔离站点的实际登录与请求断言，账号在各自的浏览器上下文中独立。
import assert from 'node:assert/strict'

export async function signIn(browser,errors,site,email,width){
    const api=site+'/api/admin/v1/'
    const ctx=await browser.newContext({locale:'en-US',viewport:{width,height:850}})
    const token=(await (await ctx.request.get(api+'session')).json()).data.csrf_token
    const response=await ctx.request.post(api+'login',{headers:{'X-CSRF-TOKEN':token},data:{email,password:'admin-session-fixture'}})
    assert.equal(response.status(),200)
    const headers={'X-CSRF-TOKEN':(await response.json()).data.csrf_token}
    const page=await ctx.newPage()
    page.on('pageerror',e=>errors.push(e.message))
    page.setDefaultTimeout(12000)
    async function send(method,path,data,status){
        const r=await ctx.request.fetch(api+path,{method,headers,data})
        assert.equal(r.status(),status,method+' '+path+' '+(r.status()===status?'':(await r.text()).slice(0,220)))
        if(status===200||status===201||status===202)return await r.json()
    }
    return {page,send}
}
