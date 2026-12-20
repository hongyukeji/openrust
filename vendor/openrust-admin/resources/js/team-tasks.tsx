import { useEffect, useState } from 'react'
import { Alert, App, Button, Card, Drawer, Empty, Form, Input, InputNumber, Pagination, Segmented, Select, Skeleton, Space, Tag } from 'antd'
import { language, moduleText, rowText, text } from './languages'
import { taskText } from './tasks'
import type { Request } from './roles'

const [name,received,sent,issue,issuer,assignee,deadline,overdue,remind,reassign,revoke,revoked,result,complete,reminded,search]=language==='zh-Hans'
    ? ['团队待办','分配给我','我派发的','派发任务','派发人','负责人','期限','已逾期','催办','改派','撤销任务','已撤销','完成情况','提交结果','最近催办','按姓名查找同部门成员']
    :language==='zh-Hant'
    ? ['團隊待辦','分配給我','我派發的','派發任務','派發人','負責人','期限','已逾期','催辦','改派','撤銷任務','已撤銷','完成情況','提交結果','最近催辦','依姓名尋找同部門成員']
    : ['Team tasks','Assigned to me','Sent by me','Assign task','Assigned by','Assignee','Due','Overdue','Remind','Reassign','Revoke task','Revoked','Result','Submit result','Last reminder','Find a colleague by name']

type Task={id:number;title:string;content:string;issuer_id:number;assignee_id:number;priority:'normal'|'urgent';due_at:number;reminded_at:number;status:'pending'|'done'|'revoked';overdue:boolean;revision:number;result:string}
type Edit={action:'create'}|{action:'remind'|'reassign'|'revoke'|'complete';task:Task}
const actionNames={create:issue,remind,reassign,revoke,complete}
const statusNames={pending:taskText.pending,done:taskText.done,revoked,overdue}
const when=(unix:number)=>new Date(unix*1000).toLocaleString()

function MemberPicker({request,value,onChange}:{request:Request;value?:number;onChange?:(value:number)=>void}){
    const [filter,setFilter]=useState('')
    const [members,setMembers]=useState<{id:number;name?:string}[]>([])
    const [page,setPage]=useState(1)
    const [total,setTotal]=useState(0)
    const [error,setError]=useState('')
    useEffect(()=>{
        let active=true
        setMembers([])
        setError('')
        const timer=setTimeout(()=>request<{id:number;name?:string}[]>('team-tasks/members?page='+page+(filter.trim()?'&name='+encodeURIComponent(filter.trim()):'')).then(r=>{
            if(active){setMembers(r.data);setTotal(r.meta!.total)}
        }).catch(e=>{if(active)setError(e.message)}),200)
        return ()=>{active=false;clearTimeout(timer)}
    },[filter,page,request])
    return <>
        <Select value={value} onChange={onChange} placeholder={search}
            showSearch={{filterOption:false,onSearch:q=>{setPage(1);setFilter(q)}}}
            options={members.map(m=>({label:(m.name??'')+' #'+m.id,value:m.id}))}/>
        {total>20&&<Pagination simple pageSize={20} total={total} current={page} onChange={setPage} showSizeChanger={false}/>}
        {error&&<Alert type="error" title={error}/>}
    </>
}

