// 仅连接本地隔离站点，用 Artisan 导出的契约完成编辑，不读取界面 Schema。
import createClient from 'openapi-fetch'
import type { paths } from './schema.js'

const baseUrl = 'http://localhost:' + '18754' + '/api/admin/v1'
const guest = await fetch(baseUrl + '/session')
const session = await guest.json()
const login = await fetch(baseUrl + '/login', {
    method: 'POST',
    headers: {
        'Content-Type': 'application/json', Accept: 'application/json',
        Cookie: guest.headers.getSetCookie().map(c => c.split(';')[0]).join('; '),
        'X-CSRF-TOKEN': session.data.csrf_token,
    },
    body: JSON.stringify({email: 'admin@example.test', password: 'admin-session-fixture'}),
})
if (!login.ok) throw Error('登录失败')
const header = {'X-CSRF-TOKEN': (await login.json()).data.csrf_token as string}
const client = createClient<paths>({baseUrl, headers: {
    Accept: 'application/json', Cookie: login.headers.getSetCookie().map(c => c.split(';')[0]).join('; '),
}})
const result = await client.POST('/blog-articles', {params:{header}, body:{
    title:'Typed client', content:'Draft', references:[{title:'Guide',kind:'book'}],
}})
if (!result.data) throw Error('创建失败')
const path = {record:result.data.data.id}
const params = {header,path}
const detail = await client.GET('/blog-articles/{record}',{params:{path}})
const reference = detail.data?.data.references?.[0]
if (!reference?.id || reference.title!=='Guide') throw Error('读取子项失败')
const updated = await client.PATCH('/blog-articles/{record}',{params,body:{
    versions:{[path.record]:1}, references:[{id:reference.id,title:'Manual',kind:'book'}],
}})
if (!updated.response.ok) throw Error('更新失败')
const saved = await client.GET('/blog-articles/{record}',{params:{path}})
if (saved.data?.data.references?.[0].title!=='Manual' || saved.data.data.revision!==2) throw Error('读取更新失败')
const deleted = await client.DELETE('/blog-articles/{record}',{params,body:{versions:{[path.record]:2}}})
if (!deleted.response.ok) throw Error('删除失败')
console.log('Admin typed relation client PASS')
