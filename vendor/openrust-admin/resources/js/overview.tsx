import { useEffect, useState } from 'react'
import { Alert, App, Button, Card, Empty, Progress, Segmented, Select, Skeleton, Space, Tag } from 'antd'
import { ArrowRightOutlined, BarChartOutlined, CheckOutlined, PieChartOutlined, ReloadOutlined } from '@ant-design/icons'
import { usePreference } from './navigation'
import { TaskCard, taskFields } from './tasks'
import { Icon, eventTitle, ui, type MenuItem, type Notice } from './workspace'
import { language, moduleText, rowText, sections, text } from './languages'
import type { Request } from './roles'

type DashboardData = {counts:Record<string,number>;links:{name:string;url:string}[]}
type Entry = {id:number;event:string;created_at:number;actor:string|null;status:number;ip?:string|null}
type Part = {name:string;count:number;url:string}
type Schema = {resource:string;tree?:unknown;actions:string[];grid:string[];fields:{name:string;label:string;filterable:boolean;options?:[string,string][]}[]}
type Props = {navigation:MenuItem[];name:string;request:Request;link:(path:string)=>string;inbox:{items:Notice[];total:number;error?:string;loading?:boolean};reload:()=>Promise<void>;scope:string;navigate:(key:string,url:string)=>void}
const colors = ['#13ae91','#587bec','#f6ad46','#9b78e3','#ef7575','#44b4cd']
const number = new Intl.NumberFormat(language)
const chartLabels:Record<typeof language,[string,string]>={
    'zh-Hans':['环形图','条形图'],'zh-Hant':['環形圖','長條圖'],en:['Donut chart','Bar chart'],ja:['ドーナツグラフ','棒グラフ'],ko:['도넛 차트','막대 차트'],
    fr:['Anneau','Barres'],de:['Ringdiagramm','Balkendiagramm'],es:['Anillo','Barras'],pt:['Anel','Barras'],it:['Anello','Barre'],ru:['Кольцевая диаграмма','Полосовая диаграмма'],
    ar:['مخطط دائري مجوف','مخطط شريطي'],hi:['डोनट चार्ट','बार चार्ट'],id:['Diagram donat','Diagram batang'],vi:['Biểu đồ vành khuyên','Biểu đồ thanh'],th:['แผนภูมิโดนัท','แผนภูมิแท่ง'],tr:['Halka grafik','Çubuk grafik'],nl:['Ringdiagram','Staafdiagram'],
}
function drill(event:React.MouseEvent,navigate:Props['navigate'],key:string,url:string){
    if(event.ctrlKey||event.metaKey||event.shiftKey||event.altKey||event.button!==0)return
    event.preventDefault();navigate(key,url)
}
function Breakdown({parts,path,scope,navigate}:{parts:Part[];path:string}&Pick<Props,'scope'|'navigate'>) {
    const [mode,setMode]=usePreference(`chart.${scope}`,'ring')
    const sum = parts.reduce((n,p)=>n+p.count,0)
    let offset=0
    const stops = parts.map((p,i)=>{
        const start=offset
        if(sum)offset+=100*p.count/sum
        return `${colors[i]} ${start}% ${offset}%`
    })
    return <><div className="chart-tools"><Segmented size="small" value={mode} onChange={setMode} options={[
        {value:'ring',icon:<PieChartOutlined aria-label={chartLabels[language][0]}/>,title:chartLabels[language][0]},
        {value:'bars',icon:<BarChartOutlined aria-label={chartLabels[language][1]}/>,title:chartLabels[language][1]},
    ]}/></div><div className={`distribution-body ${mode==='bars'?'bars':'donut'}`}>
        {mode!=='bars'&&<div className="ring" style={{background:sum?`conic-gradient(${stops.join(',')})`:'var(--line)'}}>
            <div><b>{number.format(sum)}</b><small>{rowText.records}</small></div>
        </div>}
        <div className="legend">{parts.map((p,i)=><a key={p.url} href={p.url} onClick={event=>drill(event,navigate,path,p.url)}>
            <i style={{background:colors[i]}}/><span>{p.name}</span><strong>{number.format(p.count)}</strong><small>{sum?Math.round(100*p.count/sum):0}%</small>
            {mode==='bars'&&<Progress percent={sum?100*p.count/sum:0} strokeColor={colors[i]} showInfo={false}/>}
        </a>)}</div>
    </div></>
}

