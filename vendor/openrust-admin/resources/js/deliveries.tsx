import {useEffect,useState} from 'react'
import {Alert,Button,Card,Empty,Form,Input,Pagination,Popconfirm,Select,Space,Tag} from 'antd'
import {language,text} from './languages'
import type {Request} from './roles'

const [compose,history,template,people,departments,roles,schedule,preview,trial,dispatch,count,confirmed,caution,trialDone,cancel,retry,batch,user,attempt,from,until,filter,guide,now,planned,states,access,recipient,disabled,address,queue,unconfirmed,channelLabel]=language==='zh-Hans'?
    ['发送消息','发送记录','已发布模板','用户','部门','角色','计划时间（本地时间）','预览受众','试发给自己','确认发送','去重人数','已提交批次','请核对内容和人数。外部渠道可能产生费用。','试发已受理','取消计划','重试失败项','批次','收件人','尝试次数','开始时间','结束时间','模板键','选择自己已发布的模板。按账号合并用户、部门和角色，每批最多 100 人。留空时间立即发送。','立即发送','计划发送','排队中|提交中|已受理|待核对|失败|已取消','权限不足','不在接收范围','模板不可用','收件地址不可用','入队失败','未确认受理，请先核对','站内信']:
    language==='zh-Hant'?
    ['傳送訊息','傳送記錄','已發佈範本','使用者','部門','角色','排程時間（本地時間）','預覽受眾','試傳給自己','確認傳送','去重人數','已提交批次','請核對內容和人數。外部渠道可能產生費用。','試傳已受理','取消排程','重試失敗項','批次','收件人','嘗試次數','開始時間','結束時間','範本鍵','選擇自己已發佈的範本。按帳號合併使用者、部門和角色，每批最多 100 人。時間留空立即傳送。','立即傳送','排程傳送','排隊中|提交中|已受理|待核對|失敗|已取消','權限不足','不在接收範圍','範本無法使用','收件地址無法使用','入列失敗','未確認受理，請先核對','站內信']:
    ['Send message','Delivery history','Published template','Users','Departments','Roles','Schedule (local time)','Preview audience','Send to myself','Confirm delivery','Recipients','Batch submitted','Check the audience and text. External charges may apply.','Test accepted','Cancel schedule','Retry failed delivery','Batch','Recipient','Attempts','From','Until','Template key','Choose a template you published. Users, departments and roles are combined by account, up to 100 per batch. Leave the time blank to send now.','Send now','Scheduled','Queued|Submitting|Accepted|Unconfirmed|Failed|Cancelled','Permission denied','Outside audience','Template unavailable','Invalid destination','Queue unavailable','Check acceptance before proceeding','Inbox']
const statuses=['queued','submitting','sent','uncertain','failed','cancelled'].map((value,i)=>({value,label:states.split('|')[i]}))
const reasons:Record<string,string>={access,recipient,template:disabled,address,queue,unconfirmed}
type Entry={id:number;name:string;locale?:string;version?:number;channel?:string;available?:boolean;variables?:string[]}
type Preview={ticket:string;code:string;count:number;channel:string;title:string;body:string;scheduled_at:number}
type Item={id:number;batch_id:number;user_id:number;status:string;code:string;channel:string;version:number;reason:string;masked_address:string;attempt:number;scheduled_at:number;created_at:number;updated_at:number}
const when=(time:number)=>new Date(time*1000).toLocaleString()
const via=(name:string)=>name==='database'?channelLabel:name.toUpperCase()
const unix=(value:string)=>Math.floor(new Date(value).getTime()/1000)

