import { useEffect, useState } from 'react'
import { Alert, App, Button, Card, Checkbox, Drawer, Empty, Input, Segmented, Skeleton, Space, Tag } from 'antd'
import { ArrowRightOutlined, PlusOutlined } from '@ant-design/icons'
import { language, moduleText, rowText, text } from './languages'
import { Preview } from './editor'
import type { Request } from './roles'

const labels:Record<typeof language,[string,string,string,string,string,string]>={
    'zh-Hans':['待办事项','待处理','已完成','优先级','普通','紧急'],
    'zh-Hant':['待辦事項','待處理','已完成','優先順序','一般','緊急'],
    en:['My tasks','Pending','Completed','Priority','Normal','Urgent'],
    ja:['タスク','未完了','完了','優先度','通常','緊急'],ko:['내 작업','대기 중','완료','우선순위','보통','긴급'],
    fr:['Mes tâches','En attente','Terminées','Priorité','Normale','Urgente'],de:['Meine Aufgaben','Offen','Erledigt','Priorität','Normal','Dringend'],
    es:['Mis tareas','Pendientes','Completadas','Prioridad','Normal','Urgente'],pt:['Tarefas','Pendentes','Concluídas','Prioridade','Normal','Urgente'],
    it:['Le mie attività','In sospeso','Completate','Priorità','Normale','Urgente'],ru:['Мои задачи','Открытые','Выполненные','Приоритет','Обычный','Срочный'],
    ar:['مهامي','قيد الانتظار','مكتملة','الأولوية','عادية','عاجلة'],hi:['मेरे कार्य','लंबित','पूर्ण','प्राथमिकता','सामान्य','अत्यावश्यक'],
    id:['Tugas saya','Tertunda','Selesai','Prioritas','Normal','Mendesak'],vi:['Việc của tôi','Đang chờ','Đã xong','Ưu tiên','Thường','Khẩn cấp'],
    th:['งานของฉัน','รอดำเนินการ','เสร็จแล้ว','ความสำคัญ','ปกติ','เร่งด่วน'],tr:['Görevlerim','Bekliyor','Tamamlandı','Öncelik','Normal','Acil'],
    nl:['Mijn taken','Open','Voltooid','Prioriteit','Normaal','Dringend'],
}
const [name,pending,done,priority,normal,urgent]=labels[language]
export const taskText={name,pending,done,priority,normal,urgent}
type TaskField={name:string;label:string;options?:[string,string][];disabled_options?:string[];colors?:Record<string,string>}
export function taskFields<T extends TaskField>(fields:T[]):T[]{
    const names:Record<string,string>={title:moduleText.title,content:language==='zh-Hans'?'内容':moduleText.body,priority,status:moduleText.status}
    const choices:Record<string,string>={normal,urgent,pending,done}
    return fields.map(f=>({...f,label:names[f.name]??f.label,options:f.disabled_options?f.options:f.options?.map(([key,value])=>[key,choices[key]??value] as [string,string])}))
}
type Task={id:number;title:string;content?:string|null;priority:'normal'|'urgent';status:'pending'|'done'}
type Props={request:Request;abilities:string[];url:string;label:string;changed:()=>void}

