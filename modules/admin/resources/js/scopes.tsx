import {useEffect,useState} from 'react'
import {Alert,App,Button,Card,Checkbox,Drawer,Empty,Form,Input,InputNumber,Popconfirm,Segmented,Select,Space,Table,Tag,TreeSelect} from 'antd'
import {language,text,treeText} from './languages'
import type {Request} from './roles'

type Named={id:number;name:string}
const [ownerOrg,ownerSearch,filterNote]=language==='zh-Hans'?['所有者任职组织','所有者姓名','仅筛选预览名单，不影响实际记录统计。']:language==='zh-Hant'?['擁有者任職組織','擁有者姓名','僅篩選預覽名單，不影響實際記錄統計。']:['Owner organization','Owner name','Filters only the preview list. Record counts use the full saved scope.']
type Rule={role:number;resource:string;operation:string;mode:string;departments:number[]}
type Department=Named&{organization:number;organization_name?:string;parent_id:number}
type Directory={roles:Named[];resources:Record<string,string>;departments:Department[];rules:Rule[];retired:Rule[];department_tree:boolean;can_filter_groups:boolean;custom:Record<string,Record<string,string>>}
const [retiredTitle,retiredHint,release,retiredConflict]=language==='zh-Hans'?
    ['未登记资源的数据范围','仅在所有节点已永久移除该资源且角色没有成员时解除。临时停用模块请保留原规则。','解除引用','角色仍有成员、资源已恢复或范围已变化，请刷新核对。']:language==='zh-Hant'?
    ['未登記資源的資料範圍','僅在所有節點已永久移除該資源且角色沒有成員時解除。暫時停用模組請保留原規則。','解除參照','角色仍有成員、資源已恢復或範圍已變更，請重新整理後確認。']:
    ['Scopes for unregistered resources','Remove a scope only if the resource was retired on every node and the role has no members. Keep rules for temporarily disabled modules.','Release reference','The role has members, the resource is registered again or the scope changed. Refresh and check.']
const [customLabel,sharedGroup,sharedNote,missingRule]=language==='zh-Hans'?
    ['业务自定义','同一启用分组','只匹配与用户共享至少一个启用分组的成员。无启用分组时不匹配任何人。','原策略已下线，不再匹配任何成员。请选择替代策略。']:language==='zh-Hant'?
    ['業務自訂','同一啟用分組','只符合與使用者共享至少一個啟用分組的成員。無啟用分組時不符合任何人。','原規則已下線，不再符合任何成員。請選取替代規則。']:
    ['Custom','Shared active group','Matches members of at least one active group shared with this user. No active group means no matches.','The saved rule is no longer registered and matches nobody. Choose a replacement.']
const [role,resource,read,write,scope,inherit,own,department,selected,save,preview,user,note,empty,success,confirm]=language==='zh-Hans'?
    ['角色','资源','读取','写入','数据范围','沿用资源规则','仅本人','同部门','指定部门','保存','预览已保存范围','用户 ID','多角色取已配置范围的并集，再与资源自身限制取交集。预览只列出角色策略允许的所有者，不代表最终业务授权。','请先创建普通角色并登记带有 OWNER_COLUMN 的资源。','已保存','确认变更该角色的数据范围？']:language==='zh-Hant'?
    ['角色','資源','讀取','寫入','資料範圍','沿用資源規則','僅本人','同部門','指定部門','儲存','預覽已儲存範圍','使用者 ID','多角色取已設定範圍的聯集，再與資源限制取交集。預覽只列出角色規則允許的擁有者，不代表最終授權。','請先建立一般角色並登記帶有 OWNER_COLUMN 的資源。','已儲存','確認變更資料範圍？']:
    ['Role','Resource','Read','Write','Data scope','Inherit resource rules','Own records','Same department','Selected departments','Save','Preview saved scope','User ID','Configured role scopes are combined, then restricted by the resource. Preview lists allowed owners before resource and access checks.','Create a regular role and register a resource with OWNER_COLUMN first.','Saved','Update this role’s scope?']