function Picker({request,kind,label,value,onChange,choose}:{request:Request;kind:string;label:string;value?:number|number[];onChange?:(value:number|number[])=>void;choose?:(v:Entry)=>void}){
    const [q,search]=useState('')
    const [page,go]=useState(1)
    const [total,size]=useState(0)
    const [entries,set]=useState<Entry[]>([])
    const [error,fail]=useState('')
    const [busy,load]=useState(false)
    useEffect(()=>{
        let live=true
        const params=new URLSearchParams({page:String(page)})
        if(q)params.set('name',q)
        load(true);fail('');set([])
        const timer=setTimeout(()=>request<Entry[]>('deliveries/'+kind+'?'+params).then(r=>{
            if(live){set(r.data);size(r.meta!.total)}
        }).catch(e=>{if(live)fail(e.message)}).finally(()=>{if(live)load(false)}),200)
        return ()=>{live=false;clearTimeout(timer)}
    },[request,q,page,kind])
    return <>
        <Select className={'pick-'+kind.split('/').pop()} mode={choose?undefined:'multiple'} value={value} placeholder={label} loading={busy}
            showSearch={{filterOption:false,onSearch:v=>{search(v);go(1)}}}
            onChange={v=>{const entry=entries.find(e=>e.id===v);if(entry)choose?.(entry);onChange?.(v)}}
            options={entries.map(v=>({value:v.id,disabled:v.available===false,label:v.channel?[v.name,v.locale,via(v.channel),'v'+v.version].join(' · '):v.name+' #'+v.id}))}/>
        {total>20&&<Pagination simple current={page} pageSize={20} total={total} onChange={go} showSizeChanger={false}/>}
        {error&&<Alert type="error" title={error}/>}
    </>
}
export function SendMessage({request}:{request:Request}){
    const [form]=Form.useForm()
    const [chosen,choose]=useState<Entry>()
    const [sample,set]=useState<Preview>()
    const [busy,load]=useState(false)
    const [error,fail]=useState('')
    const [note,notify]=useState('')
    function reset(){set(undefined);fail('');notify('')}
    async function show(data:{template:number;values?:Record<string,string>;audience?:Record<string,number[]>;schedule?:string}){
        load(true);reset()
        try{
            const r=await request<Preview>('deliveries/preview','POST',{template:data.template,version:chosen?.version,values:data.values||{},audience:data.audience||{},scheduled_at:data.schedule?unix(data.schedule):0})
            set(r.data)
        }catch(e){fail((e as Error).message)}finally{load(false)}
    }
    async function send(test:boolean){
        if(!sample||busy)return
        load(true);fail('');notify('')
        try{
            const r=await request<{id:number}>(test?'deliveries/test':'deliveries','POST',{ticket:sample.ticket})
            if(test)notify(trialDone)
            else{notify(confirmed+' #'+r.data.id);set(undefined);form.resetFields();choose(undefined)}
        }catch(e){fail((e as Error).message)}finally{load(false)}
    }
    return <Card title={compose} className="send-message">
        <p>{guide}</p>
        <Form layout="vertical" disabled={busy} form={form} onFinish={show} onValuesChange={reset}>
            <Form.Item label={template} name="template" rules={[{required:true}]}><Picker request={request} kind="templates" label={template} choose={v=>{form.resetFields([['values']]);choose(v)}}/></Form.Item>
            {chosen?.variables?.map(name=><Form.Item key={name} name={['values',name]} label={name} preserve={false} rules={[{required:true,whitespace:true}]}><Input maxLength={1000}/></Form.Item>)}
            {Object.entries({users:people,departments,roles}).map(([k,label])=><Form.Item key={k} label={label} name={['audience',k]}><Picker request={request} kind={'options/'+k} label={label}/></Form.Item>)}
            <Form.Item name="schedule" label={schedule}><Input type="datetime-local"/></Form.Item>
            <Button type="primary" htmlType="submit">{preview}</Button>
        </Form>
        {error&&<Alert type="error" title={error}/>}
        {note&&<Alert type="success" title={note}/>}
        {sample&&<Card size="small" style={{marginTop:16,overflowWrap:'anywhere'}}>
            <Tag>{via(sample.channel)}</Tag><Tag>{count} · {sample.count}</Tag>{sample.scheduled_at?when(sample.scheduled_at):now}
            <h3>{sample.title}</h3><p style={{whiteSpace:'pre-wrap'}}>{sample.body}</p>
            <Space wrap>{[true,false].map(test=><Popconfirm key={String(test)} title={caution} onConfirm={()=>send(test)}>
                <Button disabled={busy} type={test?'default':'primary'}>{test?trial:dispatch}</Button>
            </Popconfirm>)}</Space>
        </Card>}
    </Card>
}

