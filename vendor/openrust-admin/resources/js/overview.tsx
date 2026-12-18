import { useEffect, useState } from 'react'
import { Alert, Button, Card, Empty, Skeleton, Space, Tag } from 'antd'
import { ArrowRightOutlined, PlusOutlined, ReloadOutlined } from '@ant-design/icons'
import { Icon, eventTitle, ui, type MenuItem, type Notice } from './workspace'
import { language, moduleText, rowText, sections, text } from './languages'
import type { Request } from './roles'

type DashboardData = {counts:Record<string,number>;links:{name:string;url:string}[]}
type Entry = {id:number;event:string;created_at:number;actor:string|null;status:number}
type Distribution = {path:string;label:string;parts:{name:string;count:number;url:string}[]}
type Schema = {actions:string[];grid:string[];fields:{name:string;label:string;filterable:boolean;options?:[string,string][]}[]}
type Props = {navigation:MenuItem[];name:string;request:Request;link:(path:string)=>string;unread:Notice[];total:number;reload:()=>void}
const colors = ['#13ae91','#587bec','#f6ad46','#9b78e3','#ef7575','#44b4cd']
const number = new Intl.NumberFormat(language)
function Donut({chart}:{chart:Distribution}) {
    const sum = chart.parts.reduce((n,p)=>n+p.count,0)
    let offset=0
    const stops = chart.parts.map((p,i)=>{
        const start=offset
        if(sum)offset+=100*p.count/sum
        return `${colors[i]} ${start}% ${offset}%`
    })
    return <Card title={chart.label} className="distribution"><div className="distribution-body">
        <div className="ring" style={{background:sum?`conic-gradient(${stops.join(',')})`:'var(--line)'}}>
            <div><b>{number.format(sum)}</b><small>{rowText.records}</small></div>
        </div>
        <div className="legend">{chart.parts.map((p,i)=><a key={p.url} href={p.url}>
            <i style={{background:colors[i]}}/><span>{p.name}</span><strong>{number.format(p.count)}</strong><small>{sum?Math.round(100*p.count/sum):0}%</small>
        </a>)}</div>
    </div></Card>
}

