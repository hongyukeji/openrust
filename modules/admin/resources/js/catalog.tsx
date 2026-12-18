import {useState} from 'react'
import {Button, Drawer, Input, Card, Space, Table, Switch, Tag} from 'antd'
import {AppstoreOutlined, SearchOutlined} from '@ant-design/icons'
import manifest from '../pages.json'
import {language, text} from './languages'
import {Icon, type MenuItem} from './workspace'
import './catalog.css'

const tr=(cn:string,tw:string,en:string)=>language==='zh-Hans'?cn:language==='zh-Hant'?tw:en
const title=tr('全部菜单','全部選單','All menus')
const pending=tr('未接入','未接入','Not connected')
const available=tr('仅显示已接入','僅顯示已接入','Connected only')
const local=(names:string[])=>tr(names[0],names[1],names[2])
const catalog=manifest.map(group=>({icon:group.icon,name:group.icon?local(group.name):text.home,
    sections:group.sections.map(section=>({name:local(section.name),pages:section.pages.map(page=>({
        ...page,label:local(page.name),key:`@page-${page.id}`,
    }))}))}))
export const pagePanels=Object.fromEntries(catalog.flatMap(g=>g.sections.flatMap(s=>s.pages.map(p=>[p.key,'']))))

export function resolveCatalog(navigation:MenuItem[]){
    const visible=new Map(navigation.filter(m=>!m.personal).map(m=>[m.resource,m]))
    return catalog.map(g=>({...g,sections:g.sections.map(s=>({...s,pages:s.pages.map(p=>({...p,item:p.keys.map(k=>visible.get(k)).find(Boolean)}))}))}))
}
export type Catalog=ReturnType<typeof resolveCatalog>
export function useCatalog(){
    const [open,setOpen]=useState(()=>new URLSearchParams(location.search).get('menu')==='all')
    const [query,setQuery]=useState('')
    const [only,setOnly]=useState(false)
    const trigger=(compact:boolean)=><Button className="catalog-trigger" type="text" icon={<AppstoreOutlined/>} aria-label={title} onClick={()=>setOpen(true)}>{!compact&&title}</Button>
    function view(groups:Catalog,go:(key:string)=>void){
        const term=query.trim().toLowerCase()
        const filtered=groups.map(g=>({...g,sections:g.sections.map(s=>({...s,pages:s.pages.filter(p=>(!only||p.item)&&`${g.name} ${s.name} ${p.label} ${p.id} ${p.keys.join(' ')}`.toLowerCase().includes(term))})).filter(s=>s.pages.length)})).filter(g=>g.sections.length)
        const count=filtered.flatMap(g=>g.sections.flatMap(s=>s.pages)).length
        return <><Drawer title={`${title} · ${count}`} size="min(1100px, 100vw)" open={open} onClose={()=>setOpen(false)}>
            <div className="catalog-tools"><Input allowClear prefix={<SearchOutlined/>} placeholder={tr('搜索菜单、目录或编号','搜尋選單、目錄或編號','Search menus, sections or IDs')} value={query} onChange={e=>setQuery(e.target.value)}/><Switch size="small" checked={only} onChange={setOnly} aria-label={available}/>{available}</div>
            <div className="catalog-map">{filtered.map(g=><section key={g.name}><h3><Icon name={g.icon}/> {g.name}</h3>{g.sections.map(s=><div key={s.name}><h4>{s.name}</h4>{s.pages.map(p=><button key={p.id} data-page={p.id} onClick={()=>{setOpen(false);go(p.item?.resource??p.key)}}>{p.label}{!p.item&&<small>{pending}</small>}</button>)}</div>)}</section>)}</div>
            {!count&&<p>{tr('没有匹配的菜单','沒有符合的選單','No matching menus')}</p>}
        </Drawer></>
    }
    return {trigger,view,pending}
}

export function pageSlots(groups:Catalog){
    return groups.flatMap(group=>group.sections.flatMap(section=>section.pages.map(page=>({
        ...page,group:group.name,section:section.name,siblings:section.pages,
    }))))
}
export function PageFrame({page,link}:{page:ReturnType<typeof pageSlots>[number];link:(key:string)=>string}){
    const list=page.kind==='table'||page.kind==='tree'
    const siblings=page.siblings.filter(p=>p.id!==page.id)
    return <div className="page-frame" data-frame={page.id}>
        <Space wrap><Tag>{page.id}</Tag><Tag color="gold">{pending}</Tag>
            {tr('页面框架预览，当前站点或账号暂不可操作。','頁面框架預覽，目前站點或帳號暫不可操作。','Layout preview. Operations are unavailable for this site or account.')}
        </Space>
        <Card>
            <Space wrap>{page.filters.map((label,i)=><Input key={i} disabled placeholder={label} aria-label={label}/>)}</Space>
            <div className="frame-actions">{page.actions.map((label,i)=><Button key={i} disabled>{label}</Button>)}</div>
            {list?<Table size="small" scroll={{x:'max-content'}} columns={page.fields.map((title,i)=>({title,key:i}))} pagination={false} dataSource={[]} locale={{emptyText:pending}}/>:
                <div className="frame-fields">{page.fields.map((name,i)=><label key={i}>{name}<Input disabled placeholder="—"/></label>)}</div>}
        </Card>
        {!!siblings.length&&<Space wrap>{page.section}{siblings.map(p=><Button href={link(p.item?.resource??p.key)} key={p.id}>{p.label}</Button>)}</Space>}
    </div>
}
