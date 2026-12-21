import assert from 'node:assert/strict'

export async function mark(who,site,path,kind,enabled='1',status=303){
    const token=(await (await who.page.request.get(site+'/api/admin/v1/session')).json()).data.csrf_token
    const response=await who.page.request.post(site+'/forum'+path+'/marks/'+kind,{form:{enabled,_token:token,user_id:'999'},headers:{Accept:'application/json'},maxRedirects:0})
    assert.equal(response.status(),status,(await response.text()).slice(0,140))
    if(status===303)assert.equal(new URL(response.headers().location,site).pathname,'/forum'+path)
}
export async function list(who,site,find,kind,expected){
    await find(who.page,site,'/marks/'+kind)
    assert.deepEqual(await who.page.locator('main li a').allTextContents(),expected)
}
export async function marks({writer,reader,guest,origin,replica,url,find,text}){
    await find(guest,origin,'/marks/bookmark',401)
    await find(reader.page,origin,'/marks/other',404)
    await find(reader.page,origin,'/marks/follow?before=-1',422)
    await mark(writer,origin,url,'bookmark','yes',422)
    await mark(writer,origin,url,'other','1',404)
    await mark(writer,replica,'/topics/3','follow','1',404)
    await Promise.all([origin,replica].map(site=>mark(writer,site,url,'bookmark')))
    await list(writer,origin,find,'bookmark',[text])
    await list(reader,replica,find,'bookmark',[])
    await mark(reader,origin,'/topics/1022','bookmark','1',404)
    for(let id=1001;id<=1021;id++)await mark(reader,origin,'/topics/'+id,'bookmark')
    await list(reader,replica,find,'bookmark',Array.from({length:20},(_,i)=>'Topic '+(21-i)))
    await reader.page.locator('main a[rel=next]').click()
    assert.deepEqual(await reader.page.locator('main li a').allTextContents(),['Topic 1'])
    await find(reader.page,replica,url)
    assert.equal(await guest.locator('a.direct').count(),0)
    assert.deepEqual(await reader.page.locator('a.direct').evaluateAll(links=>links.map(a=>a.pathname+a.search)),['/chat?to=4','/chat?to=4'])
    await find(writer.page,origin,url)
    assert.equal(await writer.page.locator('a.direct').count(),0)
    await writer.page.locator('form[action$="/marks/follow"] button[value="1"]').click()
    await writer.page.locator('form[action$="/marks/follow"] button[value="0"]').waitFor()
    await list(writer,replica,find,'follow',[text])
    await mark(writer,origin,url,'bookmark','0')
    await mark(writer,replica,url,'bookmark','0')
    await list(writer,replica,find,'bookmark',[])
    await list(writer,origin,find,'follow',[text])
    await mark(writer,origin,url,'follow','0')
    await list(writer,replica,find,'follow',[])
    await mark(writer,origin,url,'bookmark')
}
