import React,{useEffect,useState} from 'react'
import {Alert,Button,Card,Drawer,Empty,Popconfirm,Space,Tag,Typography} from 'antd'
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
export const transferText={history}

type State='pending'|'completed'|'failed'|'cancelled'
type Receipt={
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

export function ImportHistory({resource,request,status,canRetry,close}:Props){
    const [rows,setRows]=useState<Receipt[]>([])
    const [busy,setBusy]=useState(false)
    const [error,setError]=useState('')
    const [revision,refresh]=useState(0)
    const [cursors,setCursors]=useState<number[]>([])
    const cursor=cursors.at(-1)
    const endpoint=resource+'/transfers'
    const names={...status,expired,queued:status.pending,preparing:status.pending}
    useEffect(()=>{
        let active=true
        setBusy(true)
        setError('')
        request<Receipt[]>(endpoint+(cursor?'?before='+cursor:''))
            .then(result=>{if(active)setRows(result.data)})
            .catch(reason=>{if(active)setError(reason.message)})
            .finally(()=>{if(active)setBusy(false)})
        return ()=>{active=false}
    },[endpoint,revision,cursor,request])
    async function change(row:Receipt,action:'cancel'|'retry'){
        setBusy(true)
        try {
            await request(endpoint+'/'+row.id+'/'+action,'POST',{attempt:row.attempt})
            refresh(n=>n+1)
        }catch(reason){
            setBusy(false)
            setError((reason as Error).message)
        }
    }
    return <Drawer title={history} open onClose={close} extra={<Button loading={busy} onClick={()=>refresh(n=>n+1)}>{text.refresh}</Button>}>
        <Space orientation="vertical" style={{width:'100%'}}>
            {error&&<Alert type="error" title={error}/>}
            {!busy&&!error&&!rows.length&&<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>}
            {!error&&rows.map(row=><Card key={row.id} size="small" title={'#'+row.id+' · '+row.format.toUpperCase()} extra={<Tag>{names[row.status]}</Tag>}>
                <div>{resource} · {moduleText.actor} #{row.owner_id}</div>
                {row.status!=='queued'&&row.status!=='failed'&&<div>{new Date(row.created_at*1000).toLocaleString(language)}</div>}
                <div>{status.completed} {row.succeeded}/{row.total} · {status.failed} {row.failed}</div>
                {row.batch&&<Typography.Text type="secondary" style={{overflowWrap:'anywhere'}}>{row.batch}</Typography.Text>}
                {(row.status==='queued'||row.status==='failed')&&<>
                    <div>{moduleText.file} · {new Date(row.created_at*1000).toLocaleString(language)} – {new Date(row.expires_at*1000).toLocaleString(language)}</div>
                    <Space wrap>
                        {row.status==='failed'&&canRetry&&<Button disabled={busy} onClick={()=>change(row,'retry')}>{text.retry}</Button>}
                        <Popconfirm title={cancel+' #'+row.id} onConfirm={()=>change(row,'cancel')}>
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
    </Drawer>
}