export function TeamTasks({request,canDispatch}:{request:Request;canDispatch:boolean}){
    const {message}=App.useApp()
    const [outgoing,setOutgoing]=useState(false)
    const [status,setStatus]=useState<string>()
    const [peer,setPeer]=useState<number>()
    const [page,setPage]=useState(1)
    const [serial,reload]=useState(0)
    const [rows,setRows]=useState<Task[]>()
    const [total,setTotal]=useState(0)
    const [error,setError]=useState('')
    const [edit,setEdit]=useState<Edit>()
    const [busy,setBusy]=useState(false)
    const path=outgoing?'team-tasks':'me/team-tasks'
    const field=outgoing?'assignee_id':'issuer_id'
    useEffect(()=>{
        let active=true
        const params=new URLSearchParams({page:String(page)})
        if(status)params.set('status',status)
        if(peer)params.set(field,String(peer))
        setRows(undefined);setError('')
        request<Task[]>(path+'?'+params).then(r=>{
            if(!active)return
            if(page>1&&!r.data.length){setPage(1);return}
            setRows(r.data);setTotal(r.meta!.total)
        }).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[path,field,status,peer,page,serial,request])
    async function submit(values:Record<string,string>){
        if(!edit||busy)return
        setBusy(true)
        try{
            if(edit.action==='create'){
                await request(path,'POST',{...values,due_at:Math.floor(Date.parse(values.due_at)/1000)})
                setPage(1);setStatus(undefined);setPeer(undefined)
            }else await request(path+'/'+edit.task.id,'PATCH',{...values,action:edit.action,revision:edit.task.revision})
            message.success(rowText.success);setEdit(undefined);reload(v=>v+1)
        }catch(e){
            message.error((e as Error).message)
            if([403,404,409].includes((e as {status?:number}).status??0)){setEdit(undefined);reload(v=>v+1)}
        }finally{setBusy(false)}
    }
    return <Card title={name} extra={<Button onClick={()=>reload(v=>v+1)}>{text.refresh}</Button>}>
        <Space orientation="vertical" size="middle" style={{width:'100%'}}>
            {canDispatch&&<Segmented options={[received,sent]} value={outgoing?sent:received} onChange={v=>{setOutgoing(v===sent);setPeer(undefined);setStatus(undefined);setPage(1)}}/>}
            <Space wrap>
                <InputNumber aria-label={outgoing?assignee:issuer} placeholder={outgoing?assignee:issuer} min={1} precision={0} value={peer??null} style={{width:145}} onChange={n=>{setPeer(n??undefined);setPage(1)}}/>
                <Select allowClear aria-label={moduleText.status} placeholder={moduleText.status} value={status} onChange={s=>{setStatus(s);setPage(1)}} style={{width:136}}
                    options={Object.entries(statusNames).map(([value,label])=>({value,label}))}/>
                {outgoing&&<Button type="primary" onClick={()=>setEdit({action:'create'})}>{issue}</Button>}
            </Space>
            {error?<Alert type="error" title={error} action={<Button onClick={()=>reload(v=>v+1)}>{text.retry}</Button>}/>:!rows?<Skeleton active/>:!rows.length?<Empty/>:
                rows.map(t=><Card key={t.id} size="small" data-task={t.id} style={{overflowWrap:'anywhere'}}>
                    <Space wrap>
                        <strong>{t.title}</strong><Tag color={t.overdue?'red':undefined}>{statusNames[t.status]}</Tag>
                        {t.overdue&&<Tag color="error">{overdue}</Tag>}
                        {t.priority==='urgent'&&<Tag color="orange">{taskText.urgent}</Tag>}
                    </Space>
                    <p>{issuer} #{t.issuer_id} · {assignee} #{t.assignee_id} · {deadline} {when(t.due_at)}</p>
                    {t.reminded_at>0&&<p>{reminded} {when(t.reminded_at)}</p>}
                    {t.content&&<details><summary>{moduleText.body}</summary><p style={{whiteSpace:'pre-wrap'}}>{t.content}</p></details>}
                    {t.result&&<p style={{whiteSpace:'pre-wrap'}}>{result} · {t.result}</p>}
                    {t.status==='pending'&&<Space wrap>{outgoing?<><Button onClick={()=>setEdit({task:t,action:'remind'})}>{remind}</Button>
                        <Button onClick={()=>setEdit({task:t,action:'reassign'})}>{reassign}</Button>
                        <Button danger onClick={()=>setEdit({task:t,action:'revoke'})}>{revoke}</Button></>:
                        <Button type="primary" onClick={()=>setEdit({task:t,action:'complete'})}>{complete}</Button>}</Space>}
                </Card>)}
            {rows&&total>20&&<Pagination current={page} onChange={setPage} total={total} pageSize={20} showSizeChanger={false}/>}
        </Space>
        <Drawer title={edit&&actionNames[edit.action]} open={!!edit} onClose={()=>{if(!busy)setEdit(undefined)}}>
            {edit&&<Form layout="vertical" onFinish={submit} initialValues={edit.action==='create'?{content:'',priority:'normal'}:{}}>
                {edit.action==='create'?<>
                    <Form.Item name="title" label={moduleText.title} rules={[{required:true,whitespace:true}]}><Input maxLength={160}/></Form.Item>
                    <Form.Item name="content" label={moduleText.body}><Input.TextArea maxLength={20000} rows={4}/></Form.Item>
                    <Form.Item name="priority" label={taskText.priority}><Select options={['normal','urgent'].map((value,i)=>({value,label:i?taskText.urgent:taskText.normal}))}/></Form.Item>
                    <Form.Item name="due_at" label={deadline} rules={[{required:true}]}><Input type="datetime-local"/></Form.Item>
                </>:<p>{edit.task.title}</p>}
                {(edit.action==='create'||edit.action==='reassign')&&<Form.Item name="assignee_id" label={assignee} rules={[{required:true}]}><MemberPicker request={request}/></Form.Item>}
                {edit.action==='complete'&&<Form.Item label={result} name="result" rules={[{required:true,whitespace:true}]}><Input.TextArea rows={4} maxLength={20000}/></Form.Item>}
                <Button type="primary" htmlType="submit" loading={busy}>{rowText.confirm}</Button>
            </Form>}
        </Drawer>
    </Card>
}
