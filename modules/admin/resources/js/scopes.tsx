import {useEffect,useState} from 'react'
import {Alert,App,Button,Card,Empty,Form,InputNumber,Popconfirm,Segmented,Select,Space,Table,Tag,TreeSelect} from 'antd'
import {language,text,treeText} from './languages'
import type {Request} from './roles'

type Named={id:number;name:string}
type Rule={role:number;resource:string;operation:string;mode:string;departments:number[]}
type Department=Named&{organization:number;organization_name?:string;parent_id:number}
type Directory={roles:Named[];resources:Record<string,string>;departments:Department[];rules:Rule[];department_tree:boolean}
const [role,resource,read,write,scope,inherit,own,department,selected,save,preview,user,note,empty,success,confirm]=language==='zh-Hans'?
    ['角色','资源','读取','写入','数据范围','沿用资源规则','仅本人','同部门','指定部门','保存','预览已保存范围','用户 ID','多角色取已配置范围的并集，再与资源自身限制取交集。预览只列出角色策略允许的所有者，不代表最终业务授权。','请先创建普通角色并登记带有 OWNER_COLUMN 的资源。','已保存','确认变更该角色的数据范围？']:language==='zh-Hant'?
    ['角色','資源','讀取','寫入','資料範圍','沿用資源規則','僅本人','同部門','指定部門','儲存','預覽已儲存範圍','使用者 ID','多角色取已設定範圍的聯集，再與資源限制取交集。預覽只列出角色規則允許的擁有者，不代表最終授權。','請先建立一般角色並登記帶有 OWNER_COLUMN 的資源。','已儲存','確認變更資料範圍？']:
    ['Role','Resource','Read','Write','Data scope','Inherit resource rules','Own records','Same department','Selected departments','Save','Preview saved scope','User ID','Configured role scopes are combined, then restricted by the resource. Preview lists allowed owners before resource and access checks.','Create a regular role and register a resource with OWNER_COLUMN first.','Saved','Update this role’s scope?']
const [all,branch,allNote,branchNote,selectedNote]=language==='zh-Hans'?
    ['全部（受资源限制）','本部门及下级','此角色会覆盖其他角色的范围限制，资源自身的限制仍然有效。','包含所有直接任职部门及其下级。无任职时没有匹配记录。','仅包含勾选的部门，不自动包含下级。']:language==='zh-Hant'?
    ['全部（受資源限制）','本部門及下級','此角色會覆蓋其他角色的範圍限制，資源本身的限制仍然有效。','包含所有直接任職部門及其下級。無任職時沒有符合紀錄。','只包含勾選的部門，不自動包含下級。']:
    ['All within resource','Department and descendants','This overrides other role limits. Resource restrictions still apply.','Includes all assigned departments and their descendants. No assignments means no matches.','Only explicitly selected departments are included.']
const modes=[{value:'inherit',label:inherit},{value:'all',label:all},{value:'own',label:own},{value:'department',label:department},{value:'department_tree',label:branch},{value:'selected',label:selected}]
function departmentNodes(items:Department[]){
    const organizations=new Map(items.map(d=>[d.organization,d.organization_name??treeText.unassigned]))
    return [
        ...Array.from(organizations,([id,title])=>({id:`org-${id}`,pId:null,value:`org-${id}`,title,selectable:false})),
        ...items.map(d=>({id:d.id,pId:d.parent_id||`org-${d.organization}`,value:d.id,title:`${d.name} #${d.id}`})),
    ]
}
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
            <Policy key={`${current.id}:${key}:${operation}`} request={request} refresh={refresh} directory={data} rule={rule??{role:current.id,resource:key,operation,mode:'inherit',departments:[]}}/>
        </>}
    </Card>
}

function Policy({request,rule,directory,refresh}:{request:Request;rule:Rule;directory:Directory;refresh:()=>void}){
    const {departments}=directory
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
            await request(`roles/${rule.role}/scopes`,'PUT',{resource:rule.resource,operation:rule.operation,mode,departments:mode==='selected'?ids:[],original:{mode:rule.mode,departments:rule.departments}})
            message.success(success);refresh()
        }catch(e){message.error((e as Error).message)}finally{setBusy(false)}
    }
    return <>
        <Form layout="vertical" style={{marginBlock:20,maxWidth:640}}>
            <Form.Item label={scope} extra={mode==='all'?allNote:mode==='department_tree'?branchNote:undefined}><Select value={mode} options={modes.filter(m=>directory.department_tree||m.value!=='department_tree')} onChange={setMode}/></Form.Item>
            {mode==='selected'&&<Form.Item label={selected} extra={selectedNote}><TreeSelect multiple treeDataSimpleMode treeDefaultExpandAll showSearch={{treeNodeFilterProp:'title'}} maxCount={100} treeData={departmentNodes(departments)} value={ids} onChange={select}/></Form.Item>}
            <Popconfirm title={confirm} onConfirm={submit}><Button type="primary" disabled={mode==='selected'&&!ids.length} loading={busy}>{save}</Button></Popconfirm>
            <Button type="link" disabled={busy} onClick={refresh}>{text.refresh}</Button>
        </Form>
        <Alert type="info" title={note}/>
        <Space wrap style={{marginBlock:16}}><InputNumber min={1} precision={0} placeholder={user} aria-label={user} value={actor} onChange={v=>{setActor(v);setQuery(undefined)}}/><Button disabled={!actor} onClick={()=>actor&&setQuery({actor,page:1})}>{preview}</Button></Space>
        {query&&(error?<Alert type="error" title={error}/>:<Table rowKey="id" loading={!rows} dataSource={rows?.items??[]} pagination={{pageSize:20,showSizeChanger:false,current:query.page,total:rows?.total,onChange:page=>setQuery({...query,page})}} columns={[{title:user,dataIndex:'id'},{title:scope,render:(_,row:Named)=><Tag>{row.name}</Tag>}]}/>)}
    </>
}