export function TaskCard({request,abilities,url,label,changed,team}:Props&{team?:string}){
    const [status,setStatus]=useState('pending')
    const [rows,setRows]=useState<Task[]>()
    const [priorities,setPriorities]=useState<TaskField>()
    const quick=priorities?.options?.find(([key])=>key==='normal'&&!priorities.disabled_options?.includes(key))
    const badge=(key:string)=><Tag color={priorities?.colors?.[key]??(key==='urgent'?'red':undefined)}>{priorities?.options?.find(([v])=>v===key)?.[1]??taskText[key as Task['priority']]}</Tag>
    const [total,setTotal]=useState(0)
    const [title,setTitle]=useState('')
    const [busy,setBusy]=useState(false)
    const [detail,setDetail]=useState<Task>()
    const [error,setError]=useState('')
    const [revision,reload]=useState(0)
    const {message}=App.useApp()
    const can=(action:string)=>abilities.includes(`todo.${action}`)
    useEffect(()=>{
        let active=true
        setError('');setRows(undefined)
        const params=new URLSearchParams({'filter[status]':status,sort:'-id',per_page:'5'})
        Promise.all([request<Task[]>(`todos?${params}`),request<{fields:TaskField[]}>('schemas/todos')]).then(([r,s])=>{
            if(active){setPriorities(taskFields(s.data.fields).find(f=>f.name==='priority'));setRows(r.data);setTotal(r.meta?.total??r.data.length)}
        }).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[status,revision])
    async function write(task?:Task){
        if(busy)return
        setBusy(true)
        try{
            if(task)await request(`todos/${task.id}`,'PATCH',{status:task.status==='done'?'pending':'done'})
            else{
                await request('todos','POST',{title:title.trim(),priority:'normal',status:'pending'})
                setTitle('');setStatus('pending')
            }
            reload(v=>v+1);changed();message.success(rowText.success)
        }catch(e){message.error((e as Error).message)}finally{setBusy(false)}
    }
    async function view(task:Task){
        setBusy(true)
        try{setDetail((await request<Task>(`todos/${task.id}`)).data)}
        catch(e){message.error((e as Error).message)}finally{setBusy(false)}
    }
    function editor(id:number|'new'){
        const full=new URL(url,location.origin)
        full.searchParams.set('edit',String(id))
        return full.href
    }
    return <Card className="task-card" title={label} extra={<Space>
            {team&&<a href={team}>{language==='zh-Hans'?'分配给我':language==='zh-Hant'?'分配給我':'Assigned to me'}</a>}
            <a className="more" href={url}>{rowText.records} <ArrowRightOutlined/></a>
        </Space>}>
        <div className="task-filter"><Segmented disabled={busy} value={status} onChange={setStatus} options={[
            {value:'pending',label:pending},{value:'done',label:done},
        ]}/>{rows&&<strong>{total}</strong>}</div>
        {can('create')&&!quick&&priorities&&<Button href={editor('new')}>{rowText.create} · {label}</Button>}
        {can('create')&&quick&&<form className="task-create" onSubmit={e=>{e.preventDefault();if(title.trim())void write()}}>
            <Input value={title} disabled={busy} maxLength={160} onChange={e=>setTitle(e.target.value)} aria-label={moduleText.title} placeholder={moduleText.title}/>
            <Button type="primary" htmlType="submit" disabled={busy||!title.trim()} icon={<PlusOutlined/>} aria-label={rowText.create}/>
            <Button href={editor('new')} disabled={busy}>{rowText.create} · {label}</Button>
        </form>}
        {error?<Alert type="error" title={error} action={<Button onClick={()=>reload(v=>v+1)}>{text.retry}</Button>}/>:
            !rows?<Skeleton active paragraph={{rows:2}}/>:!rows.length?<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>:
            rows.map(task=><div className="task-row" key={task.id}>
                {can('update')&&<Checkbox disabled={busy} checked={task.status==='done'} aria-label={`${task.status==='done'?pending:done} · ${task.title}`} onChange={()=>write(task)}/>}
                {can('view')?<button type="button" disabled={busy} onClick={()=>view(task)}>{task.title}</button>:<span>{task.title}</span>}
                {(task.priority==='urgent'||priorities?.disabled_options)&&badge(task.priority)}
            </div>)}
        <Drawer open={!!detail} title={detail?.title} onClose={()=>setDetail(undefined)} extra={can('update')&&detail&&<Button href={editor(detail.id)}>{rowText.edit}</Button>}>
            {detail&&<><Space><Tag>{taskText[detail.status]}</Tag>{badge(detail.priority)}</Space><Preview value={detail.content??''}/></>}
        </Drawer>
    </Card>
}