const [all,branch,allNote,branchNote,selectedNote]=language==='zh-Hans'?
    ['全部（受资源限制）','本部门及下级','此角色会覆盖其他角色的范围限制，资源自身的限制仍然有效。','包含所有直接任职部门及其下级。无任职时没有匹配记录。','仅包含勾选的部门，不自动包含下级。']:language==='zh-Hant'?
    ['全部（受資源限制）','本部門及下級','此角色會覆蓋其他角色的範圍限制，資源本身的限制仍然有效。','包含所有直接任職部門及其下級。無任職時沒有符合紀錄。','只包含勾選的部門，不自動包含下級。']:
    ['All within resource','Department and descendants','This overrides other role limits. Resource restrictions still apply.','Includes all assigned departments and their descendants. No assignments means no matches.','Only explicitly selected departments are included.']
const modes=[{value:'inherit',label:inherit},{value:'all',label:all},{value:'own',label:own},{value:'department',label:department},{value:'department_tree',label:branch},{value:'selected',label:selected}]
const organizationName=(d:Department)=>d.organization_name==='默认组织'?treeText.unassigned:d.organization_name??`#${d.organization}`
function departmentNodes(items:Department[]){
    const organizations=new Map(items.map(d=>[d.organization,organizationName(d)]))
    return [
        ...Array.from(organizations,([id,title])=>({id:`org-${id}`,pId:null,value:`org-${id}`,title,selectable:false})),
        ...items.map(d=>({id:d.id,pId:d.parent_id||`org-${d.organization}`,value:d.id,title:`${d.name} #${d.id}`})),
    ]
}
const named=(items:Named[])=>items.map(i=>({value:i.id,label:`${i.name} #${i.id}`}))
const directDepartment=language==='zh-Hans'?'直属部门（不含下级）':language==='zh-Hant'?'直屬部門（不含下級）':'Direct department only'

const [checkRecords,noAccess,denied,unavailable,explanation,...operationLabels]=language==='zh-Hans'?
    ['核验记录数','该用户无后台准入或已停用','无权限','无可核验的操作','按已保存的策略、资源查询和操作权限统计，不执行写入。','列表','详情','更新','删除']:language==='zh-Hant'?
    ['核驗記錄數','該使用者無後台存取權或已停用','無權限','無可核驗的操作','依已儲存的規則、資源查詢與操作權限統計，不執行寫入。','清單','詳情','更新','刪除']:
    ['Check record counts','No Admin access or suspended','Denied','No operations available','Counts apply saved policies, resource queries and operation permissions. No records are changed.','List','Detail','Update','Delete']
type Effective={access:boolean;counts:Record<string,number|null>}
function RecordCounts({request,actor,rule}:{request:Request;actor:number;rule:Rule}){
    const [result,setResult]=useState<Effective>()
    const [error,setError]=useState('')
    const [busy,setBusy]=useState(false)
    async function check(){
        setBusy(true);setResult(undefined);setError('')
        try{setResult((await request<Effective>(`roles/scopes/effective/${actor}`,'POST',{resource:rule.resource,operation:rule.operation})).data)}
        catch(e){setError((e as Error).message)}finally{setBusy(false)}
    }
    return <div className="scope-counts" style={{marginBottom:16}}>
        <Space wrap><Button loading={busy} onClick={check}>{checkRecords}</Button><small>{explanation}</small></Space>
        {error&&<Alert type="error" title={error}/>}
        {result&&(!result.access?<Alert type="warning" title={noAccess}/>:!Object.keys(result.counts).length?<Alert type="info" title={unavailable}/>:
            <div style={{marginTop:10}}>{Object.entries(result.counts).map(([key,count])=><Tag key={key} color={count===null?'default':'blue'}>{operationLabels[['view_any','view','update','delete'].indexOf(key)]}: {count??denied}</Tag>)}</div>)}
    </div>
}

