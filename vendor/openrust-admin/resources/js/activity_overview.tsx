import { useEffect, useState } from 'react'
import { Alert, Button, Card, Empty, Input, Progress, Segmented, Select, Skeleton, Space, Tag } from 'antd'
import { ReloadOutlined } from '@ant-design/icons'
import { language, moduleText, text } from './languages'
import { eventTitle, ui, type MenuItem } from './workspace'
import type { Catalog } from './organization'
import type { Request } from './roles'

type Entry={id:number;event:string;module?:string;actor:string|null;created_at:number;status:number}
type Page={items:Entry[];next:number|null}
type Dimension='event'|'day'|'module'
const [title,latest,mine,start,end,group,day,source,events,reset,more,invalid,scopeHint]=language==='zh-Hans'?
    ['操作分析','最近记录数','我的','开始日期','结束日期','当前任职','每日趋势','来源','事件排行','重置','加载更多','请检查起止日期','请核对任职范围，每次最多 1000 人。']:
    language==='zh-Hant'?
    ['操作分析','最近記錄數','我的','開始日期','結束日期','目前任職','每日趨勢','來源','事件排行','重設','載入更多','請檢查起訖日期','請核對任職範圍，每次最多 1000 人。']:
    ['Activity','Latest records','Mine','Start date','End date','Current assignment','Daily trend','Source','Events','Reset','Load more','Check the date range','Check the assignment. Select up to 1,000 members.']

// 按本地日历取下一天的零点。夏令时切换日不固定为 24 小时。
function boundary(date:string,extra=0){
    const value=new Date(date+'T00:00:00')
    value.setDate(value.getDate()+extra)
    return value.getTime()/1000
}
function localDay(milliseconds:number){
    const date=new Date(milliseconds)
    return [date.getFullYear(),String(date.getMonth()+1).padStart(2,'0'),String(date.getDate()).padStart(2,'0')].join('-')
}

type Props={request:Request;navigation:MenuItem[];user:number}
export function ActivityOverview({request,navigation,user}:Props){
    const [assignment,setAssignment]=useState('')
    const [own,setOwn]=useState(false)
    const [from,setFrom]=useState('')
    const [until,setUntil]=useState('')
    const [dimension,choose]=useState<Dimension>('event')
    const [catalog,setCatalog]=useState<Catalog>()
    const [failure,setFailure]=useState('')
    const [refresh,update]=useState(0)
    const organization=navigation.some(n=>n.resource==='organization')
    useEffect(()=>{
        let active=true
        setCatalog(undefined);setFailure('')
        if(organization)request<Catalog>('organization').then(r=>{
            if(active)setCatalog(r.data)
        }).catch(e=>{if(active)setFailure(e.message)})
        return ()=>{active=false}
    },[request,organization,refresh])
    const params=new URLSearchParams()
    if(assignment)params.set('assignment',assignment)
    if(own)params.set('actor',String(user))
    if(from)params.set('created_from',String(boundary(from)))
    if(until)params.set('created_before',String(boundary(until,1)))
    const options=(['companies','departments','positions'] as const).flatMap(kind=>
        catalog?.[kind].map(item=>({value:kind+':'+item.id,label:item.name+' · '+kind+' #'+item.id}))??[])
    const rangeError=(from&&until&&from>until)||[from,until].some(date=>date&&(!Number.isFinite(boundary(date))||boundary(date)<0||boundary(date,1)>253402300799))
    function clear(){
        setAssignment('');setOwn(false);setFrom('');setUntil('');choose('event');update(n=>n+1)
    }
    return <Card className="activity-widget" title={title} extra={<Button type="text" icon={<ReloadOutlined/>} aria-label={text.refresh} onClick={()=>update(n=>n+1)}/>}>
        <Space wrap>
            <Segmented value={own?'mine':'all'} options={[{label:ui.all,value:'all'},{label:mine,value:'mine'}]} onChange={v=>setOwn(v==='mine')}/>
            <label>{start}<Input type="date" min="1970-01-01" max="9999-12-30" value={from} onChange={e=>setFrom(e.target.value)}/></label>
            <label>{end}<Input type="date" min="1970-01-01" max="9999-12-30" value={until} onChange={e=>setUntil(e.target.value)}/></label>
            {organization&&<Select style={{width:196}} aria-label={group} placeholder={group} allowClear loading={!failure&&!catalog}
                showSearch={{optionFilterProp:'label'}} options={options} value={assignment||undefined} onChange={v=>setAssignment(v??'')}/>}
            <Button onClick={clear}>{reset}</Button>
        </Space>
        {failure&&<Alert type="error" title={failure} action={<Button onClick={()=>update(n=>n+1)}>{text.retry}</Button>}/>}
        <p><Segmented value={dimension} options={[{label:events,value:'event'},{label:day,value:'day'},{label:source,value:'module'}]} onChange={choose}/></p>
        {rangeError?<Alert type="warning" title={invalid}/>:<ActivityRows key={refresh+':'+params} query={params.toString()} request={request} navigation={navigation} dimension={dimension}/>}
    </Card>
}

