import React,{useEffect,useState} from 'react'
import {Alert,Button,Card,Drawer,Empty,Popconfirm,Select,Space,Tag,Typography} from 'antd'
import {language} from './languages'

type Action={actor:string;created_at:number;result:string}
type Risk={
    id:number;event:string;actor?:string;user?:number;role?:number;request_id?:string;created_at:number;ip?:string
    status:number;risk:string;severity:string;state:string;acknowledged?:Action;resolved?:Action
}
type Page={items:Risk[];next:number|null}
type Send=<T>(path:string,method?:string,body?:unknown)=>Promise<{data:T}>
const labels={
    title:['安全事件','安全事件','Security events'], risk:['风险类型','風險類型','Risk'], severity:['等级','等級','Severity'],state:['处理状态','處理狀態','State'],
    denied:['访问拒绝','存取遭拒','Access denied'],revoke:['会话撤销','工作階段撤銷','Session revoked'],reset:['密码重置','密碼重設','Password reset'],
    permissions:['权限变更','權限變更','Permissions changed'],warning:['警告','警告','Warning'],high:['高风险','高風險','High'],
    open:['待确认','待確認','Open'],acknowledged:['已确认','已確認','Acknowledged'],resolved:['已处置','已處置','Resolved'],
    verified:['已核实正常','已查證正常','Verified'],contained:['风险已控制','風險已控制','Contained'],false_positive:['误报','誤報','False positive'],
    actor:['操作人','操作人','Actor'],user:['目标用户','目標使用者','User'],role:['角色','角色','Role'],anonymous:['未登录','未登入','Guest'],
    ack:['确认事件','確認事件','Acknowledge'],resolve:['记录处置','記錄處置','Resolve'],result:['处置结果','處置結果','Outcome'],
    confirm:['追加记录后不能撤回','新增記錄後無法撤回','This adds a permanent audit entry'],cancel:['取消','取消','Cancel'],
    previous:['上一页','上一頁','Previous'],next:['下一页','下一頁','Next'],refresh:['刷新','重新整理','Reload'],
}
const local=(key:string)=>(labels as Record<string,string[]>)[key]?.[language==='zh-Hans'?0:language==='zh-Hant'?1:2]??key
const options=(values:string[])=>values.map(value=>({value,label:local(value)}))
const stamp=(value:number)=>new Date(value).toLocaleString()
export function RiskPanel({request,canRespond,inline=false}:{request:Send;canRespond:boolean;inline?:boolean}){
    const [visible,setVisible]=useState(false)
    const [page,setPage]=useState<Page>()
    const [filters,filter]=useState<Record<string,string>>({})
    const [history,move]=useState<number[]>([])
    const [pending,busy]=useState(false)
    const [error,fail]=useState('')
    const [results,pick]=useState<Record<number,string>>({})
    async function load(){
        busy(true)
        fail('')
        setPage(undefined)
        try{
            const params=new URLSearchParams(filters)
            if(history.length)params.set('before',String(history.at(-1)))
            setPage((await request<Page>('audit/risks?'+params)).data)
        }catch(e){fail((e as Error).message)}
        finally{busy(false)}
    }
    useEffect(()=>{if(inline||visible)load()},[inline,visible,history,filters])
    async function respond(id:number,result:string){
        busy(true)
        fail('')
        try{
            await request('audit/risks/'+id,'POST',{result})
            pick({})
            await load()
        }catch(e){fail((e as Error).message);busy(false)}
    }
    const content=<>
            <Space wrap style={{marginBottom:16}}>
                {Object.entries({risk:['denied','revoke','reset','permissions'],severity:['warning','high'],state:['open','acknowledged','resolved']}).map(([key,values])=>
                    <Select key={key} aria-label={local(key)} placeholder={local(key)} style={{width:180}} allowClear disabled={pending}
                        options={options(values)} value={filters[key]} onChange={value=>{
                            const next={...filters}
                            if(value)next[key]=value
                            else delete next[key]
                            filter(next);move([])
                        }}/>)}
                <Button loading={pending} onClick={load}>{local('refresh')}</Button>
            </Space>
            {error&&<Alert type="error" title={error}/>}
            {page&&!page.items.length&&<Empty/>}
            {page?.items.map(row=>{
                const action=row.state==='open'?'ack':'resolve'
                const result=action==='ack'?'acknowledged':results[row.id]
                return <Card key={row.id} data-risk={row.id} size="small" style={{marginBottom:12,overflowWrap:'anywhere'}}>
                    <Space wrap>
                        <Typography.Text strong>#{row.id} {local(row.risk)}</Typography.Text>
                        <Tag color={row.severity==='high'?'red':'orange'}>{local(row.severity)}</Tag>
                        <Tag color={row.resolved?'green':'blue'}>{local(row.state)}</Tag>
                    </Space>
                    <div>{stamp(row.created_at)} · {local('actor')} {row.actor?'#'+row.actor:local('anonymous')}
                        {row.user?' · '+local('user')+' #'+row.user:''}{row.role?' · '+local('role')+' #'+row.role:''}</div>
                    <div>{row.event} · {row.status} {row.ip} {row.request_id}</div>
                    {[row.acknowledged,row.resolved].map(item=>item&&<div key={item.result}>{local(item.result)} · #{item.actor} · {stamp(item.created_at)}</div>)}
                    {canRespond&&!row.resolved&&<Space wrap style={{marginTop:8}}>
                        {row.acknowledged&&<Select aria-label={local('result')} placeholder={local('result')} style={{width:165}} disabled={pending}
                            options={options(['verified','contained','false_positive'])} value={result} onChange={value=>pick({...results,[row.id]:value})}/>}
                        <Popconfirm title={local('confirm')} okText={local(action)} cancelText={local('cancel')} disabled={!result||pending}
                            onConfirm={()=>respond(row.id,result)}>
                            <Button disabled={!result||pending}>{local(action)}</Button>
                        </Popconfirm>
                    </Space>}
                </Card>
            })}
            <Space>
                <Button disabled={pending||!history.length} onClick={()=>move(history.slice(0,-1))}>{local('previous')}</Button>
                <Button disabled={pending||!page?.next} onClick={()=>page?.next&&move([...history,page.next])}>{local('next')}</Button>
            </Space>
    </>
    if(inline)return <Card title={local('title')}>{content}</Card>
    return <>
        <Button className="audit-risks" onClick={()=>setVisible(true)}>{local('title')}</Button>
        <Drawer title={local('title')} open={visible} onClose={()=>setVisible(false)} size="large">
            {content}
        </Drawer>
    </>
}