function ActivityWidget({request,navigation,user,statsOnly,link}:Pick<Props,'request'|'navigation'|'link'>&{user:number;statsOnly:boolean}){
    const [rows,setRows]=useState<Entry[]>()
    const [updated,setUpdated]=useState<Date>()
    const [error,setError]=useState('')
    const [attempt,retry]=useState(0)
    const [mine,setMine]=useState(false)
    const [event,selectEvent]=useState('')
    const cn=language.startsWith('zh')
    useEffect(()=>{
        let active=true
        setRows(undefined);setError('');setUpdated(undefined);selectEvent('')
        const params=new URLSearchParams()
        if(!statsOnly||mine)params.set('actor',String(user))
        if(!statsOnly)params.set('event','admin.api.login')
        request<{items:Entry[]}>(`audit?${params}`).then(({data})=>{
            if(active){setRows(data.items);setUpdated(new Date())}
        }).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[attempt,mine,user,statsOnly])
    const login=rows?.find(r=>r.status>=200&&r.status<300)
    const counts=new Map<string,number>()
    for(const row of rows??[])counts.set(row.event,(counts.get(row.event)??0)+1)
    const ranking=[...counts].sort((a,b)=>b[1]-a[1])
    if (!statsOnly) return <div className="last-login">
        {error ? <Button size="small" type="link" onClick={()=>retry(n=>n+1)}>{text.retry}</Button>
            : !rows ? <Skeleton.Input size="small" active/> : <>
                <small>{cn?(language==='zh-Hant'?'最近成功登入':'最近成功登录'):'Last successful login'}</small>
                <a href={link('@recent')}>{login?new Date(login.created_at).toLocaleString(language):ui.recent}</a>
                {login?.ip&&<bdi>{login.ip}</bdi>}
            </>}
    </div>
    return <Card className="activity-widget" title={cn?'近期操作排行':'Recent activity by event'} extra={<Button type="text" icon={<ReloadOutlined/>} aria-label={text.refresh} onClick={()=>retry(n=>n+1)}/> }>
        <Segmented value={mine?'mine':'all'} options={[{label:ui.all,value:'all'},{label:cn?'我的':'Mine',value:'mine'}]} onChange={v=>setMine(v==='mine')}/>
        {error?<Alert type="error" title={error}/>:!rows?<Skeleton active/>:!rows.length?<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>:<>
            <p><small>{cn?'最近记录数':'Latest records'}: {rows.length} · {updated?.toLocaleString(language)} · {Intl.DateTimeFormat().resolvedOptions().timeZone}</small></p>
            {ranking.map(([key,count])=><div key={key}><Button type={event===key?'primary':'link'} onClick={()=>selectEvent(event===key?'':key)}>{eventTitle(key,navigation)} · {count}</Button><Progress percent={100*count/rows.length} showInfo={false}/></div>)}
            {event&&rows.filter(r=>r.event===event).map(r=><p key={r.id}><Tag>{r.status}</Tag>{new Date(r.created_at).toLocaleString(language)} · {r.actor??moduleText.anonymous}</p>)}
        </>}
    </Card>
}

export function Overview({navigation,name,request,link,inbox,reload,scope,navigate,statsOnly,favorites,abilities,user}:Props & {statsOnly:boolean;favorites:string[];abilities:string[];user:number}) {
    const personalTasks=navigation.find(item=>item.personal_tasks)
    const quick=[...favorites.flatMap(key=>navigation.filter(item=>item.resource===key)),
        ...navigation.filter(item=>!item.personal&&!favorites.includes(item.resource)&&(!item.resource.startsWith('@')||item.resource==='@members'))].slice(0,8)
    const [data,setData]=useState<DashboardData>()
    const [selected,select]=usePreference(`metric.${scope}`,'')
    const resources=navigation.filter(item=>data&&Object.hasOwn(data.counts,item.resource))
    const metric=resources.find(item=>item.resource===selected)??resources.find(item=>!item.personal)??resources[0]
    const path=metric?.resource
    const [schema,setSchema]=useState<Schema>()
    const [fieldName,chooseField]=usePreference(`field.${scope}`,'')
    const fields=schema?.fields.filter(f=>schema.grid.includes(f.name)&&f.filterable&&f.options?.length&&f.options.length<=colors.length)??[]
    const field=fields.find(f=>`${path}.${f.name}`===fieldName)??fields[0]
    const [parts,setParts]=useState<Part[]>()
    const [chartError,setChartError]=useState('')
    const [attempt,retry]=useState(0)
    const [marking,setMarking]=useState('')
    const {message}=App.useApp()
    async function markRead(id:string){
        setMarking(id)
        try{await request(`notifications/${id}/read`,'PUT');await reload()}
        catch(e){message.error((e as Error).message)}finally{setMarking('')}
    }
    const [entries,setEntries]=useState<Entry[]>([])
    const [metrics,setMetrics]=useState<Record<string,number>>({})
    const [error,setError]=useState('')
    const [version,setVersion]=useState(0)
    const [loading,setLoading]=useState(true)
    const has=(key:string)=>navigation.some(n=>n.resource===key)
    function refresh(){reload();setVersion(v=>v+1)}
    useEffect(()=>{
        let active=true
        setSchema(undefined);setParts(undefined);setChartError('')
        if(path)request<Schema>(`schemas/${path}`).then(r=>{if(active)setSchema(metric?.personal_tasks?{...r.data,fields:taskFields(r.data.fields)}:r.data)})
            .catch(e=>{if(active)setChartError(e.message)})
        return ()=>{active=false}
    },[path,attempt])
    useEffect(()=>{
        if(!path||!field?.options)return
        let active=true
        setParts(undefined);setChartError('')
        const filter=`filter[${field.name}]`
        Promise.all(field.options.map(async ([key,name])=>{
            const url=new URL(link(path),location.origin)
            url.searchParams.set(filter,key)
            const result=await request(`${path}?${new URLSearchParams({[filter]:key,per_page:'1'})}`)
            if(!result.meta)throw new Error(text.retry)
            return {name,url:url.href,count:result.meta.total}
        })).then(rows=>{if(active)setParts(rows)}).catch(e=>{if(active)setChartError(e.message)})
        return ()=>{active=false}
    },[field,version])
    useEffect(()=>{
        let active=true
        async function load(){
            setLoading(true);setError('');setMetrics({});setEntries([]);setData(undefined)
            const {data:dashboard}=await request<DashboardData>('dashboard')
            if(!active)return
            setData(dashboard)
            const values:Record<string,number>={}
            const tasks:Promise<void>[]=[]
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
    if(has('notifications')&&!inbox.error&&!inbox.loading)stats.notifications=inbox.total
    const cards=navigation.filter(item=>Object.hasOwn(stats,item.resource)).map(item=>{
        const target=item.resource==='organization'?'@assignments':item.resource
        const url=new URL(link(target),location.origin)
        if(target==='notifications')url.searchParams.set('unread','1')
        return {...item,target,url:url.href}
    })
    // 只为当前已获准的空资源提供独立创建入口，切换资源时不复用上一份授权。
    function createLink(){
        if(!metric||metric.personal_tasks||!schema||schema.resource!==metric.resource||
            schema.tree||!schema.actions.includes('create')||stats[metric.resource]!==0)return
        const url=new URL(link(metric.resource),location.origin)
        url.searchParams.set('edit','new')
        return <Button type="primary" className="start-resource" href={url.href}
            onClick={event=>drill(event,navigate,metric.resource,url.href)}>{rowText.create} · {metric.label}</Button>
    }
    const more=(key:string)=><a className="more" href={link(key)}>{ui.all} <ArrowRightOutlined/></a>
    return <div className="overview">
        <div className="greeting"><div><h1>{ui.welcome}{name && ` · ${name}`}</h1><small>{new Date().toLocaleDateString(language,{dateStyle:'full'})}</small></div>
            {!statsOnly&&has('audit')&&<ActivityWidget key={version} user={user} request={request} navigation={navigation} statsOnly={statsOnly} link={link}/>}
            <Button icon={<ReloadOutlined/>} aria-label={text.refresh} title={text.refresh} loading={loading} onClick={refresh}/>
        </div>
        {error&&<Alert type="error" title={error} action={<Button onClick={refresh}>{text.retry}</Button>}/>}
        {loading&&!data&&<Skeleton active/>}
        {!!cards.length && <div className="metrics">{cards.map(({resource:key,label,target,url},i)=><a key={key} href={url} onClick={event=>drill(event,navigate,target,url)}>
            <div><small>{key==='notifications'?moduleText.unread:key==='organization'?sections.members:label}</small><b>{number.format(stats[key])}</b></div>
            <span className="tile-icon" style={{color:colors[i%colors.length]}}><Icon name={key}/></span>
        </a>)}</div>}
        {!loading&&!error&&!cards.length&&(statsOnly||!quick.length)&&!has('notifications')&&<Card><Empty image={Empty.PRESENTED_IMAGE_SIMPLE}><Button href={link(statsOnly?'':'@profile')}>{statsOnly?text.home:text.profile}</Button></Empty></Card>}
        {statsOnly&&inbox.error&&<Alert type="error" title={inbox.error} action={<Button onClick={reload}>{text.retry}</Button>}/>}
        <div className="overview-grid">
            {statsOnly&&has('audit')&&<ActivityWidget key={version} user={user} request={request} navigation={navigation} statsOnly={statsOnly} link={link}/>}
            {!statsOnly&&personalTasks&&<TaskCard label={personalTasks.label} abilities={abilities} request={request} team={navigation.some(item=>item.resource==='team-tasks')?link('team-tasks'):undefined} url={link(personalTasks.resource)} changed={()=>setVersion(v=>v+1)}/>}
            {!statsOnly&&quick.length>0&&<Card title={ui.quick}><div className="shortcuts">{quick.map(({resource:key,label,href},i)=><a key={key} href={href??link(key)} target={href?"_blank":undefined} rel={href?"noopener noreferrer":undefined}>
                <span className="tile-icon" style={{color:colors[i%colors.length]}}><Icon name={key}/></span>{label}
            </a>)}</div></Card>}
            {metric&&<Card className="distribution" title={<Space wrap>
                {resources.length>1?<Select aria-label={moduleText.resource} value={path} onChange={select} options={resources.map(m=>({value:m.resource,label:m.label}))}/>:metric.label}
                {fields.length>1?<Select aria-label={text.overview} value={field.name} onChange={v=>chooseField(`${path}.${v}`)} options={fields.map(f=>({value:f.name,label:f.label}))}/>:field?.label}
            </Space>}>
                {chartError?<Alert type="error" title={chartError} action={<Button onClick={()=>retry(v=>v+1)}>{text.retry}</Button>}/>:
                    schema&&!field?<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}><Space wrap>{createLink()}{more(metric.resource)}</Space></Empty>:
                    parts?<Breakdown parts={parts} path={metric.resource} scope={scope} navigate={navigate}/>:<Skeleton active/>}
            </Card>}
            {!statsOnly&&has('audit')&&<Card title={ui.recent} extra={more('audit')}><div className="activity-list">
                {entries.map(row=><div key={row.id}><span className="activity-dot"/><span>{eventTitle(row.event,navigation)}</span>
                    <Tag color={row.status<400?'success':'error'}>{row.status}</Tag><small>{new Date(row.created_at).toLocaleString(language,{month:'numeric',day:'numeric',hour:'2-digit',minute:'2-digit'})}</small></div>)}
                {!loading&&!entries.length&&<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>}
            </div></Card>}
            {!statsOnly&&has('notifications')&&<Card title={sections.notifications} extra={more('notifications')}>
                {inbox.error?<Alert type="error" title={inbox.error} action={<Button onClick={reload}>{text.retry}</Button>}/>:
                    inbox.items.length?inbox.items.slice(0,4).map(n=><div className="message-row" key={n.id}>
                        <a className="message-link" href={link('notifications')}><strong>{n.title}</strong><small>{n.body}</small></a>
                        <Button icon={<CheckOutlined/>} type="text" title={moduleText.markRead} aria-label={`${moduleText.markRead} · ${n.title}`} disabled={!!marking||inbox.loading} loading={marking===n.id} onClick={()=>markRead(n.id)}/>
                    </div>):inbox.loading?<Skeleton active/>:<Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description={moduleText.read}/>}
            </Card>}
        </div>
        {!!data?.links.length&&<Card title={text.monitoring}><Space wrap>{data.links.map(item=><Button href={item.url} key={item.name} target="_blank" rel="noopener noreferrer">{item.name}</Button>)}</Space></Card>}
    </div>
}