export function DataScopes({request}:{request:Request}){
    const {message}=App.useApp()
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
    async function clearRetired({role,resource,operation,mode,departments}:Rule){
        try {
            await request(`roles/${role}/scopes/retired`,'DELETE',{resource,operation,original:{mode,departments}})
            message.success(success);refresh()
        }catch(e){message.error((e as {status?:number}).status===409?retiredConflict:(e as Error).message)}
    }
    if(error)return <Alert type="error" title={error} action={<Button onClick={refresh}>{text.retry}</Button>}/>
    if(!data)return <Card loading/>
    const current=data.roles.find(v=>v.id===id)??data.roles[0]
    const key=path&&Object.hasOwn(data.resources,path)?path:Object.keys(data.resources)[0]
    const rule=data.rules.find(v=>v.role===current?.id&&v.resource===key&&v.operation===operation)
    return <Card className="data-scopes">
        {!!data.retired?.length&&<details className="retired-scopes" style={{marginBottom:16,overflowWrap:'anywhere'}}>
            <summary style={{cursor:'pointer'}}>{retiredTitle} · {data.retired.length}</summary>
            <Alert type="warning" description={retiredHint}/>
            {data.retired.map(rule=><div key={JSON.stringify([rule.role,rule.resource,rule.operation])} style={{marginBlock:12}}>
                <strong>{data.roles.find(r=>r.id===rule.role)?.name} #{rule.role}</strong> · <code>{rule.resource}</code> · {rule.operation==='read'?read:write} · {modes.find(m=>m.value===rule.mode)?.label??rule.mode}
                {rule.departments.map(id=><Tag key={id}>{data.departments.find(d=>d.id===id)?.name} #{id}</Tag>)}
                <Popconfirm title={`${release} · ${rule.resource}`} description={retiredHint} onConfirm={()=>clearRetired(rule)}>
                    <Button type="link" danger>{release}</Button>
                </Popconfirm>
            </div>)}
        </details>}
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

const [chooseActor,actorSearch]=language==='zh-Hans'?['选择核验用户','姓名或用户编号']:language==='zh-Hant'?['選擇核驗使用者','姓名或使用者編號']:['Choose user to check','Name or user ID']
const [ownerGroup,groupSearch,primaryOnly]=language==='zh-Hans'?['所有者分组','分组名或标识','仅主职']:language==='zh-Hant'?['擁有者分組','分組名稱或識別碼','僅主職']:['Owner group','Group name or code','Primary positions only']
function ScopePicker({request,group,onSelect,onClose}:{request:Request;group:boolean;onSelect:(item:Named)=>void;onClose:()=>void}){
    const [query,setQuery]=useState({search:'',page:1})
    const [result,setResult]=useState<{items:Named[];total:number}>()
    const [error,setError]=useState('')
    useEffect(()=>{
        let active=true
        setResult(undefined);setError('')
        const params=new URLSearchParams({page:String(query.page)})
        if(query.search)params.set('search',query.search)
        if(group)params.set('enabled','1')
        request<Named[]>(`${group?'roles/groups':'roles/scopes/users'}?${params}`).then(r=>{
            if(active)setResult({items:r.data,total:r.meta?.total??0})
        }).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[query,group])
    return <Drawer open className={group?'scope-groups':'scope-actors'} title={group?ownerGroup:chooseActor} onClose={onClose}>
        <Input.Search allowClear placeholder={group?groupSearch:actorSearch} onSearch={value=>setQuery({search:value.trim(),page:1})}/>
        {error?<Alert type="error" title={error}/>:<Table<Named> rowKey="id" loading={!result} showHeader={false} dataSource={result?.items??[]}
            pagination={{pageSize:20,showSizeChanger:false,current:query.page,total:result?.total,onChange:page=>setQuery({...query,page})}}
            columns={[{render:(_,item)=><Button type="link" style={{whiteSpace:'normal',height:'auto',overflowWrap:'anywhere'}} onClick={()=>onSelect(item)}>{item.name} #{item.id}</Button>}]}/>}
    </Drawer>
}

function Policy({request,rule,directory,refresh}:{request:Request;rule:Rule;directory:Directory;refresh:()=>void}){
    const {departments}=directory
    const {message}=App.useApp()
    const [mode,setMode]=useState(rule.mode)
    const custom=Object.entries(directory.custom?.[rule.resource]??{}).map(([value,label])=>({value,label:`${customLabel} · ${value==='custom:group'?sharedGroup:label}`}))
    const choices=[...modes.filter(m=>directory.department_tree||m.value!=='department_tree'),...custom]
    const missing=!choices.some(m=>m.value===mode)
    const [ids,select]=useState(rule.departments)
    const [busy,setBusy]=useState(false)
    const [actor,setActor]=useState<number|null>(null)
    const [actorName,setActorName]=useState('')
    const [picking,setPicking]=useState<'actor'|'group'>()
    const [group,setGroup]=useState<Named>()
    const [primary,setPrimary]=useState(false)
    const [organization,setOrganization]=useState<number>()
    const [departmentId,setDepartmentId]=useState<number>()
    const [search,setSearch]=useState('')
    const organizations=new Map(departments.filter(d=>d.organization>0).map(d=>[d.organization,organizationName(d)]))
    const [query,setQuery]=useState<{actor:number;page:number;organization?:number;departmentId?:number;groupId?:number;primary:boolean;search:string}>()
    const [rows,setRows]=useState<{items:Named[];total:number}>()
    const [error,setError]=useState('')
    useEffect(()=>{
        if(!query)return
        let active=true
        setRows(undefined);setError('')
        const params=new URLSearchParams({resource:rule.resource,operation:rule.operation,page:String(query.page)})
        if(query.organization)params.set('organization_id',String(query.organization))
        if(query.departmentId)params.set('department_id',String(query.departmentId))
        if(query.groupId)params.set('group_id',String(query.groupId))
        if(query.primary)params.set('primary','1')
        if(query.search)params.set('search',query.search)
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
            <Form.Item label={scope} extra={missing?missingRule:mode==='custom:group'?sharedNote:mode==='all'?allNote:mode==='department_tree'?branchNote:undefined}><Select aria-label={scope} value={mode} options={choices} onChange={setMode}/></Form.Item>
            {mode==='selected'&&<Form.Item label={selected} extra={selectedNote}><TreeSelect multiple treeDataSimpleMode treeDefaultExpandAll showSearch={{treeNodeFilterProp:'title'}} maxCount={100} treeData={departmentNodes(departments)} value={ids} onChange={select}/></Form.Item>}
            <Popconfirm title={confirm} onConfirm={submit}><Button type="primary" disabled={missing||(mode==='selected'&&!ids.length)} loading={busy}>{save}</Button></Popconfirm>
            <Button type="link" disabled={busy} onClick={refresh}>{text.refresh}</Button>
        </Form>
        <Alert type="info" title={note}/>
        <Space wrap style={{marginBlock:16}}>
            <Space.Compact>
                <InputNumber min={1} precision={0} placeholder={user} aria-label={user} value={actor} onChange={v=>{setActor(v);setActorName('');setQuery(undefined)}}/>
                <Button onClick={()=>setPicking('actor')}>{chooseActor}</Button>
            </Space.Compact>
            {actorName&&<Tag>{actorName}</Tag>}
            {directory.can_filter_groups&&<Button onClick={()=>setPicking('group')}>{ownerGroup}</Button>}
            {group&&<Tag closable onClose={()=>{setGroup(undefined);setQuery(undefined)}}>{group.name} #{group.id}</Tag>}
            <Select className="scope-organization" allowClear aria-label={ownerOrg} placeholder={ownerOrg} style={{width:210}} showSearch={{optionFilterProp:'label'}} value={organization} options={Array.from(organizations,([value,name])=>({value,label:`${name} #${value}`}))} onChange={v=>{setOrganization(v);setDepartmentId(undefined);setQuery(undefined)}}/>
            <TreeSelect className="scope-department" allowClear aria-label={directDepartment} placeholder={directDepartment} style={{width:230}} treeDataSimpleMode treeDefaultExpandAll showSearch={{treeNodeFilterProp:'title'}} treeData={departmentNodes(departments.filter(d=>!organization||d.organization===organization))} value={departmentId} onChange={v=>{setDepartmentId(v);setQuery(undefined)}}/>
            <Input allowClear aria-label={ownerSearch} placeholder={ownerSearch} value={search} onChange={e=>{setSearch(e.target.value);setQuery(undefined)}}/>
            <Checkbox checked={primary} onChange={e=>{setPrimary(e.target.checked);setQuery(undefined)}}>{primaryOnly}</Checkbox>
            <Button disabled={!actor} onClick={()=>actor&&setQuery({actor,page:1,organization,departmentId,primary,groupId:group?.id,search:search.trim()})}>{preview}</Button>
            <small>{filterNote}</small>
        </Space>
        {picking&&<ScopePicker request={request} group={picking==='group'} onClose={()=>setPicking(undefined)} onSelect={item=>{
            if(picking==='group')setGroup(item)
            else{setActor(item.id);setActorName(item.name)}
            setQuery(undefined);setPicking(undefined)
        }}/>}
        {query&&rows&&<RecordCounts key={query.actor} actor={query.actor} request={request} rule={rule}/>}
        {query&&(error?<Alert type="error" title={error}/>:<Table rowKey="id" loading={!rows} dataSource={rows?.items??[]} pagination={{pageSize:20,showSizeChanger:false,current:query.page,total:rows?.total,onChange:page=>setQuery({...query,page})}} columns={[{title:user,dataIndex:'id'},{title:scope,render:(_,row:Named)=><Tag>{row.name}</Tag>}]}/>)}
    </>
}
