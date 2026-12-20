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
export const header = {'X-CSRF-TOKEN': (await login.json()).data.csrf_token as string}
export const client = createClient<paths>({baseUrl, headers: {
    Accept: 'application/json', Cookie: login.headers.getSetCookie().map(c => c.split(';')[0]).join('; '),
}})
