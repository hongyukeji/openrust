import {useEffect,useState} from 'react'
import {Alert, Button, Card, Checkbox, Collapse, Drawer, Empty, Form, Input, Modal, Pagination, Popconfirm, Select, Space, Tag} from 'antd'
import {language,rowText,text} from './languages'
import type {Request} from './roles'

const [label,create,edit,draft,published,withdrawn,withdraw,pin,preview,publish,audience,everyone,count,title,body,start,end,failed,all,until,warning,invalid]=language==='zh-Hans'
    ? ['系统公告','新建公告','编辑','草稿','已发布','已撤回','撤回','置顶','预览受众','确认发布','接收部门','所有后台成员','接收人数','标题','正文','生效时间（留空立即）','截止时间','没有可用的接收部门','全部状态','至','仅在发布时确定接收人，以下最多显示十人。','截止时间必须晚于当前时间和生效时间']
    :language==='zh-Hant'
    ? ['系統公告','新增公告','編輯','草稿','已發佈','已撤回','撤回','置頂','預覽受眾','確認發佈','接收部門','所有後台成員','接收人數','標題','內文','生效時間（留空立即）','截止時間','沒有可用的接收部門','全部狀態','至','僅在發佈時確定接收人，以下最多顯示十人。','截止時間必須晚於現在和生效時間']
    : ['Announcements','New announcement','Edit','Draft','Published','Withdrawn','Withdraw','Pinned','Preview audience','Publish','Department','All admin members','Recipients','Title','Body','Start (blank for immediate)','Expires','No eligible departments','All statuses','to','Recipients are fixed at publication. Up to ten are shown.','Expiry must be later than now and the start time']
const states={draft,published,withdrawn}
type Notice={id:number;title:string;content:string;pinned:boolean;starts_at:number;expires_at:number;published_at:number}
type RecordRow=Notice&{revision:number;department_id:number;department_name:string;status:keyof typeof states;recipient_count:number;withdrawn_at:number}
type Preview={revision:number;count:number;sample:{id:number;name?:string}[]}
type Entry={title:string;content:string;pinned:boolean;department_id:number;start:string;end:string}
const when=(seconds:number)=>new Date(seconds*1000).toLocaleString()
const inputTime=(seconds:number)=>seconds?new Date(seconds*1000-new Date(seconds*1000).getTimezoneOffset()*60000).toISOString().slice(0,19):''
const unix=(value:string)=>value?Math.floor(Date.parse(value)/1000):0
function caption(item:Notice){
    return <span style={{overflowWrap:'anywhere'}}>{item.pinned&&<Tag color="blue">{pin}</Tag>}{item.title}</span>
}
function detail(item:Notice){
    return <><small>{item.starts_at?when(item.starts_at):start} {until} {when(item.expires_at)}</small>
        <p style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere'}}>{item.content}</p></>
}

// 公告按当前账号独立刷新。请求失败后不继续显示上次读到的正文。
export function AnnouncementFeed({request}:{request:Request}){
    const [page,select]=useState(1)
    const [items,set]=useState<Notice[]>([])
    const [total,size]=useState(0)
    const [error,fail]=useState('')
    const [attempt,retry]=useState(0)
    useEffect(()=>{
        let active=true
        let timer:number
        async function load(){
            window.clearTimeout(timer)
            try{
                const r=await request<Notice[]>('me/announcements?page='+page)
                if(!active)return
                fail('')
                set(r.data)
                size(r.meta!.total)
                if(page>1&&!r.data.length)select(1)
                const next=Math.min(30000,...r.data.map(n=>n.expires_at*1000-Date.now()))
                timer=window.setTimeout(load,Math.max(1000,next))
            }catch(e){
                if(active){set([]);size(0);fail((e as Error).message)}
            }
        }
        void load()
        const focus=()=>retry(n=>n+1)
        window.addEventListener('focus',focus)
        return ()=>{active=false;window.clearTimeout(timer);window.removeEventListener('focus',focus)}
    },[page,request,attempt])
    if(error)return <Alert type="error" title={error} action={<Button onClick={()=>retry(n=>n+1)}>{text.retry}</Button>}/>
    if(!items.length)return null
    return <Card className="announcement-feed" title={label} extra={<Button onClick={()=>retry(n=>n+1)}>{text.refresh}</Button>}>
        <Collapse ghost items={items.map(item=>({key:item.id,label:caption(item),children:detail(item)}))}/>
        {total>20&&<Pagination simple current={page} pageSize={20} total={total} onChange={select} showSizeChanger={false}/>}
    </Card>
}

