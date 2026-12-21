import React,{useEffect,useState} from 'react'
import {Alert,Button,Card,Drawer,Empty,Form,Input,Popconfirm,Space,Tag,Typography} from 'antd'
import {language} from './languages'

type Sample={id:string;class?:string;module?:string;request_id?:string;environment?:string;occurrences:number;first_at:string;last_at:string;resolved:boolean}
type Frame={file?:string;line?:number;function?:string}
type Detail={location:Frame;frames:Frame[]}
type Page={items:Sample[];next:number|null;enabled:boolean}
type Request=<T>(path:string,method?:string,body?:unknown)=>Promise<{data:T}>
const labels={
    title:['异常日志','例外記錄','Exceptions'],disabled:['未启用 Telescope 异常采集','尚未啟用 Telescope 例外收集','Telescope is disabled'],
    type:['异常类型','例外類型','Exception type'],module:['模块','模組','Module'],environment:['环境','環境','Environment'],
    from:['起日','起日','From'],until:['止日','迄日','Through'],apply:['筛选','篩選','Filter'],clear:['清除筛选','清除篩選','Clear filters'],
    handled:['已处理','已處理','Resolved'],active:['待处理','待處理','Open'],count:['发生次数','發生次數','Occurrences'],
    trace:['查看堆栈','檢視堆疊','View stack'],mark:['标记处理','標記處理','Mark resolved'],cancel:['取消','取消','Cancel'],
    confirm:['确认已处理本次异常？','確認已處理這次例外？','Mark this occurrence as resolved?'],
    previous:['上一页','上一頁','Previous'],next:['下一页','下一頁','Next'],request:['请求编号','請求編號','Request ID'],
    empty:['没有堆栈信息','沒有堆疊資訊','No frames recorded']
}
const local=(key:keyof typeof labels)=>labels[key][language==='zh-Hans'?0:language==='zh-Hant'?1:2]
const frame=(v:Frame)=>[v.file,v.line,v.function].filter(Boolean).join(' · ')
export function ExceptionPanel({request,trace,resolve,boundary,inline=false}:{request:Request;trace:boolean;resolve:boolean;boundary:(date:string,next?:boolean)=>string;inline?:boolean}){
    const [form]=Form.useForm()
    const [visible,show]=useState(false)
    const [page,setPage]=useState<Page>()
    const [filters,filter]=useState<Record<string,string>>({})
    const [history,move]=useState<number[]>([])
    const [pending,busy]=useState(false)
    const [error,fail]=useState('')
    const [detail,setDetail]=useState<Detail>()
    async function load(){
        busy(true);fail('');setPage(undefined)
        try{
            const q=new URLSearchParams()
            if(filters.module)q.set('module',filters.module)
            if(filters.class)q.set('class',filters.class)
            if(filters.start)q.set('created_from',boundary(filters.start))
            if(filters.end)q.set('created_before',boundary(filters.end,true))
            if(history.length)q.set('before',String(history.at(-1)))
            setPage((await request<Page>('audit/exceptions?'+q)).data)
        }catch(e){fail((e as Error).message)}
        finally{busy(false)}
    }
    useEffect(()=>{if(inline||visible)load()},[inline,visible,history,filters])
    async function action(row:Sample,kind:'trace'|'resolve'){
        busy(true);fail('')
        const path='audit/exceptions/'+row.id+'/'+kind
        try{
            if(kind==='trace')setDetail((await request<Detail>(path)).data)
            else{await request(path,'POST',{});await load()}
        }catch(e){fail((e as Error).message)}
        finally{busy(false)}
    }
    const content=<>
            <Form form={form} layout="vertical" disabled={pending} onFinish={values=>{filter(values);move([])}}>
                <Space wrap align="end">
                    <Form.Item name="class" label={local('type')}><Input allowClear maxLength={160}/></Form.Item>
                    <Form.Item name="module" label={local('module')}><Input allowClear maxLength={160}/></Form.Item>
                    <Form.Item name="start" label={local('from')}><Input type="date"/></Form.Item>
                    <Form.Item name="end" label={local('until')}><Input type="date"/></Form.Item>
                    <Form.Item><Space><Button htmlType="submit" type="primary" loading={pending}>{local('apply')}</Button>
                        <Button onClick={()=>{form.resetFields();filter({});move([])}}>{local('clear')}</Button></Space></Form.Item>
                </Space>
            </Form>
            {error&&<Alert type="error" title={error}/>}
            {page&&!page.enabled&&<Alert type="info" title={local('disabled')}/>}
            {page?.enabled&&!page.items.length&&<Empty/>}
            {page?.items.map(item=><Card key={item.id} data-exception={item.id} size="small" style={{marginBottom:12,overflowWrap:'anywhere'}}>
                <Space wrap>
                    <Typography.Text strong>{item.class??local('title')}</Typography.Text>
                    <Tag color={item.resolved?'green':'red'}>{local(item.resolved?'handled':'active')}</Tag>
                    <Tag>{local('count')} · {item.occurrences}</Tag>
                </Space>
                <div>{item.first_at} — {item.last_at} UTC</div>
                <div>{local('environment')} · {item.environment??'—'}　{local('module')} · {item.module??'—'}</div>
                <div>{local('request')} · {item.request_id??'—'}</div>
                <Space wrap style={{marginTop:8}}>
                    {trace&&<Button disabled={pending} onClick={()=>action(item,'trace')}>{local('trace')}</Button>}
                    {resolve&&!item.resolved&&<Popconfirm title={local('confirm')} okText={local('mark')} cancelText={local('cancel')} onConfirm={()=>action(item,'resolve')}>
                        <Button disabled={pending}>{local('mark')}</Button>
                    </Popconfirm>}
                </Space>
            </Card>)}
            <Space>
                <Button disabled={pending||!history.length} onClick={()=>move(history.slice(0,-1))}>{local('previous')}</Button>
                <Button disabled={pending||!page?.next} onClick={()=>page?.next&&move([...history,page.next])}>{local('next')}</Button>
            </Space>
            <Drawer title={local('trace')} open={!!detail} onClose={()=>setDetail(undefined)}>
                {detail&&<pre style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere'}}>{[detail.location,...detail.frames].map(frame).filter(Boolean).join('\n')||local('empty')}</pre>}
            </Drawer>
    </>
    if(inline)return <Card title={local('title')}>{content}</Card>
    return <>
        <Button className="admin-exceptions" onClick={()=>show(true)}>{local('title')}</Button>
        <Drawer title={local('title')} size="large" open={visible} onClose={()=>{show(false);setDetail(undefined)}}>
            {content}
        </Drawer>
    </>
}
