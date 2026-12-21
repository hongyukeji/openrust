import {useEffect, useState} from 'react'
import {Alert, Button, Card, Descriptions, Drawer, Input, Popconfirm, Select, Space, Switch, Table, Tag} from 'antd'
import {opsWords as w,dateTime} from './jobs'
import {ReloadOutlined} from '@ant-design/icons'
import {language, text} from './languages'
import type {Request} from './roles'

export const operations = language==='zh-Hans' ? {
    recent:'近期有记录',stale:'记录已过期',clock_skew:'时钟偏差',unavailable:'缓存不可用',none:'暂无记录',poll:'最近轮询',run:'最近调度完成',exit:'退出码',duration:'耗时',oldest:'最早待领取任务年龄',global:'全局已暂停',local:'本队列',auto:'自动刷新（15 秒）',window:'近期判定窗口（秒）',
    queue:'队列监控',schedule:'定时任务',control:'暂停与恢复',pause:'暂停',resume:'恢复',paused:'已暂停',ready:'未暂停',
    pending:'待领取',delayed:'延迟',reserved:'已领取',connection:'连接',name:'名称',next:'下次计划时间',lock:'已加锁',except:'暂停时仍执行',
    unsupported:'当前连接不支持独立 Worker 控制',unknown:'不可采集',scope:'仅影响所选队列。全局暂停仍然有效。',
    scheduler:'影响整个调度器，标记为暂停时仍执行的任务除外。',hint:'暂停状态不代表进程在线。请确保已启动：',
} : language==='zh-Hant' ? {
    recent:'近期有記錄',stale:'記錄已過期',clock_skew:'時鐘偏差',unavailable:'快取無法使用',none:'暫無記錄',poll:'最近輪詢',run:'最近排程完成',exit:'結束碼',duration:'耗時',oldest:'最早待領取任務年齡',global:'全域已暫停',local:'本佇列',auto:'自動重新整理（15 秒）',window:'近期判定範圍（秒）',
    queue:'佇列監控',schedule:'排程任務',control:'暫停與恢復',pause:'暫停',resume:'恢復',paused:'已暫停',ready:'未暫停',
    pending:'待領取',delayed:'延遲',reserved:'已領取',connection:'連線',name:'名稱',next:'下次排程時間',lock:'已鎖定',except:'暫停時仍執行',
    unsupported:'目前連線不支援獨立 Worker 控制',unknown:'無法收集',scope:'僅影響所選佇列。全域暫停仍然有效。',
    scheduler:'影響整個排程器，標記為暫停時仍執行的任務除外。',hint:'暫停狀態不代表程序在線。請確認已啟動：',
} : {
    recent:'Recent activity',stale:'Stale activity',clock_skew:'Clock skew',unavailable:'Cache unavailable',none:'No activity recorded',poll:'Last worker poll',run:'Last scheduler completion',exit:'Exit code',duration:'Duration',oldest:'Oldest pending job age',global:'Globally paused',local:'This queue',auto:'Refresh every 15 seconds',window:'Recency window (seconds)',
    queue:'Queue monitor',schedule:'Scheduled tasks',control:'Pause and resume',pause:'Pause',resume:'Resume',paused:'Paused',ready:'Not paused',
    pending:'Pending',delayed:'Delayed',reserved:'Reserved',connection:'Connection',name:'Name',next:'Next due',lock:'Locked',except:'Runs when paused',
    unsupported:'No individual worker controls on this connection',unknown:'Unavailable',scope:'Selected queue only. A global pause still applies.',
    scheduler:'Affects the entire scheduler except tasks that run when paused.',hint:'Pause state does not indicate process health. Verify that this is running:',
}
type Run={id:number;at:number;status:string;reason:string;source:string;elapsed_ms:number}
type Task={id:string;manual:boolean;last?:Run;name:string|null;expressions:string[];next_due_date:string;timezone:string;has_mutex:boolean;runs_when_paused:boolean;repeat_seconds:number|null;environments:string[]}
type Point={at:number;done:number|null;failed:number|null}
function Trend({points}:{points:Point[]}){
    const max=Math.max(1,...points.map(p=>(p.done??0)+(p.failed??0)))
    const total=(key:'done'|'failed')=>points.some(p=>p[key]!=null)?points.reduce((sum,p)=>sum+(p[key]??0),0):'—'
    return <Card size="small" title={w.trend}>
        <Tag color="green">{w.processed}: {total('done')}</Tag><Tag color="red">{w.failed}: {total('failed')}</Tag>
        <div dir="ltr" style={{display:'flex',gap:3,height:116,marginTop:10}}>{points.map(p=><div key={p.at} title={`${dateTime(p.at)} · ${w.processed}: ${p.done??'—'} · ${w.failed}: ${p.failed??'—'}`} style={{flex:1,display:'flex',flexDirection:'column-reverse',borderBottom:'2px solid #9996'}}>
            <div style={{background:'#389e0d',height:`${100*(p.done??0)/max}%`}}/><div style={{background:'#cf1322',height:`${100*(p.failed??0)/max}%`}}/>
        </div>)}</div><div dir="ltr" style={{display:'flex',justifyContent:'space-between'}}>{[points[0],points.at(-1)].map(p=><small key={p?.at}>{dateTime(p?.at)}</small>)}</div>
    </Card>
}
type Heartbeat={status:'recent'|'stale'|'unknown'|'clock_skew'|'unavailable';at?:number;window_seconds:number;exit_code?:number;duration_ms?:number}
type State={paused?:boolean;queue_paused?:boolean;global_paused?:boolean;heartbeat?:Heartbeat;pausable?:boolean;tasks?:Task[];connection?:string;queue?:string;controllable?:boolean;sizes?:{pending:number;reserved:number;delayed:number;approximate:boolean;oldest_pending_seconds:number|null}}
export function Operations({kind,request,control,abilities}:{kind:'queue'|'schedule';request:Request;control:boolean;abilities:string[]}){
    const [state,setState]=useState<State&{targets?:[string,string][];trend?:Point[];workers?:{id:string;queues:string[];at:number}[]}>()
    const [target,setTarget]=useState('')
    const [minutes,setMinutes]=useState(15)
    const [term,setTerm]=useState('')
    const [status,setStatus]=useState<string>()
    const [history,setHistory]=useState<{task:Task;rows:Run[]}>()
    const [notice,setNotice]=useState('')
    const params=new URLSearchParams(target)
    if(minutes!==15)params.set('minutes',String(minutes))
    const query=params.size?'?'+params:''
    const [busy,setBusy]=useState(true)
    const [error,setError]=useState('')
    const [version,reload]=useState(0)
    const [auto,setAuto]=useState(false)
    const path=`dashboard/${kind}`
    const t=operations
    useEffect(()=>{
        let active=true
        setBusy(true)
        request<State>(path+query).then(r=>{if(active)setState(r.data)}).catch(e=>{if(active){setState(undefined);setError(e.message)}}).finally(()=>{if(active)setBusy(false)})
        return ()=>{active=false}
    },[request,path,version,query])
    useEffect(()=>{
        if(!auto||busy||error)return
        const timer=window.setInterval(()=>{if(!document.hidden)reload(n=>n+1)},15000)
        return ()=>window.clearInterval(timer)
    },[auto,busy,error])
    const localPaused=state?.queue_paused??state?.paused
    const beat=state?.heartbeat
    async function show(task:Task,previous:Run[]=[]){
        try{const r=await request<Run[]>(`${path}/${task.id}/history`+(previous.length?`?before=${previous.at(-1)!.id}`:''));setHistory({task,rows:[...previous,...r.data]})}catch(e){setError((e as Error).message)}
    }
    async function change(operation?:string){
        if(busy||!state)return
        setBusy(true);setError('')
        setNotice('')
        try {await request(`${path}/${operation??((localPaused?'resume':'pause')+query)}`,'POST',{});if(operation)setNotice(w.sent)}
        catch(e){setError((e as Error).message)}
        finally {reload(n=>n+1)}
    }
    const action=localPaused?t.resume:t.pause
    return <Card aria-label={t[kind]}>
        <Space orientation="vertical" size="middle" style={{width:'100%'}}>
            <Space wrap>
                <Switch size="small" aria-label={t.auto} checked={auto} onChange={setAuto}/>{t.auto}
                {control&&(state?.pausable||state?.controllable)&&<Popconfirm title={action+' · '+t[kind]} description={kind==='queue'?`${state.connection} / ${state.queue}`:t.scheduler} onConfirm={()=>change()}>
                    <Button danger={!localPaused} disabled={busy}>{action}</Button></Popconfirm>}
                <Button icon={<ReloadOutlined/>} loading={busy} aria-label={text.refresh} onClick={()=>{setError('');reload(n=>n+1)}}/>
            </Space>
            {error&&<Alert type="error" title={error}/>}
            {notice&&<Alert type="success" title={notice}/>}
            {kind==='queue'&&<Space wrap>
                <Select style={{minWidth:180}} value={target} onChange={v=>{setState(undefined);setTarget(v);setError('')}} options={state?.targets?.map(([connection,queue],i)=>({value:i?new URLSearchParams({connection,queue}).toString():'',label:`${connection} / ${queue}`}))}/>
                <Select value={minutes} onChange={setMinutes} options={[15,60].map(value=>({value,label:`${value} ${w.minute}`}))}/>
                {abilities.includes('admin.workers.restart')&&<Popconfirm title={w.restart} description={w.restartHint} onConfirm={()=>change('restart')}><Button disabled={busy||!state}>{w.restart}</Button></Popconfirm>}
                {(['failures','batches'] as const).map(k=>abilities.includes(`admin.${k}.view`)&&<Button key={k} disabled={busy||!state?.connection||!state.queue||!!error} href={state?.connection&&state.queue?'?'+new URLSearchParams({tab:k,locale:language,connection:state.connection,queue:state.queue}):undefined}>{w[k]}</Button>)}
            </Space>}
            {state&&<>
                {state.global_paused&&<Alert type="warning" title={t.global} description={`${t.local} · ${localPaused?t.paused:t.ready} — ${t.scope}`}/>}
                {beat&&<Descriptions bordered column={{xs:1,md:2}} items={[
                    {label:kind==='queue'?t.poll:t.run,children:<Space wrap><Tag color={beat.status==='recent'?'green':beat.status==='unknown'?'default':'orange'}>{beat.status==='unknown'?t.none:t[beat.status]}</Tag>{beat.at!=null&&<time dir="ltr">{new Date(beat.at*1000).toLocaleString(language)}</time>}</Space>},
                    {label:t.window,children:beat.window_seconds},
                    ...(beat.exit_code==null?[]:[{label:t.exit,children:<Tag color={beat.exit_code===0?'green':'red'}>{beat.exit_code}</Tag>},{label:t.duration,children:`${beat.duration_ms} ms`}]),
                ]}/>}
                {state.paused!==undefined&&<div><Tag color={state.paused?'orange':'blue'}>{state.paused?t.paused:t.ready}</Tag>{t.hint} <code>./artisan {kind}:work</code></div>}
                {kind==='queue'&&<><Descriptions bordered column={{xs:1,md:2}} items={[
                    {label:t.connection,children:state.connection},{label:t.name,children:state.queue},
                    ...(!state.controllable?[]:(['pending','delayed','reserved'] as const).map(key=>({label:t[key],children:state.sizes?`${state.sizes.approximate?'≈ ':''}${state.sizes[key]}`:t.unknown}))),
                    ...(state.controllable?[{label:t.oldest,children:state.sizes?.pending===0?'—':state.sizes?.oldest_pending_seconds==null?t.unknown:`${state.sizes.oldest_pending_seconds} s`}]:[]),
                ]}/>{!state.controllable&&<Alert title={t.unsupported} type="info"/>}</>}
                {state.trend&&<Trend points={state.trend}/>}
                {state.workers&&<Table rowKey={r=>r.id+JSON.stringify(r.queues)} size="small" scroll={{x:560}} dataSource={state.workers} columns={[
                    {title:'Worker',dataIndex:'id'},{title:w.queue,render:(_,r)=>r.queues.join(', ')},
                    {title:t.poll,render:(_,r)=>{const age=Date.now()/1000-r.at;return <><Tag>Worker · {age<0?t.clock_skew:age<=60?t.recent:t.stale}</Tag>{dateTime(r.at)}</>}},
                ]}/>}
                {state.tasks&&<><Space wrap>
                    <Input allowClear aria-label={t.schedule} placeholder={t.schedule} value={term} onChange={e=>setTerm(e.target.value)}/>
                    <Select allowClear aria-label={w.result} style={{minWidth:150}} placeholder={w.result} value={status} onChange={setStatus}
                        options={Array.from(new Set(state.tasks.map(task=>task.last?.status??'unknown'))).map(value=>({value,label:value==='unknown'?t.none:value}))}/>
                </Space>
                <Table rowKey="index" scroll={{x:960}} dataSource={state.tasks.map((task,index)=>({...task,index})).filter(task=>
                    (task.name||`#${task.index+1}`).toLowerCase().includes(term.trim().toLowerCase())&&(!status||(task.last?.status??'unknown')===status)
                )} columns={[
                    {title:t.name,render:(_,r)=><>{r.name||`#${r.index+1}`} {r.environments.join(', ')} {r.has_mutex&&<Tag>{t.lock}</Tag>}{r.runs_when_paused&&<Tag>{t.except}</Tag>}</>},
                    {title:'Cron',render:(_,r)=><code dir="ltr">{r.expressions.join(' · ')} {r.repeat_seconds&&`${r.repeat_seconds}s`}</code>},
                    {title:t.next,render:(_,r)=><span dir="ltr">{r.next_due_date} · {r.timezone}</span>},
                    {title:w.last,render:(_,r)=><>{dateTime(r.last?.at)} {r.last?.status}</>},
                    {title:w.history,render:(_,r)=><Space><Button onClick={()=>show(r)}>{w.history}</Button>{r.manual&&abilities.includes('admin.schedule.run')&&<Popconfirm title={w.run} description={r.name} onConfirm={()=>change(`${r.id}/run`)}><Button disabled={busy||r.has_mutex}>{w.run}</Button></Popconfirm>}</Space>},
                ]}/></>}
            </>}
        </Space>
        <Drawer title={history?.task.name||w.history} size="large" open={!!history} onClose={()=>setHistory(undefined)}>
            <Table<Run> rowKey="id" dataSource={history?.rows} scroll={{x:600}} pagination={false} columns={[{title:w.time,render:(_,r)=>dateTime(r.at)},{title:w.source,dataIndex:'source'},{title:w.result,dataIndex:'status'},{title:t.duration,render:(_,r)=>`${r.elapsed_ms} ms`},{title:w.reason,dataIndex:'reason'}]}/>
            {history&&history.rows.length>0&&history.rows.length%50===0&&<Button onClick={()=>show(history.task,history.rows)}>{w.more}</Button>}
        </Drawer>
    </Card>
}