export function Overview({navigation,name,request,link,unread,total,reload,statsOnly,favorites}:Props & {statsOnly:boolean;favorites:string[]}) {
    const quick=[...favorites.flatMap(key=>navigation.filter(item=>item.resource===key)),
        ...navigation.filter(item=>!item.personal&&!favorites.includes(item.resource)&&(!item.resource.startsWith('@')||item.resource==='@members'))].slice(0,8)
    const [data,setData]=useState<DashboardData>()
    const [chart,setChart]=useState<Distribution>()
    const [entries,setEntries]=useState<Entry[]>([])
    const [metrics,setMetrics]=useState<Record<string,number>>({})
    const [create,setCreate]=useState<MenuItem>()
    const [error,setError]=useState('')
    const [version,setVersion]=useState(0)
    const [loading,setLoading]=useState(true)
    const has=(key:string)=>navigation.some(n=>n.resource===key)
    function refresh(){reload();setVersion(v=>v+1)}
    useEffect(()=>{
        let active=true
        async function load(){
            setLoading(true);setError('');setChart(undefined);setCreate(undefined);setMetrics({});setEntries([]);setData(undefined)
            const {data:dashboard}=await request<DashboardData>('dashboard')
            if(!active)return
            setData(dashboard)
            const first=navigation.find(m=>Object.hasOwn(dashboard.counts,m.resource))
            async function distribution(item:MenuItem){
                const {data:schema}=await request<Schema>(`schemas/${item.resource}`)
                if(!active)return
                if(schema.actions.includes('create'))setCreate(item)
                const field=schema.fields.find(f=>schema.grid.includes(f.name)&&f.filterable&&f.options&&f.options.length<=colors.length)
                if(!field?.options?.length)return
                const parts=await Promise.all(field.options.map(async ([key,name])=>{
                    const filter=`filter[${field.name}]`
                    const url=new URL(link(item.resource),location.origin)
                    url.searchParams.set(filter,key)
                    const result=await request(`${item.resource}?${new URLSearchParams({[filter]:key,per_page:'1'})}`)
                    return {name,url:url.href,count:result.meta?.total??0}
                }))
                if(active)setChart({path:item.resource,label:`${item.label} · ${field.label}`,parts})
            }
            const values:Record<string,number>={}
            const tasks:Promise<void>[]=[]
            if(first)tasks.push(distribution(first))
            if(has('media'))tasks.push(request('media?page=1').then(r=>{values.media=r.meta?.total??0}))
            if(has('organization'))tasks.push(request('organization/users?page=1').then(r=>{values.organization=r.meta?.total??0}))
            if(!statsOnly&&has('audit'))tasks.push(request<{items:Entry[]}>('audit').then(r=>{if(active)setEntries(r.data.items.slice(0,6))}))
            const results=await Promise.allSettled(tasks)
            if(!active)return
            setMetrics(values)
            const failed=results.find(r=>r.status==='rejected')
            if(failed?.status==='rejected')setError(failed.reason.message)
        }
        load().catch(e=>{if(active)setError(e.message)}).finally(()=>{if(active)setLoading(false)})
        return ()=>{active=false}
    },[version])
    const stats:Record<string,number> = {...data?.counts,...metrics}
    if(has('notifications'))stats.notifications=total
    const cards=navigation.filter(item=>Object.hasOwn(stats,item.resource))
    const more=(key:string)=><a className="more" href={link(key)}>{ui.all} <ArrowRightOutlined/></a>
    const newUrl=create?new URL(link(create.resource),location.origin):undefined
    newUrl?.searchParams.set('edit','new')
    return <div className="overview">
        <div className="greeting"><div><h1>{ui.welcome}{name && ` · ${name}`}</h1><small>{new Date().toLocaleDateString(language,{dateStyle:'full'})}</small></div>
            <Space><Button icon={<ReloadOutlined/>} aria-label={text.refresh} title={text.refresh} loading={loading} onClick={refresh}/>
                {create && <Button type="primary" icon={<PlusOutlined/>} href={newUrl?.href}>{rowText.create} {create.label}</Button>}</Space>
        </div>
        {error&&<Alert type="error" title={error} action={<Button onClick={refresh}>{text.retry}</Button>}/>}
        {loading&&!data&&<Skeleton active/>}
        {!!cards.length && <div className="metrics">{cards.map(({resource:key,label},i)=><a key={key} href={link(key)}>
            <div><small>{key==='notifications'?moduleText.unread:key==='organization'?sections.members:label}</small><b>{number.format(stats[key])}</b></div>
            <span className="tile-icon" style={{color:colors[i%colors.length]}}><Icon name={key}/></span>
        </a>)}</div>}
        {!loading&&!error&&!cards.length&&!chart&&<Card><Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/></Card>}
        <div className="overview-grid">
            {!statsOnly&&quick.length>0&&<Card title={ui.quick}><div className="shortcuts">{quick.map(({resource:key,label},i)=><a key={key} href={link(key)}>
                <span className="tile-icon" style={{color:colors[i%colors.length]}}><Icon name={key}/></span>{label}
            </a>)}</div></Card>}
            {chart && <Donut chart={chart}/>}
            {!statsOnly&&has('audit')&&<Card title={ui.recent} extra={more('audit')}><div className="activity-list">
                {entries.map(row=><div key={row.id}><span className="activity-dot"/><span>{eventTitle(row.event,navigation)}</span>
                    <Tag color={row.status<400?'success':'error'}>{row.status}</Tag><small>{new Date(row.created_at).toLocaleString(language,{month:'numeric',day:'numeric',hour:'2-digit',minute:'2-digit'})}</small></div>)}
                {!loading&&!entries.length&&<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>}
            </div></Card>}
            {!statsOnly&&has('notifications')&&<Card title={sections.notifications} extra={more('notifications')}>
                {unread.slice(0,4).map(n=><a className="message-link" key={n.id} href={link('notifications')}><strong>{n.title}</strong><small>{n.body}</small></a>)}
                {!unread.length&&<Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description={moduleText.read}/>}
            </Card>}
        </div>
        {!!data?.links.length&&<Card title={text.monitoring}><Space wrap>{data.links.map(item=><Button href={item.url} key={item.name} target="_blank" rel="noopener noreferrer">{item.name}</Button>)}</Space></Card>}
    </div>
}
