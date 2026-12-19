import {useEffect,useState} from 'react'
import {Alert,App,Button,Card,Drawer,Form,Input,Modal,Popconfirm,Segmented,Select,Space,Switch,Table,Tag,TreeSelect} from 'antd'
import {directoryText,language,rowText,sections,text} from './languages'
import {assignmentNodes,type Catalog} from './organization'
import type {Request} from './roles'

type Group={id:number;name:string;code:string;description:string;enabled:boolean;members:number}
type User={id:number;name:string}
const base='roles/groups'
const [memberId,move,target,moveNote]=language==='zh-Hans'?['成员 ID','迁移成员','目标分组','如果任一成员已在目标组，整批取消。']:language==='zh-Hant'?['成員 ID','遷移成員','目標分組','如果任一成員已在目標組，整批取消。']:['Member ID','Move members','Destination group','If any member already belongs to the destination, nobody moves.']
const [name,code,description,enabled,disabled,attach,detach,search,conflict,all,note]=language==='zh-Hans'?
    ['分组名称','标识','说明','启用','停用','加入成员','移出成员','姓名或 ID','标识冲突或成员已变更，请刷新后重试','全部','分组不授予后台权限。停用后仍可移出成员，清空成员后可删除分组。']:language==='zh-Hant'?
    ['分組名稱','識別碼','說明','啟用','停用','加入成員','移出成員','姓名或 ID','識別碼衝突或成員已變更，請重新整理','全部','分組不授予後台權限。停用後仍可移出成員，清空成員後可刪除分組。']:
    ['Group name','Code','Description','Enabled','Disabled','Add members','Remove members','Name or ID','Duplicate code or membership changed. Refresh and retry.','All','Groups grant no access. Disabled groups allow removals. Empty a group before deleting it.']
const failure=(e:unknown)=>(e as {status:number}).status===409?conflict:(e as Error).message
const stale=language==='zh-Hans'?'分组已变更或标识重复，请核对后重试。':language==='zh-Hant'?'分組已變更或識別碼重複，請核對後重試。':'Group changed or duplicate code. Check the latest values and retry.'

const [clearSelection,selectionLimit]=language==='zh-Hans'?['清空勾选','跨页最多勾选 100 人，更换筛选将清空勾选。']:language==='zh-Hant'?['清除勾選','跨頁最多勾選 100 人，變更篩選會清除勾選。']:['Clear selection','Select up to 100 people across pages. Changing filters clears the selection.']

