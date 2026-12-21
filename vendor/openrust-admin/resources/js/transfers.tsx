import React,{useEffect,useState} from 'react'
import {Alert,Button,Card,Drawer,Empty,Input,Select,Popconfirm,Space,Tag,Typography} from 'antd'
import {language,moduleText,text} from './languages'

const labels:Record<typeof language,[string,string,string]>={
    en:['Import history','Cancel import','Expired'],
    'zh-Hans':['导入记录','取消导入','已过期'],'zh-Hant':['匯入記錄','取消匯入','已過期'],
    ja:['インポート履歴','インポートをキャンセル','期限切れ'],ko:['가져오기 기록','가져오기 취소','만료됨'],
    fr:['Historique des imports','Annuler l’import','Expiré'],de:['Importverlauf','Import abbrechen','Abgelaufen'],
    es:['Historial de importación','Cancelar importación','Caducado'],pt:['Histórico de importação','Cancelar importação','Expirado'],
    it:['Cronologia importazioni','Annulla importazione','Scaduto'],ru:['История импорта','Отменить импорт','Срок истёк'],
    ar:['سجل الاستيراد','إلغاء الاستيراد','منتهي الصلاحية'],hi:['आयात इतिहास','आयात रद्द करें','समय समाप्त'],
    id:['Riwayat impor','Batalkan impor','Kedaluwarsa'],vi:['Lịch sử nhập','Hủy nhập','Đã hết hạn'],
    th:['ประวัติการนำเข้า','ยกเลิกการนำเข้า','หมดอายุ'],tr:['İçe aktarma geçmişi','İçe aktarmayı iptal et','Süresi doldu'],
    nl:['Importgeschiedenis','Import annuleren','Verlopen'],
}
const [history,cancel,expired]=labels[language]
const [all,queue,download,resourceName,from,until,stop,upload,output,submitted]=language==='zh-Hans'
    ?['导入导出任务','后台导出','下载结果','资源路径','开始时间','结束时间','取消任务','导入','导出','已提交，可在导入导出任务中查看']
    :language==='zh-Hant'
    ?['匯入匯出任務','背景匯出','下載結果','資源路徑','開始時間','結束時間','取消任務','匯入','匯出','已提交，可在匯入匯出任務中查看']
    :['Imports & exports','Queue export','Download result','Resource path','From','Until','Cancel task','Import','Export','Submitted. See Imports & exports.']
export const transferText={history,queue,submitted}

type State='pending'|'completed'|'failed'|'cancelled'
type Receipt={
    resource:string;direction:string;download:boolean
    id:number; owner_id:number; attempt:number; format:string; total:number; succeeded:number; failed:number
    status:Exclude<State,'pending'>|'preparing'|'queued'|'expired'
    created_at:number; expires_at:number; batch:string|null
}
type Props={
    resource:string
    canRetry:boolean
    close:()=>void
    request:<T>(path:string,method?:string,body?:unknown)=>Promise<{data:T}>
    status:Record<State,string>
}