export function Deliveries({request}:{request:Request}){
    const [rows,set]=useState<Item[]>([])
    const [page,go]=useState(1)
    const [total,size]=useState(0)
    const [version,reload]=useState(0)
    const [query,change]=useState<Record<string,string>>({})
    const [busy,load]=useState(false)
    const [error,fail]=useState('')
    const refresh=()=>reload(n=>n+1)
    function update(field:string,value:string){
        change(current=>({...current,[field]:value}));go(1)
    }
    useEffect(()=>{
        let live=true
        load(true);fail('');set([])
        const params=new URLSearchParams({page:String(page)})
        for(const [k,v] of Object.entries(query))if(v)params.set(k,k==='from'||k==='until'?String(unix(v)):v)
        const timer=setTimeout(()=>request<Item[]>('deliveries?'+params).then(r=>{
            if(live){set(r.data);size(r.meta!.total)}
        }).catch(e=>{if(live)fail(e.message)}).finally(()=>{if(live)load(false)}),180)
        return ()=>{live=false;clearTimeout(timer)}
    },[request,version,page,query])
    async function action(row:Item,stop:boolean){
        load(true);fail('')
        try{
            await request('deliveries/'+row.batch_id+(stop?'/cancel':'/retry/'+row.id),'POST',stop?{}:{attempt:row.attempt})
            refresh()
        }catch(e){fail((e as Error).message)}finally{load(false)}
    }
    return <Card title={history} className="deliveries" extra={<Button onClick={refresh}>{text.refresh}</Button>}>
        <Space wrap>
            <Input placeholder={filter} allowClear onChange={e=>update('code',e.target.value)}/>
            <Select allowClear style={{minWidth:150}} placeholder={history} options={statuses} onChange={v=>update('status',v||'')}/>
            <label>{from}<Input type="datetime-local" onChange={e=>update('from',e.target.value)}/></label>
            <label>{until}<Input type="datetime-local" onChange={e=>update('until',e.target.value)}/></label>
        </Space>
        {error&&<Alert type="error" title={error}/>}
        {!busy&&!error&&!rows.length&&<Empty/>}
        {rows.map(r=><Card key={r.id} size="small" style={{marginBlock:12,overflowWrap:'anywhere'}}>
            <Space wrap><strong>{batch} #{r.batch_id}</strong>{r.code} · v{r.version}<Tag>{via(r.channel)}</Tag>
                <Tag color={r.status==='sent'?'green':r.status==='failed'?'red':'gold'}>{statuses.find(s=>s.value===r.status)?.label}</Tag>
            </Space>
            <p>{user} #{r.user_id} {r.masked_address} · {attempt} {r.attempt} · {when(r.updated_at)}</p>
            {r.scheduled_at>0&&<p>{planned} · {when(r.scheduled_at)}</p>}
            {r.reason&&<p>{reasons[r.reason]}</p>}
            {r.status==='queued'&&r.scheduled_at*1000>Date.now()&&<Popconfirm title={cancel+' #'+r.batch_id} onConfirm={()=>action(r,true)}><Button disabled={busy}>{cancel}</Button></Popconfirm>}
            {r.status==='failed'&&<Popconfirm title={caution} onConfirm={()=>action(r,false)}><Button disabled={busy}>{retry}</Button></Popconfirm>}
        </Card>)}
        {total>20&&<Pagination simple current={page} pageSize={20} total={total} onChange={go} showSizeChanger={false}/>}
    </Card>
}