function ActivityRows({request,navigation,dimension,query}:Pick<Props,'request'|'navigation'>&{query:string;dimension:Dimension}){
    const [rows,setRows]=useState<Entry[]>([])
    const [next,setNext]=useState<number|null>(null)
    const [updated,setUpdated]=useState<Date>()
    const [error,setError]=useState('')
    const [loading,setLoading]=useState(true)
    const [cursor,load]=useState<{before?:number}>({})
    const [selected,select]=useState('')
    useEffect(()=>{
        let active=true
        const params=new URLSearchParams(query)
        if(cursor.before)params.set('before',String(cursor.before))
        setError('');setLoading(true)
        request<Page>(`audit?${params}`).then(({data})=>{
            if(!active)return
            setRows(current=>cursor.before?[...current,...data.items]:data.items)
            setNext(data.next);setUpdated(new Date())
        }).catch(e=>{
            if(active){
                // 撤权或读取失败后不继续展示旧页。重试从第一批重新开始。
                setRows([]);setUpdated(undefined);setNext(null);select('')
                setError(e.message+(params.has('assignment')&&e.status===422?' '+scopeHint:''))
            }
        }).finally(()=>{if(active)setLoading(false)})
        return ()=>{active=false}
    },[cursor,request,query])
    const groups=new Map<string,Entry[]>()
    for(const row of rows){
        const key=dimension==='day'?localDay(row.created_at):dimension==='event'?row.event:row.module??'—'
        const group=groups.get(key)
        if(group)group.push(row)
        else groups.set(key,[row])
    }
    const sorted=[...groups].sort(([a,left],[b,right])=>dimension==='day'?a.localeCompare(b):right.length-left.length||a.localeCompare(b))
    return <>
        {error&&<Alert type="error" title={error} action={<Button onClick={()=>load({})}>{text.retry}</Button>}/>}
        {loading&&!rows.length&&<Skeleton active/>}
        {updated&&<p><small>{latest}: {rows.length} · {updated.toLocaleString(language)} · {Intl.DateTimeFormat().resolvedOptions().timeZone}</small></p>}
        {updated&&!rows.length&&<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>}
        {sorted.map(([key,items])=>{
            const id=dimension+':'+key
            return <div className="activity-group" key={id}>
                <Button type={selected===id?'primary':'link'} aria-expanded={selected===id} onClick={()=>select(selected===id?'':id)}>
                    {dimension==='event'?eventTitle(key,navigation):key} · {items.length}
                </Button>
                <Progress percent={100*items.length/rows.length} showInfo={false}/>
                {selected===id&&items.map(r=><p key={r.id}><Tag>{r.status}</Tag>{new Date(r.created_at).toLocaleString(language)} · {r.actor??moduleText.anonymous} · {eventTitle(r.event,navigation)}</p>)}
            </div>
        })}
        {next&&<Button loading={loading} onClick={()=>load({before:next})}>{more}</Button>}
    </>
}
