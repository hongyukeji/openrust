// 在本地隔离站点，连同会话一起使用 Artisan 导出的契约。Node 没有浏览器的 Cookie 容器。
import createClient from 'openapi-fetch'
import type { paths } from './schema.js'

const baseUrl = 'http://localhost:' + '18754' + '/api/admin/v1'
const connect = (response?: Response) => createClient<paths>({baseUrl, headers: {
    Accept: 'application/json',
    Cookie: response?.headers.getSetCookie().map(c => c.split(';')[0]).join('; ') ?? '',
}})
const guest = await connect().GET('/session')
const state = guest.data?.data
if (!state || state.authenticated || state.allowed || state.login ||
    !state.login_methods.includes('password')) throw Error('当前站点未开放后台密码登录')
const login = await connect(guest.response).POST('/login', {
    params: {header: {'X-CSRF-TOKEN': state.csrf_token}},
    body: {email: 'admin@example.test', password: 'admin-session-fixture'},
})
if (!login.data?.data.allowed || !login.data.data.authenticated) throw Error('登录失败')
export const header = {'X-CSRF-TOKEN': login.data.data.csrf_token}
export const client = connect(login.response)
const me = await client.GET('/me')
if (!me.data?.data.id || me.data.data.abilities.length === 0) throw Error('授权清单缺失')
