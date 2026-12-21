import { ActivityOverview } from './activity_overview'
import { useEffect, useState } from 'react'
import { Alert, App, Button, Card, Empty, Progress, Segmented, Select, Skeleton, Space, Tag } from 'antd'
import { ArrowRightOutlined, BarChartOutlined, CheckOutlined, PieChartOutlined, ReloadOutlined } from '@ant-design/icons'
import { usePreference } from './navigation'
import { AnnouncementFeed } from './announcements'
import { TaskCard, taskFields } from './tasks'
import { Icon, eventTitle, ui, type MenuItem, type Notice } from './workspace'
import { language, moduleText, rowText, sections, text } from './languages'
import type { Request } from './roles'

type DashboardData = {versions?:{framework:string;admin:string};counts:Record<string,number>;links:{name:string;url:string}[]}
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

function LastLogin({request,link,version,scope}:Pick<Props,'request'|'link'|'scope'>&{version:number}){
    const {data,error,retry}=useWidget<{items:Entry[]}>(request,'me/activity?event=admin.api.login',version,scope)
    const login=data?.items.find(r=>r.status>=200&&r.status<300)
    return <div className="last-login">
        {error ? <Button size="small" type="link" onClick={retry}>{text.retry}</Button>
            : !data ? <Skeleton.Input size="small" active/> : <>
                <small>{language==='zh-Hant'?'最近成功登入':language==='zh-Hans'?'最近成功登录':'Last successful login'}</small>
                <a href={link('@recent')}>{login?new Date(login.created_at).toLocaleString(language):ui.recent}</a>
                {login?.ip&&<bdi>{login.ip}</bdi>}
            </>}
    </div>
}

// 每个组件单独加载和重试。切换账号或页签时，迟到的响应不能覆盖当前页面。
function useWidget<T>(request:Request,path:string|undefined,version:number,scope:string){
    const [attempt,retry]=useState(0)
    const [result,setResult]=useState<{data?:T;total?:number;error?:string}>({})
    useEffect(()=>{
        let active=true
        setResult({})
        if(path)request<T>(path).then(({data,meta})=>{
            if(active)setResult({data,total:meta?.total})
        }).catch(e=>{if(active)setResult({error:e.message})})
        return ()=>{active=false}
    },[request,path,version,scope,attempt])
    return {...result,retry:()=>retry(n=>n+1),loading:!!path&&!result.error&&result.data===undefined}
}

export function Overview({navigation,name,request,link,inbox,reload,scope,navigate,statsOnly,favorites,abilities,user}:Props & {statsOnly:boolean;favorites:string[];abilities:string[];user:number}) {
    const [setup,hideSetup]=usePreference(`setup.${scope}`,'')
    const start=['@website','@members'].flatMap(key=>navigation.filter(item=>item.resource===key&&!item.href))
    const personalTasks=navigation.find(item=>item.personal_tasks)
    const quick=[...favorites.flatMap(key=>navigation.filter(item=>item.resource===key)),
        ...navigation.filter(item=>!item.personal&&!favorites.includes(item.resource)&&(!item.resource.startsWith('@')||['@members','@queue'].includes(item.resource)))].slice(0,8)
    const [version,setVersion]=useState(0)
    const has=(key:string)=>navigation.some(n=>n.resource===key)
    const dashboard=useWidget<DashboardData>(request,'dashboard',version,scope)
    const media=useWidget(request,has('media')?'media?page=1':undefined,version,scope)
    const organization=useWidget(request,has('organization')?'organization/users?page=1':undefined,version,scope)
    const recent=useWidget<{items:Entry[]}>(request,!statsOnly&&has('audit')?'audit':undefined,version,scope)
    const entries=recent.data?.items.slice(0,6)??[]
    const {data,loading}=dashboard
    const widgets=[['dashboard',dashboard],['media',media],['organization',organization]] as const
    function refresh(){reload();setVersion(v=>v+1)}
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
    const stats:Record<string,number> = {...data?.counts}
    if(media.total!==undefined)stats.media=media.total
    if(organization.total!==undefined)stats.organization=organization.total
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
        <div className="greeting"><div><h1>{ui.welcome}{name && ` · ${name}`}</h1><small>{new Date().toLocaleDateString(language,{dateStyle:'full'})}</small>
                {!statsOnly&&data?.versions&&has('@system')&&<small><a className="system-versions" href={link('@system')}>OpenRust {data.versions.framework} · Admin {data.versions.admin}</a></small>}
            </div>
            {!statsOnly&&has('@recent')&&<LastLogin request={request} scope={scope} link={link} version={version}/>}
            <Button icon={<ReloadOutlined/>} aria-label={text.refresh} title={text.refresh} loading={loading} onClick={refresh}/>
        </div>
        {!statsOnly&&setup!=='hidden'&&start.length>0&&<Alert type="info" className="setup-guide"
            closable={{onClose:()=>hideSetup('hidden')}} title={<Space wrap>
                <strong>{language==='zh-Hans'?'开站指引':language==='zh-Hant'?'開站指引':'Getting started'}</strong>
                {start.map(item=><a key={item.resource} href={link(item.resource)}>{item.label} <ArrowRightOutlined/></a>)}
            </Space>}/>}
        {widgets.map(([key,widget])=>widget.error&&<Alert key={key} data-widget={key} type="error"
            title={navigation.find(item=>item.resource===key)?.label??text.home} description={widget.error}
            action={<Button onClick={widget.retry}>{text.retry}</Button>}/>)}
        {loading&&!data&&<Skeleton active/>}
        {!!cards.length && <div className="metrics">{cards.map(({resource:key,label,target,url},i)=><a key={key} href={url} onClick={event=>drill(event,navigate,target,url)}>
            <div><small>{key==='notifications'?moduleText.unread:key==='organization'?sections.members:label}</small><b>{number.format(stats[key])}</b></div>
            <span className="tile-icon" style={{color:colors[i%colors.length]}}><Icon name={key}/></span>
        </a>)}</div>}
        {widgets.every(([,w])=>!w.loading&&!w.error)&&!cards.length&&(statsOnly||!quick.length)&&!has('notifications')&&<Card><Empty image={Empty.PRESENTED_IMAGE_SIMPLE}><Button href={link(statsOnly?'':'@profile')}>{statsOnly?text.home:text.profile}</Button></Empty></Card>}
        {statsOnly&&inbox.error&&<Alert type="error" title={inbox.error} action={<Button onClick={reload}>{text.retry}</Button>}/>}
        <div className="overview-grid">
            {statsOnly&&has('audit')&&<ActivityOverview key={scope+version} request={request} navigation={navigation} user={user}/>}
            {!statsOnly&&<AnnouncementFeed key={scope+version} request={request}/>}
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
                {recent.error?<Alert type="error" title={recent.error} action={<Button onClick={recent.retry}>{text.retry}</Button>}/>:
                    recent.loading?<Skeleton active/>:!entries.length&&<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>}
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