export function Announcements({request}:{request:Request}){
    const [items,set]=useState<RecordRow[]>([])
    const [page,select]=useState(1)
    const [total,size]=useState(0)
    const [status,filter]=useState('')
    const [from,since]=useState('')
    const [to,before]=useState('')
    const [version,reload]=useState(0)
    const [error,fail]=useState('')
    const [busy,saving]=useState(false)
    const [loading,load]=useState(true)
    const [options,departments]=useState<{value:number;label:string}[]>([])
    const [editing,open]=useState<RecordRow|null>()
    const [confirm,show]=useState<{row:RecordRow;people:Preview}>()
    const [form]=Form.useForm<Entry>()
    const refresh=()=>reload(v=>v+1)
    useEffect(()=>{
        let active=true
        const q=new URLSearchParams({page:String(page)})
        if(status)q.set('status',status)
        if(from)q.set('from',String(unix(from)))
        if(to)q.set('until',String(unix(to)))
        set([])
        load(true)
        fail('')
        Promise.all([request<RecordRow[]>('announcements?'+q),request<{id:number;name:string}[]>('announcements/departments')])
            .then(([r,d])=>{
                if(!active)return
                set(r.data)
                size(r.meta!.total)
                if(page>1&&!r.data.length)select(1)
                departments(d.data.map(v=>({value:v.id,label:v.id?v.name+' #'+v.id:everyone})))
            }).catch(e=>{if(active)fail(e.message)}).finally(()=>{if(active)load(false)})
        return ()=>{active=false}
    },[page,status,from,to,version,request])
    function begin(row:RecordRow|null){
        fail('')
        open(row)
        form.setFieldsValue({title:row?.title??'',content:row?.content??'',department_id:row?.department_id??(options.length===1?options[0].value:undefined),pinned:!!row?.pinned,start:inputTime(row?.starts_at??0),end:inputTime(row?.expires_at??0)})
    }
    async function submit(row:RecordRow|null,data:object){
        saving(true)
        fail('')
        try{
            await request(row?'announcements/'+row.id:'announcements',row?'PATCH':'POST',data)
            show(undefined)
            open(undefined)
            if(!row){filter('');since('');before('');select(1)}
            refresh()
        }catch(e){fail((e as Error).message)}
        finally{saving(false)}
    }
    async function inspect(row:RecordRow){
        saving(true)
        fail('')
        try{
            const {data}=await request<Preview>('announcements/'+row.id+'/audience')
            if(data.revision!==row.revision){refresh();return}
            show({row,people:data})
        }catch(e){fail((e as Error).message)}
        finally{saving(false)}
    }
    const alert=error&&<Alert type="error" title={error}/>
    return <Card className="announcements" title={label} extra={<Button onClick={refresh}>{text.refresh}</Button>}>
        <Space wrap>
            <Button type="primary" disabled={busy||loading||!options.length} onClick={()=>begin(null)}>{create}</Button>
            <Select value={status} style={{minWidth:140}} options={[{value:'',label:all},...Object.entries(states).map(([value,label])=>({value,label}))]} onChange={s=>{filter(s);select(1)}}/>
            <Input aria-label={start} type="datetime-local" value={from} onChange={e=>{since(e.target.value);select(1)}}/>{until}
            <Input aria-label={until} type="datetime-local" value={to} onChange={e=>{before(e.target.value);select(1)}}/>
        </Space>
        {!loading&&!options.length&&!error&&<p>{failed}</p>}
        {alert}
        {!loading&&!error&&!items.length&&<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>}
        {items.map(row=><Card key={row.id} size="small" style={{marginTop:12}}>
            <Space wrap><Tag>{states[row.status]}</Tag><strong>{caption(row)}</strong>{row.department_name||everyone}</Space>
            {detail(row)}
            {row.status==='draft'?<Space wrap>
                <Button disabled={busy} onClick={()=>begin(row)}>{edit}</Button>
                <Button disabled={busy} onClick={()=>inspect(row)}>{preview}</Button>
            </Space>:<Space wrap>
                <small>{count} {row.recipient_count} · {published} {when(row.published_at)}</small>
                {row.withdrawn_at?<small>{withdrawn} {when(row.withdrawn_at)}</small>:<Popconfirm title={withdraw+'?'} onConfirm={()=>submit(row,{action:'withdraw',revision:row.revision})}><Button danger disabled={busy}>{withdraw}</Button></Popconfirm>}
            </Space>}
        </Card>)}
        {total>20&&<Pagination simple current={page} pageSize={20} total={total} onChange={select} showSizeChanger={false}/>}
        <Drawer title={editing?edit:create} open={editing!==undefined} forceRender onClose={()=>!busy&&open(undefined)}>
            {alert}
            <Form form={form} layout="vertical" onFinish={({start,end,...data})=>{
                const starts_at=unix(start),expires_at=unix(end)
                if(!(expires_at>Math.max(starts_at,Date.now()/1000))){fail(invalid);return}
                const d={...data,starts_at,expires_at}
                void submit(editing??null,editing?{action:'edit',revision:editing.revision,draft:d}:d)
            }}>
                <Form.Item name="title" label={title} rules={[{required:true,whitespace:true}]}><Input maxLength={160}/></Form.Item>
                <Form.Item name="content" label={body} rules={[{required:true,whitespace:true}]}><Input.TextArea rows={5} maxLength={20000}/></Form.Item>
                <Form.Item name="department_id" label={audience} rules={[{required:true}]}><Select options={options}/></Form.Item>
                <Form.Item name="pinned" valuePropName="checked"><Checkbox>{pin}</Checkbox></Form.Item>
                <Form.Item name="start" label={start}><Input type="datetime-local" step={1}/></Form.Item>
                <Form.Item name="end" label={end} rules={[{required:true}]}><Input type="datetime-local" step={1}/></Form.Item>
                <Button type="primary" htmlType="submit" loading={busy}>{rowText.save}</Button>
            </Form>
        </Drawer>
        <Modal title={preview} open={!!confirm} okText={publish} okButtonProps={{disabled:!confirm?.people.count}} confirmLoading={busy} onCancel={()=>!busy&&show(undefined)}
            onOk={()=>confirm&&submit(confirm.row,{action:'publish',revision:confirm.row.revision,count:confirm.people.count})}>
            {alert}
            {confirm&&<>{caption(confirm.row)}{detail(confirm.row)}<p>{count} {confirm.people.count} · {confirm.row.department_name||everyone}</p>
                <p>{warning}</p>{confirm.people.sample.map(m=><Tag key={m.id}>{m.name} #{m.id}</Tag>)}</>}
        </Modal>
    </Card>
}
