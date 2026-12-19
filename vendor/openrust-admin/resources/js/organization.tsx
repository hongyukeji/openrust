import { directoryText as directoryLabels, language, rowText, text, treeText } from './languages'
import { useEffect, useState, type ReactElement } from 'react'
import { Alert, App, Button, Card, Drawer, Form, Input, InputNumber, Popconfirm, Select, Space, Table, Tabs, Tag, TreeSelect } from 'antd'
import { ProTable } from '@ant-design/pro-components'
import type { Request } from './roles'

type Item = { id: number; name: string; organization_id?:number; department_id?:number; parent_id?:number; members?:number; sort_order?:number; leader_id?:number; leader_name?:string|null; enabled?:boolean; is_default?:boolean; code?:string; shared_organization_id?:number }
const [defaultLabel,makeDefault,defaultNote,defaultConflict,sharedPosition,codeLabel]=language==='zh-Hans'?
    ['默认','设为默认','仅改变新增时的预选组织，现有部门、任职和权限保持不变。','默认组织或目标状态已变化，请核对后重试。','组织共享岗位','组织编码']:language==='zh-Hant'?
    ['預設','設為預設','僅變更新增時的預選組織，現有部門、任職和權限保持不變。','預設組織或目標狀態已變更，請核對後重試。','組織共用職位','組織編碼']:
    ['Default','Make default','Only the initial selection changes. Existing departments, assignments and permissions stay in place.','The default or target status changed. Review and retry.','Shared position','Organization code']
const [statusLabel,enabledLabel,disabledLabel,enable,disable,disableHint]=language==='zh-Hans'?
    ['部门状态','已启用','已停用','启用','停用','请先移走下级部门、解除负责人和任职，并移除指定部门权限引用。岗位定义会保留。']:language==='zh-Hant'?
    ['部門狀態','已啟用','已停用','啟用','停用','請先移走下級部門、解除負責人和任職，並移除指定部門權限引用。職位定義會保留。']:
    ['Department status','Enabled','Disabled','Enable','Disable','Move subdepartments, clear the lead and assignments, and remove explicit data scope references first. Position definitions are kept.']
const [leaderLabel,setLeaderLabel,clearLeader,sortLabel,leaderHint,changed]=language==='zh-Hans'?
    ['负责人','设为负责人','解除负责人','排序','负责人须在本部门任职。撤销最后一个岗位前请先交接。','负责人已变更，请核对后重试。']:language==='zh-Hant'?
    ['負責人','設為負責人','解除負責人','排序','負責人須在本部門任職。移除最後一個職位前請先交接。','負責人已變更，請核對後重試。']:
    ['Department lead','Make lead','Remove lead','Sort order','The lead must hold a position here. Reassign or remove the lead before removing their last position.','The lead changed. Review the latest assignment and retry.']
const rosterLabel=language==='zh-Hans'?'直属成员':language==='zh-Hant'?'直屬成員':'Direct members'
const [companyLead,companyRoster,companyLeadHint]=language==='zh-Hans'?
    ['组织负责人','组织成员','负责人须在本组织任一部门任职。撤销本组织最后一项任职前请先交接。']:language==='zh-Hant'?
    ['組織負責人','組織成員','負責人須在本組織任一部門任職。移除本組織最後一項任職前請先交接。']:
    ['Organization lead','Organization members','Choose a member from any department here. Hand over the lead before removing their last position in this organization.']
const superior=language==='zh-Hans'?'上级部门':language==='zh-Hant'?'上級部門':'Parent department'
const topLevel=language==='zh-Hans'?'顶级部门':language==='zh-Hant'?'頂層部門':'Top level'
const addChild=language==='zh-Hans'?'添加子部门':language==='zh-Hant'?'新增子部門':'Add subdepartment'
const [nameHint,departmentConflict]=language==='zh-Hans'?
    ['同一上级下的部门不能重名，已停用的部门也占用名称。','请检查同级重名或上级停用。跨组织移动前须先移走下级、调整任职并解除指定部门授权。']:language==='zh-Hant'?
    ['同一上級下的部門不能重名，已停用的部門也占用名稱。','請檢查同層重名或上級停用。跨組織移動前須先移走下級、調整任職並解除指定部門授權。']:
    ['Department names must be unique under the same parent, including disabled departments.','Check for a duplicate name or a disabled parent. Before moving across organizations, move subdepartments and remove assignments and explicit data scopes.']
