import {useEffect,useState} from 'react'
import {Alert,App,Button,Card,Empty,Form,InputNumber,Popconfirm,Segmented,Select,Space,Table,Tag} from 'antd'
import {language,text} from './languages'
import type {Request} from './roles'

type Named={id:number;name:string}
type Rule={role:number;resource:string;operation:string;mode:string;departments:number[]}
type Directory={roles:Named[];resources:Record<string,string>;departments:Named[];rules:Rule[]}
const [role,resource,read,write,scope,inherit,own,department,selected,save,preview,user,note,empty,success,confirm]=language==='zh-Hans'?
    ['角色','资源','读取','写入','数据范围','沿用资源规则','仅本人','同部门','指定部门','保存','预览已保存范围','用户 ID','多角色取已配置范围的并集，再与资源自身限制取交集。预览只列出角色策略允许的所有者，不代表最终业务授权。','请先创建普通角色并登记带有 OWNER_COLUMN 的资源。','已保存','确认变更该角色的数据范围？']:language==='zh-Hant'?
    ['角色','資源','讀取','寫入','資料範圍','沿用資源規則','僅本人','同部門','指定部門','儲存','預覽已儲存範圍','使用者 ID','多角色取已設定範圍的聯集，再與資源限制取交集。預覽只列出角色規則允許的擁有者，不代表最終授權。','請先建立一般角色並登記帶有 OWNER_COLUMN 的資源。','已儲存','確認變更資料範圍？']:
    ['Role','Resource','Read','Write','Data scope','Inherit resource rules','Own records','Same department','Selected departments','Save','Preview saved scope','User ID','Configured role scopes are combined, then restricted by the resource. Preview lists allowed owners before resource and access checks.','Create a regular role and register a resource with OWNER_COLUMN first.','Saved','Update this role’s scope?']
const modes=[{value:'inherit',label:inherit},{value:'own',label:own},{value:'department',label:department},{value:'selected',label:selected}]
const named=(items:Named[])=>items.map(i=>({value:i.id,label:`${i.name} #${i.id}`}))

export function DataScopes({request}:{request:Request}){
    const [data,setData]=useState<Directory>()
    const [error,setError]=useState('')
    const [revision,reload]=useState(0)
    const [path,setPath]=useState<string>()
    const [id,setId]=useState<number>()
    const [operation,setOperation]=useState('read')
    useEffect(()=>{
        let active=true
        setError('');setData(undefined)
        request<Directory>('roles/scopes').then(r=>{if(active)setData(r.data)}).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[revision])
    const refresh=()=>reload(n=>n+1)
    if(error)return <Alert type="error" title={error} action={<Button onClick={refresh}>{text.retry}</Button>}/>
    if(!data)return <Card loading/>
    const current=data.roles.find(v=>v.id===id)??data.roles[0]
    const key=path&&Object.hasOwn(data.resources,path)?path:Object.keys(data.resources)[0]
    const rule=data.rules.find(v=>v.role===current?.id&&v.resource===key&&v.operation===operation)
    return <Card className="data-scopes">
        {!key||!current?<Empty description={empty}><Button onClick={refresh}>{text.refresh}</Button></Empty>:<>
            <Space wrap>
                <Select aria-label={role} style={{width:210}} showSearch={{optionFilterProp:'label'}} options={named(data.roles)} value={current.id} onChange={setId}/>
                <Select aria-label={resource} style={{width:220}} options={Object.entries(data.resources).map(([value,label])=>({value,label}))} value={key} onChange={setPath}/>
                <Segmented options={[{value:'read',label:read},{value:'write',label:write}]} value={operation} onChange={setOperation}/>
            </Space>
            <Policy key={`${current.id}:${key}:${operation}`} request={request} refresh={refresh} departments={data.departments} rule={rule??{role:current.id,resource:key,operation,mode:'inherit',departments:[]}}/>
        </>}
    </Card>
}

function Policy({request,rule,departments,refresh}:{request:Request;rule:Rule;departments:Named[];refresh:()=>void}){
    const {message}=App.useApp()
    const [mode,setMode]=useState(rule.mode)
    const [ids,select]=useState(rule.departments)
    const [busy,setBusy]=useState(false)
    const [actor,setActor]=useState<number|null>(null)
    const [query,setQuery]=useState<{actor:number;page:number}>()
    const [rows,setRows]=useState<{items:Named[];total:number}>()
    const [error,setError]=useState('')
    useEffect(()=>{
        if(!query)return
        let active=true
        setRows(undefined);setError('')
        const params=new URLSearchParams({resource:rule.resource,operation:rule.operation,page:String(query.page)})
        request<Named[]>(`roles/scopes/preview/${query.actor}?${params}`).then(r=>{
            if(active)setRows({items:r.data,total:r.meta?.total??0})
        }).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[query])
    async function submit(){
        setBusy(true)
        try{
            await request(`roles/${rule.role}/scopes`,'PUT',{resource:rule.resource,operation:rule.operation,mode,departments:mode==='selected'?ids:[]})
            message.success(success);refresh()
        }catch(e){message.error((e as Error).message)}finally{setBusy(false)}
    }
    return <>
        <Form layout="vertical" style={{marginBlock:20,maxWidth:640}}>
            <Form.Item label={scope}><Select value={mode} options={modes} onChange={setMode}/></Form.Item>
            {mode==='selected'&&<Form.Item label={selected}><Select mode="multiple" maxCount={100} options={named(departments)} value={ids} onChange={select}/></Form.Item>}
            <Popconfirm title={confirm} onConfirm={submit}><Button type="primary" disabled={mode==='selected'&&!ids.length} loading={busy}>{save}</Button></Popconfirm>
        </Form>
        <Alert type="info" title={note}/>
        <Space wrap style={{marginBlock:16}}><InputNumber min={1} precision={0} placeholder={user} aria-label={user} value={actor} onChange={v=>{setActor(v);setQuery(undefined)}}/><Button disabled={!actor} onClick={()=>actor&&setQuery({actor,page:1})}>{preview}</Button></Space>
        {query&&(error?<Alert type="error" title={error}/>:<Table rowKey="id" loading={!rows} dataSource={rows?.items??[]} pagination={{pageSize:20,showSizeChanger:false,current:query.page,total:rows?.total,onChange:page=>setQuery({...query,page})}} columns={[{title:user,dataIndex:'id'},{title:scope,render:(_,row:Named)=><Tag>{row.name}</Tag>}]}/>)}
    </>
}
