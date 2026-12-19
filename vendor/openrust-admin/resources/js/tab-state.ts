type Page = {url:string; scroll:number; grid?:boolean}
type Pages = Map<string,Page>

// 只保存资源列表的导航参数。路径、语言和权限均由当前应用提供。
function listQuery(raw:string) {
    const safe = new URLSearchParams()
    for (const [key,value] of new URLSearchParams(raw)) {
        if (/^(page|per_page|sort|search|trash|(filter|min|max)\[[a-zA-Z0-9_]+\])$/.test(key)) safe.set(key,value)
    }
    return safe
}

export function persistPages(storage:string, pages:Pages) {
    try {
        const entries = []
        for (const [key,page] of pages) {
            if (!page.grid) continue
            const query = listQuery(new URL(page.url,location.origin).search).toString()
            if (query.length<=8192) entries.push({key,query,scroll:page.scroll})
        }
        if (entries.length) sessionStorage.setItem(storage,JSON.stringify(entries))
        else sessionStorage.removeItem(storage)
    } catch { /* 禁用浏览器存储时仍保留当前页面内的切换。 */ }
}

export function restorePages(storage:string, pages:Pages, allowed:Set<string>, current:string, link:(key:string)=>string) {
    try {
        const saved:unknown = JSON.parse(sessionStorage.getItem(storage)??'[]')
        if (!Array.isArray(saved)) return
        for (const item of saved) {
            if (!item || typeof item.key!=='string' || !allowed.has(item.key) || item.key===current ||
                typeof item.query!=='string' || item.query.length>8192) continue
            const url = new URL(link(item.key),location.origin)
            listQuery(item.query).forEach((value,key)=>url.searchParams.set(key,value))
            const scroll = Number.isFinite(item.scroll) && item.scroll>=0 ? item.scroll : 0
            pages.set(item.key,{url:url.pathname+url.search,scroll,grid:true})
        }
    } catch { /* 忽略损坏的标签状态。 */ }
}