export type Assignment = { department: number; position: number; primary?:boolean }
type Member = Item & {assignments:Assignment[]}
export type Catalog = { companies:Item[]; departments: Item[]; positions: Item[] }
type Directory = Catalog & { assignments: Assignment[] }
const labels = { companies:treeText.company, departments: directoryLabels.department, positions: directoryLabels.position }
type Kind = keyof typeof labels
const [companyStatus,positionStatus,companyHint,positionHint]=language==='zh-Hans'?
    ['组织状态','岗位状态','请先移走所有部门，包括已停用的部门。','请先调整该岗位的所有任职。']:language==='zh-Hant'?
    ['組織狀態','職位狀態','請先移走所有部門，包括已停用的部門。','請先調整此職位的所有任職。']:
    ['Organization status','Position status','Move all departments first, including disabled ones.','Reassign all members of this position first.']
const statusLabels={companies:companyStatus,departments:statusLabel,positions:positionStatus}
const disableHints={companies:companyHint,departments:disableHint,positions:positionHint}
const [positionCode,positionHelp,positionConflict]=language==='zh-Hans'?
    ['岗位编码','留空自动生成。自定义编码全站唯一，可用英文字母、数字、下划线和短横线，保存为小写，不能以 pos- 开头。','请检查岗位编码是否重复、同部门是否重名，或是否仍有任职阻止调动。']:language==='zh-Hant'?
    ['職位編碼','留空自動產生。自訂編碼全站唯一，可用英文字母、數字、底線和連字號，儲存為小寫，不能以 pos- 開頭。','請檢查職位編碼是否重複、同部門是否重名，或是否仍有任職阻止調動。']:
    ['Position code','Leave blank for an automatic code. Custom codes are unique across the site. Use letters A–Z, digits, underscores or hyphens. Codes are stored in lowercase. The pos- prefix is reserved.','Check for a duplicate code, a duplicate name in this department or assignments that prevent the move.']

export function companyLabel(item:Item){
    return item.is_default!=null&&item.code==='default'&&item.name==='默认组织'?treeText.unassigned:item.name
}
const options=(items:Item[])=>items.map(i=>({value:i.id,label:companyLabel(i)}))
export function assignmentNodes(org:Catalog){
    const node=(id:string,title:string,pId:string|null=null)=>({id,title,value:id,pId})
    return [
        ...org.companies.map(c=>node(`companies:${c.id}`,companyLabel(c))),
        ...org.departments.map(d=>node(`departments:${d.id}`,d.name,d.parent_id?`departments:${d.parent_id}`:d.organization_id?`companies:${d.organization_id}`:null)),
        ...org.positions.map(p=>node(`positions:${p.id}`,`${directoryLabels.position} · ${p.name}`,p.department_id?`departments:${p.department_id}`:p.shared_organization_id?`companies:${p.shared_organization_id}`:null)),
    ]
}
const [primaryLabel,secondaryLabel,setPrimary,clearPrimary,primaryHint,primaryConflict]=language==='zh-Hans'?
    ['主职','兼任','设为主职','取消主职','主职仅标记主要任职，所有任职仍参与部门权限计算。','主职或任职已变化，请核对后重试。']:language==='zh-Hant'?
    ['主職','兼任','設為主職','取消主職','主職只標記主要任職，所有任職仍參與部門權限計算。','主職或任職已變更，請核對後重試。']:
    ['Primary','Additional','Make primary','Clear primary','This marks the main position. All assignments still count toward department access.','Assignments changed. Review the current primary position and retry.']
