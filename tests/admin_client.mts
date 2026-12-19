// 在隔离目录内使用文章预览服务导出的 schema.d.ts 运行。
import createClient from 'openapi-fetch'
import type { paths } from './schema.js'

const baseUrl = 'http://localhost:18753/service/admin/v1'
async function login(name: string) {
    const guest = await fetch(`${baseUrl}/session`)
    const session = await guest.json()
    const response = await fetch(`${baseUrl}/login`, {
        method: 'POST',
        headers: {
            'Content-Type': 'application/json', Accept: 'application/json',
            Cookie: guest.headers.getSetCookie().map(c => c.split(';')[0]).join('; '),
            'X-CSRF-TOKEN': session.data.csrf_token,
        },
        body: JSON.stringify({email: `${name}@example.test`, password: 'admin-session-fixture'}),
    })
    if (!response.ok) throw Error(`登录失败 ${response.status}`)
    const header = {'X-CSRF-TOKEN': (await response.json()).data.csrf_token as string}
    const client = createClient<paths>({baseUrl, headers: {
        Accept: 'application/json', Cookie: response.headers.getSetCookie().map(c => c.split(';')[0]).join('; '),
    }})
    return {client, header}
}

const author = await login('author')
const editor = await login('editor')
const {data} = await author.client.POST('/articles', {
    params: {header: author.header}, body: {title: '客户端草稿', content: '客户端正文'},
})
if (!data) throw Error('创建失败')
const path = {record: data.data.id}
const params = {path, header: author.header}
try {
    const list = await author.client.GET('/articles', {params: {query: {
        search: '客户端草稿', 'filter[status]': 'draft', sort: '-title', per_page: 1,
    }}})
    if (list.data?.meta.total !== 1 || list.data.data[0].id !== path.record) throw Error('查询失败')
    if (list.data.data[0].author !== 'author') throw Error('列表作者不一致')
    await author.client.PATCH('/articles/{record}', {params, body: {title: '审稿'}})
    const detail = await editor.client.GET('/articles/{record}', {params: {path}})
    if (detail.data?.data.author !== 'author') throw Error('详情作者不一致')
    if (detail.data?.data.title !== '审稿' || detail.data.data.content !== '客户端正文') throw Error('详情不一致')
    if ('blocks' in detail.data) throw Error('普通详情意外返回区块')
    const extended = await editor.client.GET('/articles/{record}', {params: {path, query: {blocks: 1}}})
    if (extended.data?.blocks?.length !== 0 || extended.data.data.id !== path.record) throw Error('默认详情区块异常')
    const denied = await author.client.POST('/articles/{record}/actions/publish', {params})
    if (denied.response.status !== 403) throw Error('作者权限异常')
    await editor.client.POST('/articles/{record}/actions/publish', {params: {path, header: editor.header}})
    const result = await author.client.GET('/articles/{record}', {params: {path}})
    if (result.data?.data.status !== 'published') throw Error('发布失败')
} finally {
    const removed = await author.client.DELETE('/articles/{record}', {params})
    if (!removed.response.ok) throw Error('删除失败')
}
const ids: number[] = []
try {
    for (const title of ['批量联调甲', '批量联调乙']) {
        const created = await author.client.POST('/articles', {
            params: {header: author.header}, body: {title, content: '批量发布'},
        })
        if (!created.data) throw Error('批量联调创建失败')
        ids.push(created.data.data.id)
    }
    const denied = await author.client.POST('/articles/bulk/publish', {
        params: {header: author.header}, body: {ids},
    })
    if (denied.response.status !== 403) throw Error('作者批量发布权限异常')
    const published = await editor.client.POST('/articles/bulk/publish', {
        params: {header: editor.header}, body: {ids},
    })
    if (published.data?.data.ids.join() !== ids.join()) throw Error('批量发布结果不一致')
    for (const record of ids) {
        const result = await author.client.GET('/articles/{record}', {params: {path: {record}}})
        if (result.data?.data.status !== 'published') throw Error('批量发布状态不一致')
    }
} finally {
    for (const record of ids) await author.client.DELETE('/articles/{record}', {
        params: {path: {record}, header: author.header},
    })
}
console.log('Admin TypeScript PASS')
