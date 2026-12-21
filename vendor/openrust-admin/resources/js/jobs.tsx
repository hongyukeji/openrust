import {dayBoundary} from './dates'
import {useEffect,useState} from 'react'
import {Alert,Button,Card,Descriptions,Drawer,Form,Input,Popconfirm,Progress,Space,Table,Tag} from 'antd'
import {ReloadOutlined,SearchOutlined} from '@ant-design/icons'
import {language,rowText,text} from './languages'
import type {Request} from './roles'

export const opsWords=language==='zh-Hans'?{
    failures:'失败任务',batches:'批次管理',retry:'重试',cancel:'取消批次',delete:'删除失败记录',restart:'重启 Worker',restartHint:'通知所有连接的 Worker 完成当前任务后退出，请确保进程管理器会重新启动它们。',
    progress:'进度',processed:'已处理',failed:'失败',pending:'待处理',total:'总计',job:'作业',queue:'队列',time:'时间',exception:'异常摘要',tries:'重试上限',batch:'批次',running:'执行中',finished:'已完成',cancelled:'已取消',before:'上一页',more:'下一页',filter:'筛选本页',
    history:'执行历史',run:'立即执行',last:'上次执行',source:'来源',result:'结果',reason:'原因',trend:'吞吐趋势 · 每分钟',minute:'分钟',done:'成功',memory:'内存',disk:'磁盘',health:'服务健康',available:'可用',unavailable:'未采集',sent:'请求已提交',
}:language==='zh-Hant'?{
    failures:'失敗任務',batches:'批次管理',retry:'重試',cancel:'取消批次',delete:'刪除失敗記錄',restart:'重新啟動 Worker',restartHint:'通知所有連線的 Worker 完成目前任務後退出，請確保程序管理器會重新啟動它們。',
    progress:'進度',processed:'已處理',failed:'失敗',pending:'待處理',total:'總計',job:'作業',queue:'佇列',time:'時間',exception:'例外摘要',tries:'重試上限',batch:'批次',running:'執行中',finished:'已完成',cancelled:'已取消',before:'上一頁',more:'下一頁',filter:'篩選本頁',
    history:'執行歷史',run:'立即執行',last:'上次執行',source:'來源',result:'結果',reason:'原因',trend:'吞吐趨勢 · 每分鐘',minute:'分鐘',done:'成功',memory:'記憶體',disk:'磁碟',health:'服務健康',available:'可用',unavailable:'未收集',sent:'請求已送出',
}:{failures:'Failed jobs',batches:'Job batches',retry:'Retry',cancel:'Cancel batch',delete:'Delete failure',restart:'Restart workers',restartHint:'Workers on all connections will exit after the current job. A process manager must restart them.',
    progress:'Progress',processed:'Processed',failed:'Failed',pending:'Pending',total:'Total',job:'Job',queue:'Queue',time:'Time',exception:'Exception summary',tries:'Max attempts',batch:'Batch',running:'Running',finished:'Finished',cancelled:'Cancelled',before:'Previous',more:'Next',filter:'Filter this page',
    history:'Run history',run:'Run now',last:'Last run',source:'Source',result:'Result',reason:'Reason',trend:'Throughput per minute',minute:'min',done:'Succeeded',memory:'Memory',disk:'Disk',health:'Service health',available:'Available',unavailable:'Not sampled',sent:'Request submitted'}

const [connectionLabel,jobLabel,fromLabel,untilLabel,applyLabel,resetLabel]=language==='zh-Hans'?
    ['连接','作业全名','失败起日','失败止日','查询','重置']:language==='zh-Hant'?
    ['連線','作業全名','失敗起日','失敗迄日','查詢','重設']:
    ['Connection','Exact job name','Failed from','Failed through','Apply','Reset']