export function AssignmentLabel({job,jobs}:{job:Assignment;jobs:Assignment[]}){
    if(job.primary)return <Tag color="blue" className="primary-job">{primaryLabel}</Tag>
    return jobs.some(j=>j.primary)?<Tag>{secondaryLabel}</Tag>:null
}
export function assignmentConflict(path:string){return path.endsWith('/primary')?primaryConflict:transferConflict}
export function organizationPaths(directory?:Catalog){
    const companyName=(id?:number)=>{
        const item=directory?.companies.find(i=>i.id===id)
        return item?companyLabel(item):id?`#${id}`:'—'
    }
    const byId=new Map(directory?.departments.map(d=>[d.id,d]))
    const chain=(id?:number)=>{
        const result:Item[]=[]
        const seen=new Set<number>()
        while(id&&!seen.has(id)){
            const item=byId.get(id)
            if(!item)break
            seen.add(id);result.unshift(item);id=item.parent_id
        }
        return result
    }
    const departmentPath=(id?:number)=>{
        const path=chain(id)
        return [companyName(path[0]?.organization_id),...path.map(d=>d.name)].join(' / ')
    }
    return {companyName,chain,departmentPath}
}
const [transferLabel,cancelTransfer,transferImpact,transferConflict]=language==='zh-Hans'?
    ['调岗','取消调岗','将替换这项任职，其他任职保留。依赖部门的访问权限会立即重新计算。','请核对原任职、目标岗位和负责人交接情况。']:language==='zh-Hant'?
    ['調職','取消調職','將取代這項任職，保留其他任職。依部門判定的存取權限會立即重新計算。','請核對原任職、目標職位和負責人交接情況。']:
    ['Transfer','Cancel transfer','This replaces one position and keeps all others. Department access is recalculated immediately.','Check the original assignment, destination and any lead handover.']
export function AssignmentEditor({user,directory,saving,save}:{user:Item;directory:Directory;saving:boolean;save:(path:string,method:string,body?:unknown)=>Promise<void>}){
    const {modal}=App.useApp()
    const [moving,setMoving]=useState<Assignment>()
    const {departmentPath}=organizationPaths(directory)
    const [assignmentForm]=Form.useForm()
    const companies=directory.companies.filter(c=>c.enabled)
    const preferred=companies.find(c=>c.is_default)
    const company=Form.useWatch('company',assignmentForm)
    const department=Form.useWatch('department',assignmentForm)
    const assignment = (row: Assignment) => `members/${user?.id}/${row.department}/${row.position}`
    const describe=(row:Assignment)=>`${departmentPath(row.department)} · ${directory.positions.find(p=>p.id===row.position)?.name??'#'+row.position}`
    const primary=directory.assignments.find(row=>row.primary)
    const keyOf=(row?:Assignment)=>row?{department:row.department,position:row.position}:null
    function choose(row?:Assignment){
        assignmentForm.resetFields()
        setMoving(row)
        if(row)assignmentForm.setFieldsValue({company:directory.departments.find(d=>d.id===row.department)?.organization_id,department:row.department})
    }
    function submit(row:Assignment & {company:number}){
        if(!moving)return save(assignment(row),'PUT')
        modal.confirm({title:`${transferLabel} · ${user.name}`,okText:transferLabel,
            content:<><p>{describe(moving)} → {describe(row)}</p><p>{transferImpact}</p></>,
            onOk:async()=>{
                await save(assignment(moving),'PATCH',{organization:row.company,department:row.department,position:row.position})
                choose()
            },
        })
    }
    return <div className="assignment-editor">
        {directory.companies.some(c=>c.leader_id===user.id)&&<Alert type="info" title={companyLeadHint}/>}
        {directory.departments.some(d=>d.leader_id===user.id)&&<Alert type="info" title={leaderHint}/>}
        {moving&&<Alert type="info" title={`${transferLabel} · ${describe(moving)}`} />}
        <Form form={assignmentForm} clearOnDestroy initialValues={{company:preferred?.id}} layout="vertical" onFinish={submit}>
            <Form.Item name="company" hidden={companies.length===1&&!!preferred} label={labels.companies} rules={[{required:true}]}><Select onChange={()=>assignmentForm.resetFields(['department','position'])} options={options(companies)}/></Form.Item>
            <Form.Item name="department" label={labels.departments} rules={[{required:true}]}><Select disabled={company==null} onChange={()=>assignmentForm.resetFields(['position'])} options={directory.departments.filter(d=>d.enabled!==false&&(d.organization_id??0)===company).map(d=>({value:d.id,label:departmentPath(d.id)}))}/></Form.Item>
            <Form.Item name="position" label={labels.positions} rules={[{required:true}]}><Select disabled={!department} showSearch optionFilterProp="label" options={directory.positions.filter(p=>p.enabled&&(p.department_id===department||(!p.department_id&&p.shared_organization_id===company))).map(p=>({value:p.id,label:`${p.name} · ${p.code}`,disabled:directory.assignments.some(a=>a.department===department&&a.position===p.id)}))}/></Form.Item>
            <Space wrap>
                <Button type="primary" htmlType="submit" loading={saving}>{moving?transferLabel:directoryLabels.assign}</Button>
                {moving&&<Button disabled={saving} onClick={()=>choose()}>{cancelTransfer}</Button>}
            </Space>
        </Form>
        <Table<Assignment> scroll={{x:'max-content'}} rowKey={assignment} dataSource={directory.assignments} columns={[
            {title:`${labels.companies} / ${labels.departments}`,render:(_,r) => departmentPath(r.department)},
            {title:directoryLabels.position,render:(_,r) => <><AssignmentLabel job={r} jobs={directory.assignments}/>{directory.positions.find(p => p.id === r.position)?.name}</>},
            {title:rowText.actions,render:(_,r) => <Space>
                <Popconfirm title={`${r.primary?clearPrimary:setPrimary} · ${user.name}`} description={<><div>{primary&&!r.primary&&`${describe(primary)} → `}{describe(r)}</div>{primaryHint}</>}
                    onConfirm={()=>save(`users/${user.id}/primary`,'PUT',{original:keyOf(primary),primary:r.primary?null:keyOf(r)})}>
                    <Button type="link" disabled={saving||!!moving}>{r.primary?clearPrimary:setPrimary}</Button>
                </Popconfirm>
                <Button type="link" disabled={saving||!!moving} onClick={()=>choose(r)}>{transferLabel}</Button>
                <Popconfirm title={`${directoryLabels.detach} · ${directoryLabels.assignments}`} onConfirm={() => save(assignment(r),'DELETE')}><Button type="link" danger disabled={saving||!!moving}>{directoryLabels.detach}</Button></Popconfirm>
            </Space>},
        ]}/>
    </div>
}