export function UserGroups({request,organization}:{request:Request;organization:boolean}){
    const {message}=App.useApp()
    const [groups,setGroups]=useState<Group[]>()
    const [revision,refresh]=useState(0)
    const [error,setError]=useState('')
    const [busy,setBusy]=useState(false)
    const [editing,edit]=useState<Partial<Group>>()
    const [group,open]=useState<Group>()
    const [query,filter]=useState('')
    const [member,setMember]=useState('')
    const [status,setStatus]=useState(all)
    const [page,setPage]=useState(1)
    const [size,setSize]=useState(20)
    const [total,setTotal]=useState(0)
    useEffect(()=>{
        let active=true
        setError('')
        setGroups(undefined)
        const params=new URLSearchParams({page:String(page),per_page:String(size)})
        if(member)params.set('member_id',member)
        if(query)params.set('search',query)
        if(status!==all)params.set('enabled',status===enabled?'1':'0')
        request<Group[]>(`${base}?${params}`).then(r=>{
            if(!active)return
            const count=r.meta?.total??0
            setTotal(count)
            if(!r.data.length&&page>1){setPage(Math.max(1,Math.ceil(count/size)));return}
            setGroups(r.data)
        }).catch(e=>{if(active)setError(failure(e))})
        return ()=>{active=false}
    },[revision,member,query,status,page,size])
    async function save(id?:number,values?:Partial<Group>){
        setBusy(true)
        try{
            const original=id&&values&&editing?{name:editing.name,code:editing.code,description:editing.description,enabled:editing.enabled}:undefined
            await request(id?`${base}/${id}`:base,!values?'DELETE':id?'PUT':'POST',original?{...values,original}:values)
            if(!id)setPage(1)
            edit(undefined);refresh(n=>n+1)
        }catch(e){
            if((e as {status:number}).status===409){message.error(stale);refresh(n=>n+1)}
            else message.error(failure(e))
        }finally{setBusy(false)}
    }
    return <Card className="user-groups">
        <Space wrap style={{marginBottom:16}}>
            <Input.Search allowClear maxLength={100} placeholder={`${name} / ${code}`} onSearch={v=>{filter(v.trim());setPage(1)}}/>
            <Input.Search allowClear inputMode="numeric" maxLength={19} placeholder={memberId} onSearch={v=>{setMember(v.trim());setPage(1)}}/>
            <Segmented options={[all,enabled,disabled]} value={status} onChange={v=>{setStatus(v);setPage(1)}}/>
            <Button type="primary" onClick={()=>edit({enabled:true})}>{rowText.create}</Button>
            <Button onClick={()=>refresh(n=>n+1)}>{text.refresh}</Button>
        </Space>
        {error&&<Alert type="error" title={error}/>}
        <Table<Group> rowKey="id" loading={!groups&&!error} dataSource={groups} scroll={{x:'max-content'}} pagination={{current:page,pageSize:size,total,showSizeChanger:true,pageSizeOptions:[10,20,50,100],onChange:(p,s)=>{setPage(s===size?p:1);setSize(s)}}} columns={[
            {title:name,dataIndex:'name'},{title:code,dataIndex:'code'},{title:description,dataIndex:'description',width:260,ellipsis:true},
            {title:enabled,render:(_,g)=><Tag color={g.enabled?'success':'default'}>{g.enabled?enabled:disabled}</Tag>},
            {title:sections.members,render:(_,g)=><Button type="link" onClick={()=>open(g)}>{sections.members} ({g.members})</Button>},
            {render:(_,g)=><Space><Button type="link" onClick={()=>edit(g)}>{rowText.edit}</Button>
                <Popconfirm title={`${rowText.remove} · ${g.name}`} onConfirm={()=>save(g.id)}><Button danger type="link" disabled={busy||g.members>0}>{rowText.remove}</Button></Popconfirm></Space>},
        ]}/>
        <small>{note}</small>
        {editing&&<Modal open title={editing.id?rowText.edit:rowText.create} onCancel={()=>edit(undefined)} confirmLoading={busy} okButtonProps={{htmlType:'submit',form:'group-form'}}>
            <Form id="group-form" layout="vertical" initialValues={editing} onFinish={values=>save(editing.id,values)}>
                <Form.Item label={name} name="name" rules={[{required:true,whitespace:true}]}><Input maxLength={100}/></Form.Item>
                <Form.Item label={code} name="code" rules={[{required:true,pattern:/^[a-zA-Z0-9_-]+$/}]}><Input maxLength={64}/></Form.Item>
                <Form.Item label={description} name="description"><Input.TextArea maxLength={500}/></Form.Item>
                <Form.Item label={enabled} name="enabled" valuePropName="checked"><Switch/></Form.Item>
            </Form>
        </Modal>}
        {group&&<Members group={group} request={request} organization={organization} close={()=>open(undefined)} changed={()=>refresh(n=>n+1)}/>}
    </Card>
}