const w=opsWords
export const dateTime=(s?:number)=>s?new Date(s*1000).toLocaleString(language):'—'
type Job={id:string;name:string;job:string;connection:string;queue:string;failed_at:string;exception:string;batch?:string;attempts?:number;max_tries?:number;total:number;processed:number;succeeded?:number;failed:number;pending:number;retryable:number;progress:number;created_at:number;finished_at?:number;cancelled_at?:number}
type Page={items:Job[];more:boolean}
type Receipt={items:{id:string;status:string}[]}
export function Jobs({kind,abilities,request}:{kind:'failures'|'batches';abilities:string[];request:Request}){
    const failures=kind==='failures'
    const [data,setData]=useState<Page>()
    const [detail,setDetail]=useState<Job>()
    const [selection,select]=useState<React.Key[]>([])
    const [cursors,setCursors]=useState<string[]>([])
    const [search,setSearch]=useState('')
    const [error,setError]=useState('')
    const [receipt,setReceipt]=useState<Receipt>()
    const [busy,setBusy]=useState(true)
    const [version,reload]=useState(0)
    const can=(action:string)=>abilities.includes(`admin.${kind}.${action}`)
    const path=`dashboard/${kind}`
    const [form]=Form.useForm()
    const [initial]=useState(()=>{
        const params=new URLSearchParams(location.search)
        return {connection:params.get('connection')??'',queue:params.get('queue')??''}
    })
    const [filters,setFilters]=useState(()=>new URLSearchParams(Object.entries(initial).filter(([,v])=>v)).toString())
    function apply(values:Record<string,string>){
        const query=new URLSearchParams()
        for(const key of ['connection','queue','job']){
            if(values[key]?.trim())query.set(key,values[key].trim())
        }
        if(values.start)query.set('failed_from',dayBoundary(values.start))
        if(values.end)query.set('failed_before',dayBoundary(values.end,true))
        setError('');setReceipt(undefined);setSearch('');setCursors([]);setFilters(query.toString())
    }
    useEffect(()=>{
        let current=true
        setBusy(true);select([]);setData(undefined);setDetail(undefined)
        const query=new URLSearchParams(filters)
        if(failures)query.set('page',String(cursors.length+1))
        else if(cursors.length)query.set('before',cursors.at(-1)!)
        request<Page>(path+(query.size?'?'+query:'')).then(r=>{if(current)setData(r.data)}).catch(e=>{if(current)setError(e.message)}).finally(()=>{if(current)setBusy(false)})
        return ()=>{current=false}
    },[version,request,cursors,path,failures,filters])
    async function change(action:string,ids:React.Key[]){
        if(busy||!ids.length)return
        setBusy(true);setError('');setReceipt(undefined)
        try{
            const result=await request<Receipt>(`${path}/${failures?'':encodeURIComponent(String(ids[0]))+'/'}${action}`,'POST',failures?{ids}:{})
            setReceipt(result.data??{items:[{id:String(ids[0]),status:'cancelled'}]})
        }catch(e){setError((e as Error).message)}finally{reload(n=>n+1)}
    }
    function action(name:'retry'|'delete'|'cancel',ids:React.Key[]){
        return can(name)&&<Popconfirm title={`${w[name]} · ${ids.length}`} description={ids.length===1?ids[0].toString():undefined} onConfirm={()=>change(name,ids)}>
            <Button size="small" disabled={busy||!ids.length} danger={name!=='retry'}>{w[name]}</Button></Popconfirm>
    }
    const status=(row:Job)=>row.cancelled_at?w.cancelled:row.finished_at?w.finished:w.running
    const items=data?.items.filter(row=>[...Object.values(row),failures?'':status(row),dateTime(row.created_at)].join(' ').toLowerCase().includes(search.trim().toLowerCase()))
    return <Card aria-label={w[kind]}>
        <Space orientation="vertical" size="middle" style={{width:'100%'}}>
            {error&&<Alert type="error" title={error}/>}
            {receipt&&<Alert closable type={receipt.items.every(x=>['queued','deleted','cancelled'].includes(x.status))?'success':'warning'} title={w.result} description={<div style={{maxHeight:150,overflow:'auto'}}>{receipt.items.map(x=><div key={x.id}><code>{x.id}</code> · {x.status}</div>)}</div>}/>}
            <Form form={form} layout="vertical" initialValues={initial} onFinish={apply}>
                <Space wrap align="end">
                    <Form.Item name="connection" label={connectionLabel}><Input maxLength={255} allowClear/></Form.Item>
                    <Form.Item name="queue" label={w.queue}><Input maxLength={255} allowClear/></Form.Item>
                    {failures&&<>
                        <Form.Item name="job" label={jobLabel}><Input maxLength={255} allowClear/></Form.Item>
                        <Form.Item name="start" label={fromLabel}><Input type="date"/></Form.Item>
                        <Form.Item name="end" label={untilLabel}><Input type="date"/></Form.Item>
                    </>}
                    <Form.Item><Space>
                        <Button htmlType="submit" type="primary" loading={busy}>{applyLabel}</Button>
                        <Button disabled={busy} onClick={()=>{form.setFieldsValue({connection:'',queue:'',job:'',start:'',end:''});apply({})}}>{resetLabel}</Button>
                    </Space></Form.Item>
                </Space>
            </Form>
            <Space wrap><Input allowClear placeholder={w.filter} value={search} onChange={e=>{setSearch(e.target.value);select([])}} prefix={<SearchOutlined/>}/>
                <Button aria-label={text.refresh} loading={busy} icon={<ReloadOutlined/>} onClick={()=>{setError('');reload(n=>n+1)}}/>
                {failures&&selection.length>0&&<>{selection.length}{action('retry',selection)}{action('delete',selection)}</>}
            </Space>
            <Table<Job> loading={busy} rowKey="id" size="middle" pagination={false} scroll={{x:850}} dataSource={items} rowSelection={failures&&(can('retry')||can('delete'))?{selectedRowKeys:selection,onChange:select}:undefined} columns={[
                {title:failures?w.job:w.batch,render:(_,r)=><Button type="link" onClick={()=>setDetail(r)}>{r.job||r.name||r.id}</Button>},
                {title:w.time,render:(_,r)=>failures?<>{r.failed_at} UTC<br/>{w.processed}: {r.attempts??'—'} / {r.max_tries??'—'}</>:dateTime(r.created_at)},
                {title:failures?w.queue:w.progress,render:(_,r)=>failures?`${r.connection} / ${r.queue}`:<><Progress percent={r.progress} status={r.cancelled_at?'exception':undefined}/>{r.processed}/{r.total} · {w.done}: {r.succeeded??'—'} · {w.failed}: {r.failed}</>},
                {title:failures?w.exception:w.result,ellipsis:true,render:(_,r)=>failures?r.exception:<Tag>{status(r)}</Tag>},
                {title:rowText.actions,render:(_,r)=><Space>{(failures||r.retryable>0)&&action('retry',[r.id])}{failures?action('delete',[r.id]):!r.finished_at&&!r.cancelled_at&&action('cancel',[r.id])}</Space>},
            ]}/>
            <Space><Button disabled={busy||!cursors.length} onClick={()=>setCursors(c=>c.slice(0,-1))}>{w.before}</Button>{cursors.length+1}<Button disabled={busy||!data?.more} onClick={()=>setCursors(c=>[...c,data!.items.at(-1)!.id])}>{w.more}</Button></Space>
        </Space>
        <Drawer open={!!detail} onClose={()=>setDetail(undefined)} title={detail?.job||detail?.name||detail?.id}>{detail&&<Descriptions column={1} bordered items={[
            {label:'ID',children:detail.id},...(failures?[[w.queue,`${detail.connection} / ${detail.queue}`],[w.batch,detail.batch],[w.time,detail.failed_at+' UTC'],[w.tries,detail.max_tries],[w.exception,detail.exception]]:[[w.total,detail.total],[w.processed,detail.processed],[w.pending,detail.pending],[w.failed,detail.failed],[w.time,dateTime(detail.created_at)],[w.finished,dateTime(detail.finished_at)],[w.cancelled,dateTime(detail.cancelled_at)]]).map(([label,children])=>({label,children:children??'—'}))
        ]}/>}</Drawer>
    </Card>
}