export function ImportHistory(props:Props){
    return <Drawer title={history} open onClose={props.close}><Records {...props}/></Drawer>
}
type Global={request:Props['request'];status:Props['status'];save:(path:string,name:string)=>Promise<void>}
export function Transfers(props:Global){
    return <Card title={all} className="all-transfers"><Records {...props} resource="" canRetry/></Card>
}
function Records({resource,request,status,canRetry,save}:Omit<Props,'close'>&Partial<Pick<Global,'save'>>){
    const [filters,filter]=useState<Record<string,string>>({})
    const update=(key:string,value:string)=>{setCursors([]);filter(f=>({...f,[key]:value}))}
    const downloads=(row:Receipt)=>row.resource+'/exports/'+row.id
    async function retrieve(row:Receipt){
        setBusy(true);setError('')
        try{await save?.(downloads(row)+'/download',row.resource)}
        catch(reason){setError((reason as Error).message)}finally{setBusy(false)}
    }
    const [rows,setRows]=useState<Receipt[]>([])
    const [busy,setBusy]=useState(false)
    const [error,setError]=useState('')
    const [revision,refresh]=useState(0)
    const [cursors,setCursors]=useState<number[]>([])
    const cursor=cursors.at(-1)
    const endpoint=resource?resource+'/transfers':'transfers'
    const names={...status,expired,queued:status.pending,preparing:status.pending}
    useEffect(()=>{
        let active=true
        setBusy(true)
        setError('')
        const params=new URLSearchParams()
        if(cursor)params.set('before',String(cursor))
        for(const [k,v] of Object.entries(filters))if(v)params.set(k,k==='from'||k==='until'?String(Math.floor(new Date(v).getTime()/1000)):v)
        const timer=setTimeout(()=>request<Receipt[]>(endpoint+(params.size?'?'+params:''))
            .then(result=>{if(active)setRows(result.data)})
            .catch(reason=>{if(active)setError(reason.message)})
            .finally(()=>{if(active)setBusy(false)}),150)
        return ()=>{active=false;clearTimeout(timer)}
    },[endpoint,revision,cursor,request,filters])
    async function change(row:Receipt,action:'cancel'|'retry'){
        setBusy(true)
        try {
            const path=row.direction==='export'?downloads(row):row.resource+'/transfers/'+row.id
            await request(path+'/'+action,'POST',{attempt:row.attempt})
            refresh(n=>n+1)
        }catch(reason){
            setBusy(false)
            setError((reason as Error).message)
        }
    }
    return <Space orientation="vertical" style={{width:'100%'}}>
            <Space wrap>
                {!resource&&<>
                    <Input placeholder={resourceName} onChange={e=>update('resource',e.target.value.trim())} allowClear/>
                    <Select placeholder={upload+' / '+output} allowClear style={{minWidth:160}} options={[{label:upload,value:'import'},{label:output,value:'export'}]} onChange={v=>update('direction',v||'')}/>
                    <Select placeholder={all} allowClear style={{minWidth:160}} options={['queued','completed','failed','cancelled','expired'].map(value=>({value,label:names[value as Receipt['status']]}))} onChange={v=>update('status',v||'')}/>
                    <label>{from}<Input type="datetime-local" onChange={e=>update('from',e.target.value)}/></label>
                    <label>{until}<Input type="datetime-local" onChange={e=>update('until',e.target.value)}/></label>
                </>}
                <Button loading={busy} onClick={()=>refresh(n=>n+1)}>{text.refresh}</Button>
            </Space>
            {error&&<Alert type="error" title={error}/>}
            {!busy&&!error&&!rows.length&&<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>}
            {!error&&rows.map(row=><Card key={row.id} size="small" title={'#'+row.id+' · '+row.format.toUpperCase()} extra={<Tag>{names[row.status]}</Tag>}>
                <div>{row.resource} · {row.direction==='export'?output:upload} · {moduleText.actor} #{row.owner_id}</div>
                {row.status!=='queued'&&row.status!=='failed'&&<div>{new Date(row.created_at*1000).toLocaleString(language)}</div>}
                <div>{status.completed} {row.succeeded}/{row.total} · {status.failed} {row.failed}</div>
                {row.direction==='export'&&row.status==='completed'&&<div>
                    {moduleText.file} · {new Date(row.expires_at*1000).toLocaleString(language)} {row.download&&save?<Button disabled={busy} onClick={()=>retrieve(row)}>{download}</Button>:expired}
                </div>}
                {row.batch&&<Typography.Text type="secondary" style={{overflowWrap:'anywhere'}}>{row.batch}</Typography.Text>}
                {(row.status==='queued'||row.status==='failed')&&<>
                    <div>{moduleText.file} · {new Date(row.created_at*1000).toLocaleString(language)} – {new Date(row.expires_at*1000).toLocaleString(language)}</div>
                    <Space wrap>
                        {row.status==='failed'&&canRetry&&<Button disabled={busy} onClick={()=>change(row,'retry')}>{text.retry}</Button>}
                        <Popconfirm title={(resource?cancel:stop)+' #'+row.id} onConfirm={()=>change(row,'cancel')}>
                            <Button danger disabled={busy}>{cancel}</Button>
                        </Popconfirm>
                    </Space>
                </>}
            </Card>)}
            <Space>
                <Button disabled={busy||!cursor} onClick={()=>setCursors(c=>c.slice(0,-1))}>{moduleText.previous}</Button>
                <Button disabled={busy||rows.length<25} onClick={()=>setCursors(c=>[...c,rows[rows.length-1].id])}>{moduleText.next}</Button>
            </Space>
        </Space>

}