function Members({group,request,organization,close,changed}:{group:Group;request:Request;organization:boolean;close:()=>void;changed:()=>void}){
    const {message}=App.useApp()
    const [org,setOrg]=useState<Catalog>()
    const [assignment,setAssignment]=useState<string>()
    const [targets,setTargets]=useState<Group[]>([])
    const [destination,setDestination]=useState<number>()
    const [adding,setAdding]=useState(false)
    const [term,setTerm]=useState('')
    const [page,setPage]=useState(1)
    const [checked,check]=useState<number[]>([])
    function select(ids:number[]){
        if(ids.length>100){message.warning(selectionLimit);return}
        check(ids)
    }
    const [data,setData]=useState<{rows:User[];total:number}>()
    const [busy,setBusy]=useState(false)
    const [error,setError]=useState('')
    const [revision,refresh]=useState(0)
    const action=adding?attach:detach
    const path=`${base}/${group.id}`
    useEffect(()=>{
        let active=true
        if(organization)request<Catalog>('organization').then(r=>{if(active)setOrg(r.data)}).catch(e=>{if(active)setError(failure(e))})
        return ()=>{active=false}
    },[organization,revision])
    useEffect(()=>check([]),[assignment,term,adding,revision])
    useEffect(()=>{
        let active=true
        setData(undefined);setError('')
        const params=new URLSearchParams({page:String(page),per_page:'20'})
        if(term)params.set('search',term)
        if(assignment)params.set('assignment',assignment)
        request<User[]>(`${path}/${adding?'candidates':'members'}?${params}`).then(r=>{
            if(!active)return
            const total=r.meta?.total??0
            if(page>1&&!r.data.length){setPage(Math.max(1,Math.ceil(total/20)));return}
            setData({rows:r.data,total})
        }).catch(e=>{if(active)setError(failure(e))})
        return ()=>{active=false}
    },[page,term,adding,assignment,revision])
    useEffect(()=>{
        let active=true
        setDestination(undefined);setTargets([])
        if(!adding)request<Group[]>(`${base}?enabled=1`).then(r=>{if(active)setTargets(r.data.filter(g=>g.id!==group.id))}).catch(e=>{if(active)setError(failure(e))})
        return ()=>{active=false}
    },[adding,revision,group.id])
    async function apply(transfer=false){
        setBusy(true)
        try{
            if(transfer)await request(`${path}/transfer/${destination}`,'POST',{ids:checked})
            else await request(`${path}/members`,adding?'PUT':'DELETE',{ids:checked})
            changed();setPage(1);refresh(n=>n+1)
        }catch(e){setError(failure(e))}finally{setBusy(false)}
    }
    return <Drawer open title={group.name} size={560} onClose={close}>
        <Space wrap style={{marginBottom:16}}>
            <Segmented disabled={busy} value={adding?attach:sections.members} options={group.enabled?[sections.members,attach]:[sections.members]} onChange={v=>{setAdding(v===attach);setPage(1);setTerm('')}}/>
            <Input.Search key={action} disabled={busy} allowClear placeholder={search} onSearch={v=>{setTerm(v.trim());setPage(1)}}/>
            {organization&&org&&<TreeSelect className="group-org-filter" style={{width:220}} disabled={busy} allowClear showSearch={{treeNodeFilterProp:'title'}} treeDataSimpleMode treeData={assignmentNodes(org)} aria-label={directoryText.assignments} placeholder={directoryText.assignments} value={assignment} onChange={v=>{setAssignment(v);setPage(1)}}/>}
            <Popconfirm title={`${action} (${checked.length})`} onConfirm={()=>apply()}><Button type="primary" danger={!adding} disabled={!checked.length} loading={busy}>{action} ({checked.length})</Button></Popconfirm>
            {!adding&&targets.length>0&&<>
                <Select className="group-destination" showSearch={{optionFilterProp:'label'}} aria-label={target} placeholder={target} style={{width:210}} disabled={busy} value={destination} onChange={setDestination} options={targets.map(g=>({value:g.id,label:`${g.name} (${g.code})`}))}/>
                <Popconfirm title={`${group.name} → ${targets.find(g=>g.id===destination)?.name} (${checked.length})`} description={moveNote} onConfirm={()=>apply(true)}><Button disabled={!destination||!checked.length||busy}>{move}</Button></Popconfirm>
            </>}
        </Space>
        <div><small>{selectionLimit}</small> {!!checked.length&&<Button type="link" disabled={busy} onClick={()=>check([])}>{clearSelection}</Button>}</div>
        {error&&<Alert type="error" title={error} action={<Button onClick={()=>refresh(n=>n+1)}>{text.retry}</Button>}/>}
        <Table<User> rowKey="id" loading={busy||(!data&&!error)} dataSource={data?.rows??[]} pagination={{current:page,pageSize:20,total:data?.total,showSizeChanger:false,onChange:setPage}}
            rowSelection={{preserveSelectedRowKeys:true,selectedRowKeys:checked,onChange:keys=>select(keys.map(Number))}} columns={[{title:'ID',dataIndex:'id'},{title:sections.members,dataIndex:'name'}]}/>
    </Drawer>
}
