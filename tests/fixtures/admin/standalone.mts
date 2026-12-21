// 独立页面消费由 admin:openapi 生成的类型。浏览器自行维护同源 Cookie。
import createClient from 'openapi-fetch'
import type {paths} from './schema.js'

const client = createClient<paths>({baseUrl:'/api/admin/v1',headers:{Accept:'application/json'}})
const login = document.querySelector<HTMLFormElement>('#login')!
const editor = document.querySelector<HTMLFormElement>('#editor')!
const section = document.querySelector('select')!
const status = document.querySelector('output')!
const header = {'X-CSRF-TOKEN':''}

function signedOut(message: string) {
    editor.hidden = true
    editor.reset()
    section.replaceChildren()
    login.hidden = false
    status.value = message
}

async function refresh() {
    const session = (await client.GET('/session')).data?.data
    if (!session) throw Error('会话不可用')
    header['X-CSRF-TOKEN'] = session.csrf_token
    if (!session.authenticated) {
        if (session.login || !session.login_methods.includes('password')) throw Error('此站点由宿主负责登录')
        return signedOut('请登录')
    }
    if (!session.allowed) return signedOut('无管理权限')
    const [me, menu] = await Promise.all([client.GET('/me'), client.GET('/menus')])
    if (!me.data || !menu.data) return signedOut('访问权限已变更')
    section.replaceChildren()
    for (const item of menu.data.data) {
        const permission = item.resource === 'blog-articles' ? 'blog.article.create'
            : item.resource === 'forum-topics' ? 'forum.topic.create' : undefined
        if (permission && me.data.data.abilities.includes(permission))
            section.add(new Option(item.label, item.resource))
    }
    login.hidden = true
    editor.hidden = false
    editor.querySelector('button')!.disabled = !section.length
    status.value = section.length ? '可以开始编辑' : '没有可写栏目'
}

login.onsubmit = async event => {
    event.preventDefault()
    const fields = new FormData(login)
    const result = await client.POST('/login', {params:{header}, body:{
        email: String(fields.get('email')), password: String(fields.get('password')),
    }})
    login.reset()
    if (!result.data?.data.allowed) return signedOut('登录未获授权')
    await refresh()
}

editor.onsubmit = async event => {
    event.preventDefault()
    const resource = section.value
    if (editor.inert || (resource !== 'blog-articles' && resource !== 'forum-topics')) return
    editor.inert = true
    try {
        await save(resource)
    } finally {
        editor.inert = false
    }
}

async function save(resource: 'blog-articles' | 'forum-topics') {
    const fields = new FormData(editor)
    const body = {title:String(fields.get('title')),content:String(fields.get('content'))}
    const params = {header}
    const result = resource === 'blog-articles'
        ? await client.POST('/blog-articles', {params,body})
        : await client.POST('/forum-topics', {params,body:{...body,kind:'discussion'}})
    if (result.response.status === 403 || result.response.status === 401) return signedOut('访问权限已变更')
    if (!result.data) {
        status.value = result.error?.errors?.title?.[0] ?? '保存失败'
        return
    }
    const record = result.data.data.id
    const path = {record}
    const detail = resource === 'blog-articles'
        ? await client.GET('/blog-articles/{record}', {params:{path}})
        : await client.GET('/forum-topics/{record}', {params:{path}})
    if (!detail.data || detail.data.data.content !== body.content) throw Error('保存结果无法确认')
    status.value = '已保存 ' + detail.data.data.title
}

document.querySelector('#logout')!.addEventListener('click', async () => {
    const result = await client.POST('/logout',{params:{header}})
    if (!result.response.ok) throw Error('退出失败')
    await refresh()
})
await refresh()