export function Organization({ request, initial, navigate }: { request: Request; initial:string; navigate:(key:string)=>void }) {
    const { message } = App.useApp()
    const [user, setUser] = useState<Item>()
    const [roster,setRoster]=useState<{kind:Kind;item:Item}>()
    const [company,setCompany]=useState<number>()
    const [keyword,setKeyword]=useState('')
    const [status,setStatus]=useState<number>()
    const [department,setDepartment]=useState<number>()
    const [editing, setEditing] = useState<{ kind: Kind; item?: Item; parent?:number; superior?:number }>()
    const [directory, setDirectory] = useState<Directory>()
    const preferred=directory?.companies.find(c=>c.is_default)
    const single=!!preferred&&directory?.companies.length===1
    const [error, setError] = useState('')
    const [saving, setSaving] = useState(false)
    const [version, refresh] = useState(0)
    async function appoint(kind:Kind,item:Item,leader_id:number){
        setSaving(true)
        try {
            await request(`organization/${kind}/${item.id}/leader`,'PUT',{leader_id,original:item.leader_id})
            message.success(rowText.success)
        }catch(e){
            const status=(e as {status:number}).status
            message.error(status===409?changed:status===422?(kind==='companies'?companyLeadHint:leaderHint):(e as Error).message)
        }finally{setRoster(undefined);refresh(v=>v+1);setSaving(false)}
    }
    const {companyName,chain,departmentPath}=organizationPaths(directory)
    useEffect(() => {
        let active = true
        setError('')
        request<Directory>(user ? `organization?user=${user.id}` : 'organization')
            .then(result => { if (active) setDirectory(result.data) })
            .catch(e => { if (active) setError(e.message) })
        return () => { active = false }
    }, [request, user, version])

    async function save(path: string, method: string, body?: unknown) {
        setSaving(true)
        try {
            await request(`organization/${path}`, method, body)
            setEditing(undefined)
            refresh(v => v + 1)
            message.success(rowText.success)
        } catch (e) {
            if((path.startsWith('members/')||path.endsWith('/primary'))&&(e as {status:number}).status===409){message.error(assignmentConflict(path));refresh(v=>v+1)}
            else if(path.endsWith('/default')&&(e as {status:number}).status===409){message.error(defaultConflict);refresh(v=>v+1)}
            else if(editing?.kind==='departments'&&(e as {status:number}).status===409){message.error(departmentConflict);refresh(v=>v+1)}
            else if(editing?.kind==='positions'&&(e as {status:number}).status===409){message.error(positionConflict);refresh(v=>v+1)}
            else message.error(path.endsWith('/status')&&(e as {status:number}).status===409?disableHints[path.split('/')[0] as Kind]:(e as Error).message)
        }
        finally { setSaving(false) }
    }
    function catalog(kind: Kind, parent?:number, manager=0):ReactElement {
        const term=keyword.trim().toLowerCase()
        const flat=kind==='departments'&&!parent&&!manager&&(!!term||status!=null)
        const parents=kind==='positions'?directory?.departments:directory?.companies
        const rows=directory?.[kind].filter(i=>{
            if(parent||manager)return kind==='departments'?i.organization_id===parent&&i.parent_id===manager:i.department_id===parent
            if(!companyLabel(i).toLowerCase().includes(term)&&!i.code?.toLowerCase().includes(term))return false
            if(status!=null&&Number(i.enabled)!==status)return false
            if(kind==='departments')return (!company||i.organization_id===company)&&(flat||!i.parent_id)
            if(kind==='positions')return (!department||i.department_id===department)&&(!company||(i.shared_organization_id||chain(i.department_id)[0]?.organization_id)===company)
            return true
        })
        return <Table<Item> size={parent?'small':'middle'} scroll={{x:'max-content'}} rowKey="id" loading={!directory} dataSource={rows}
            expandable={kind==='positions'||flat?undefined:{expandedRowRender:item=>kind==='companies'?catalog('departments',item.id):<>
                {directory?.departments.some(d=>d.parent_id===item.id)&&catalog('departments',item.organization_id,item.id)}
                {catalog('positions',item.id)}
            </>}}
            title={manager?undefined:() => <Button disabled={!!parent&&parents?.some(d=>d.id===parent&&!d.enabled)} type={parent?'default':'primary'} onClick={() => setEditing({kind,parent})}>{rowText.create} · {labels[kind]}</Button>}
            columns={[
                {title:labels[kind],dataIndex:'name',render:(_,item)=>item.is_default?<Space><span>{companyLabel(item)}</span><Tag className="default-company" color="blue">{defaultLabel}</Tag></Space>:companyLabel(item)},
                ...(kind==='departments'?[]:[{title:kind==='positions'?positionCode:codeLabel,dataIndex:'code'}]),
                {title:statusLabels[kind],render:(_,item)=><Space>{item.enabled?enabledLabel:disabledLabel}
                    <Popconfirm title={`${item.enabled?disable:enable} · ${item.name}`} description={item.enabled?disableHints[kind]:undefined} onConfirm={()=>save(`${kind}/${item.id}/status`,'PUT',{enabled:!item.enabled})}>
                        <Button className={kind==='departments'?'dept-status':'org-status'} type="link" danger={item.enabled} disabled={saving||item.is_default}>{item.enabled?disable:enable}</Button>
                    </Popconfirm></Space>},
                ...(kind==='departments'?[{title:sortLabel,dataIndex:'sort_order'}]:[]),
                ...(kind!=='positions'?[
                    {title:kind==='companies'?companyLead:leaderLabel,render:(_:unknown,item:Item)=>!item.enabled?'—':<Space>
                        <Button type="link" className={kind==='companies'?'company-leader':'department-leader'} onClick={()=>setRoster({kind,item})}>{item.leader_id?`${item.leader_name??'—'} #${item.leader_id}`:setLeaderLabel}</Button>
                        {!!item.leader_id&&<Popconfirm title={`${clearLeader} · ${item.name}`} onConfirm={()=>appoint(kind,item,0)}><Button type="link" danger disabled={saving}>{clearLeader}</Button></Popconfirm>}
                    </Space>},
                ]:[]),
                ...(parent||kind==='companies'?[]:[{title:kind==='departments'&&!flat?labels.companies:`${labels.companies} / ${labels.departments}`,render:(_:unknown,item:Item)=>flat?departmentPath(item.id):kind==='departments'?companyName(item.organization_id):item.shared_organization_id?`${companyName(item.shared_organization_id)} / ${sharedPosition}`:departmentPath(item.department_id)}]),
                {title:kind==='companies'?companyRoster:rosterLabel,render:(_,item)=><Button type="link" className="org-roster-count" onClick={()=>setRoster({kind,item})}>{item.members??0}</Button>},
                {title:rowText.actions,render:(_, item) => <Space>
                    {kind==='companies'&&item.enabled&&!item.is_default&&preferred&&<Popconfirm title={`${makeDefault} · ${item.name}`} description={defaultNote} onConfirm={()=>save(`companies/${item.id}/default`,'PUT',{original:preferred.id})}><Button className="make-default" type="link" disabled={saving}>{makeDefault}</Button></Popconfirm>}
                    {kind==='departments'&&item.enabled&&item.organization_id&&<Button type="link" onClick={()=>setEditing({kind,parent:item.organization_id,superior:item.id})}>{addChild}</Button>}
                    <Button type="link" onClick={() => setEditing({kind,item})}>{rowText.edit}</Button>
                    <Popconfirm title={`${rowText.remove} · ${item.name}`} description={directoryLabels.removeAssignments} onConfirm={() => save(`${kind}/${item.id}`, 'DELETE')}>
                        <Button type="link" danger disabled={saving||item.is_default}>{rowText.remove}</Button>
                    </Popconfirm>
                </Space>},
            ]}/>
    }
    if (error) return <Alert type="error" title={error} action={<Button onClick={() => refresh(v => v + 1)}>{text.retry}</Button>}/>
    return <Card>
        {initial!=='users'&&<Space wrap className="org-filters">
            <Input allowClear placeholder={initial==='positions'?`${directoryLabels.name} / ${positionCode}`:directoryLabels.name} value={keyword} onChange={e=>setKeyword(e.target.value)}/>
            <Select className={initial==='departments'?'dept-status-filter':'org-status-filter'} allowClear style={{width:190}} placeholder={statusLabels[initial as Kind]} value={status} onChange={setStatus} options={[{label:enabledLabel,value:1},{label:disabledLabel,value:0}]}/>
            {initial!=='companies'&&!single&&<Select allowClear showSearch optionFilterProp="label" style={{width:190}} placeholder={labels.companies} value={company} options={options(directory?.companies??[])} onChange={v=>{setCompany(v);setDepartment(undefined)}}/>}
            {initial==='positions'&&<Select allowClear showSearch optionFilterProp="label" style={{width:240}} placeholder={labels.departments} value={department} options={directory?.departments.filter(d=>!company||d.organization_id===company).map(d=>({value:d.id,label:departmentPath(d.id)}))} onChange={setDepartment}/>}
        </Space>}
        <Tabs activeKey={initial} onChange={key=>{setKeyword('');setStatus(undefined);setCompany(undefined);setDepartment(undefined);navigate(key==='departments'?'organization':key==='users'?'@assignments':`@${key}`)}} items={[
            {key:'companies',label:treeText.company,children:catalog('companies')},
            {key:'departments',label:directoryLabels.department,children:catalog('departments')},
            {key:'positions',label:directoryLabels.position,children:catalog('positions')},
            {key:'users',label:directoryLabels.assignments,children:<ProTable<Member> className="assignments-grid" rowKey="id" pagination={{pageSize:20,showSizeChanger:false}} scroll={{x:'max-content'}} params={{version}}
                search={{labelWidth:'auto',defaultCollapsed:false,collapseRender:false,span:{xs:24,sm:24,md:12}}}
                request={async ({current, name,assignment}) => {
                    const search = typeof name === 'string' && name.trim()
                    const query=new URLSearchParams({page:String(current??1),with_assignments:'1'})
                    if(search)query.set('search',search)
                    if(assignment)query.set('assignment',String(assignment))
                    const result = await request<Member[]>(`organization/users?${query}`)
                    return {data:result.data,total:result.meta?.total,success:true}
                }} onRequestError={e => message.error(e.message)} columns={[
                    {title:'ID',dataIndex:'id',search:false},
                    {title:directoryLabels.lookup,dataIndex:'name'},
                    {title:directoryLabels.assignments,dataIndex:'assignment',formItemRender:()=> <TreeSelect className="assignment-tree" allowClear showSearch={{treeNodeFilterProp:'title'}} treeDataSimpleMode treeData={directory?assignmentNodes(directory):[]}/>,
                        render:(_,row)=>row.assignments.length?row.assignments.map(a=><div key={`${a.department}:${a.position}`}><AssignmentLabel job={a} jobs={row.assignments}/>{departmentPath(a.department)} · {directory?.positions.find(p=>p.id===a.position)?.name}</div>):'—'},
                    {title:rowText.actions,valueType:'option',render:(_, item) => <Button type="link" onClick={() => { setDirectory(undefined); setUser(item) }}>{directoryLabels.assign}</Button>},
                ]}/>},
        ]}/>
        <Drawer open={!!editing} title={editing && `${editing.item ? rowText.edit : rowText.create} · ${labels[editing.kind]}`} destroyOnHidden onClose={() => setEditing(undefined)}>
            {editing && <Form layout="vertical" initialValues={editing.item??{organization_id:editing.parent??company??preferred?.id,department_id:editing.parent??department,parent_id:editing.superior??0}} onFinish={values => editing.item ? save(`${editing.kind}/${editing.item.id}`, 'PUT', values) : save(editing.kind,'POST',values)}>
                {editing.kind==='departments'&&<Form.Item noStyle shouldUpdate>{form=><>
                    <Form.Item name="sort_order" label={sortLabel} initialValue={editing.item?undefined:0} rules={[{required:true}]}><InputNumber min={0} max={999999} precision={0}/></Form.Item>
                    <Form.Item hidden={single} name="organization_id" label={labels.companies} rules={[{required:true}]}><Select onChange={()=>form.setFieldValue('parent_id',0)} options={options(directory?.companies.filter(c=>c.enabled)??[])}/></Form.Item>
                    <Form.Item name="parent_id" label={superior}><Select showSearch optionFilterProp="label" options={[{value:0,label:topLevel},...(directory?.departments??[]).filter(d=>d.enabled&&d.organization_id&&d.organization_id===form.getFieldValue('organization_id')&&!chain(d.id).some(a=>a.id===editing.item?.id)).map(d=>({value:d.id,label:departmentPath(d.id)}))]}/></Form.Item>
                </>}</Form.Item>}
                {editing.kind==='positions'&&<Form.Item name="department_id" label={labels.departments} rules={[{required:!editing.item?.shared_organization_id}]}><Select allowClear={!!editing.item?.shared_organization_id} placeholder={editing.item?.shared_organization_id?`${companyName(editing.item.shared_organization_id)} / ${sharedPosition}`:undefined} options={directory?.departments.map(d=>({value:d.id,label:departmentPath(d.id),disabled:!d.enabled}))}/></Form.Item>}
                <Form.Item name="name" label={directoryLabels.name} extra={editing.kind==='departments'?nameHint:undefined} rules={[{required:true, whitespace:true}]}><Input maxLength={100}/></Form.Item>
                {editing.kind==='positions'&&<Form.Item name="code" label={positionCode} extra={positionHelp} rules={[{validator:(_,value?:string)=>{
                    const code=value?.trim().toLowerCase()
                    return !code||code===editing.item?.code||/^(?!pos-)[a-z0-9_-]{1,64}$/.test(code)?Promise.resolve():Promise.reject(new Error(positionHelp))
                }}]}><Input allowClear maxLength={64}/></Form.Item>}
                <Button type="primary" htmlType="submit" loading={saving}>{rowText.save}</Button>
            </Form>}
        </Drawer>
        {roster&&<Drawer open title={`${roster.kind==='departments'?departmentPath(roster.item.id):roster.item.name} · ${roster.kind==='companies'?companyRoster:rosterLabel}`} onClose={()=>setRoster(undefined)}>
            {roster.kind!=='positions'&&<Alert type="info" title={roster.kind==='companies'?companyLeadHint:leaderHint}/>}
            <ProTable<Item> className="org-roster" rowKey="id" pagination={{pageSize:20,showSizeChanger:false}} options={false} search={{labelWidth:'auto',span:24}}
                request={async ({current,name})=>{
                    const params=new URLSearchParams({page:String(current??1)})
                    if(typeof name==='string'&&name.trim())params.set('search',name.trim())
                    const result=await request<Item[]>(`organization/${roster.kind}/${roster.item.id}/members?${params}`)
                    return {data:result.data,total:result.meta?.total,success:true}
                }} onRequestError={e=>message.error(e.message)} columns={[{title:'ID',dataIndex:'id',search:false},{title:directoryLabels.lookup,dataIndex:'name'},
                    {title:roster.kind==='companies'?companyLead:leaderLabel,search:false,hideInTable:roster.kind==='positions',render:(_,row)=>row.id===roster.item.leader_id?(roster.kind==='companies'?companyLead:leaderLabel):
                        <Popconfirm title={`${setLeaderLabel} · ${row.name} #${row.id}`} onConfirm={()=>appoint(roster.kind,roster.item,row.id)}><Button type="link" disabled={saving}>{setLeaderLabel}</Button></Popconfirm>}
                ]}/>
        </Drawer>}
        <Drawer open={!!user} title={`${user?.name} · ${directoryLabels.assignments}`} onClose={() => setUser(undefined)} destroyOnHidden loading={!directory}>
            {directory && user && <>
                <AssignmentEditor user={user} directory={directory} saving={saving} save={save}/>
            </>}
        </Drawer>
    </Card>
}
