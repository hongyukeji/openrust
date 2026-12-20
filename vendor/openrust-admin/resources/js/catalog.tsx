import manifest from '../pages.json'
import {language, text} from './languages'
import type {MenuItem} from './workspace'
import './catalog.css'

const local=(names:string[])=>names[language==='zh-Hans'?0:language==='zh-Hant'?1:2]
// 保留宿主自定义名称。只有清单原名才随界面语言切换。
const pages=manifest.flatMap(g=>g.sections.flatMap(s=>s.pages))
const titles=new Map(pages.flatMap(p=>p.keys.map(k=>[k,p.name] as const)))
export function derivedLabel(item:MenuItem,fallback?:string){
    const names=titles.get(item.resource)
    return names&&names[0]===item.label ? fallback??local(names) : item.label
}

const catalog=manifest.map(group=>({
    icon:group.icon,
    name:group.icon?local(group.name):text.home,
    sections:group.sections.map(section=>({
        name:local(section.name),
        pages:section.pages.map(page=>({key:`@page-${page.id}`,keys:page.keys})),
    })),
}))
export const pagePanels=Object.fromEntries(catalog.flatMap(g=>g.sections.flatMap(s=>s.pages.map(p=>[p.key,'']))))

// 目录只负责排序和分组。页面必须来自当前账号实际获准的菜单。
export function resolveCatalog(navigation:MenuItem[]){
    const visible=new Map(navigation.filter(m=>!m.personal).map(m=>[m.resource,m]))
    return catalog.flatMap(group=>{
        const sections=group.sections.flatMap(section=>{
            const pages=section.pages.flatMap(page=>{
                const item=page.keys.map(k=>visible.get(k)).find(Boolean)
                return item?[{key:page.key,item,group:group.name,section:section.name}]:[]
            })
            return pages.length?[{name:section.name,pages}]:[]
        })
        return sections.length?[{name:group.name,icon:group.icon,sections}]:[]
    })
}
