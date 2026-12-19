import {useEffect,useState} from 'react'
import {Alert,App,Button,Card,Empty,Form,Input,Modal,Popconfirm,Segmented,Select,Space,Switch,Table,Tag} from 'antd'
import {ArrowDownOutlined,ArrowUpOutlined,HolderOutlined} from '@ant-design/icons'
import {language,rowText,text} from './languages'
import type {Request} from './roles'

type Labels={label:string;en?:string;hant?:string;enabled:boolean}
type Entry=Labels&{value:string;color?:string}
type Dictionary=Labels&{id:number;code:string;description:string;revision:number;entries:Entry[]}
type Binding={references:string[];options?:[string,string][]}
type Data={items:Dictionary[];bindings:Record<string,Binding>}
const base='dashboard/dictionaries'
const [types,items,code,value,label,description,color,enabled,disabled,all,refs,order,stale,registered,locked,search]=language==='zh-Hans'?
    ['字典类型','字典项目','标识','值','名称','说明','颜色','启用','停用','全部','引用','排序','标识冲突、存在引用或数据已更新，请刷新后重试。','已登记字段','已绑定业务字段，请停用而非删除。','搜索名称或标识']:language==='zh-Hant'?
    ['字典類型','字典項目','識別碼','值','名稱','說明','顏色','啟用','停用','全部','引用','排序','識別碼衝突、存在引用或資料已更新，請重新整理。','已登記欄位','已綁定業務欄位，請停用而非刪除。','搜尋名稱或識別碼']:
    ['Dictionary types','Dictionary entries','Code','Value','Name','Description','Color','Enabled','Disabled','All','References','Order','Duplicate code, referenced entries or stale revision. Refresh and retry.','Registered fields','Bound fields retain old values. Disable entries instead of deleting them.','Search names or codes']
const title=(row:Labels)=>language==='zh-Hans'?row.label:(language==='zh-Hant'?row.hant:row.en)||row.label
const status=(row:Labels)=><Tag color={row.enabled?'success':'default'}>{row.enabled?enabled:disabled}</Tag>

export function Dictionaries({entries,request,link,navigate}:{entries:boolean;request:Request;link:(key:string)=>string;navigate:(key:string,url?:string)=>void}){
    const {message}=App.useApp()
    const [data,setData]=useState<Data>()
    const [version,reload]=useState(0)
    const [error,setError]=useState('')
    const [busy,setBusy]=useState(false)
    const [query,searchFor]=useState('')
    const [state,filter]=useState(all)
    const [selected,select]=useState(()=>new URLSearchParams(location.search).get('dictionary'))
    const [editing,edit]=useState<Partial<Dictionary>|Partial<Entry>>()
    useEffect(()=>{
        let active=true
        setError('')
        request<Data>(base).then(r=>{if(active)setData(r.data)}).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[version])
    const current=data?.items.find(d=>d.code===selected)??data?.items[0]
    const binding=current&&data?.bindings[current.code]
    const matches=(r:Labels,key:string)=>(state===all||r.enabled===(state===enabled))&&[r.label,r.hant,r.en,key].join(' ').toLowerCase().includes(query.trim().toLowerCase())
    const refresh=()=>reload(v=>v+1)
    async function commit(row:Partial<Dictionary>,remove=false){
        const {id,...body}=row
        setBusy(true)
        try{
            await request(id?`${base}/${id}`:base,remove?'DELETE':id?'PUT':'POST',remove?{revision:row.revision}:body)
            edit(undefined);message.success(rowText.success);refresh()
        }catch(e){message.error((e as {status:number}).status===409?stale:(e as Error).message)}finally{setBusy(false)}
    }
    function save(values:Dictionary&Entry){
        if(!entries)return commit({...editing as Partial<Dictionary>,...values})
        if(!current)return
        const next=[...current.entries]
        const index=next.findIndex(r=>r.value===(editing as Entry).value)
        if(index<0)next.push(values);else next[index]=values
        return commit({...current,entries:next})
    }
    function move(from:number,to:number){
        if(!current||busy||from===to||from<0||to<0||from>=current.entries.length||to>=current.entries.length)return
        const next=[...current.entries];next.splice(to,0,...next.splice(from,1));return commit({...current,entries:next})
    }
    function enter(key:string){
        const url=new URL(link('@dictionary-items'),location.origin);url.searchParams.set('dictionary',key)
        if(!entries)return navigate('@dictionary-items',url.pathname+url.search)
        history.replaceState(history.state,'',url);select(key);filter(all);searchFor('')
    }
    if(error)return <Alert type="error" title={error} action={<Button onClick={refresh}>{text.refresh}</Button>}/>
    if(!data)return <Card loading/>
    const missing=Object.keys(data.bindings).filter(key=>!data.items.some(d=>d.code===key))
    const sorting=!query&&state===all&&!busy
    return <Card className="dictionary-page">
        <Space wrap style={{marginBottom:16}}>
            {entries&&current&&<Select aria-label={types} style={{width:210}} value={current.code} onChange={enter} options={data.items.map(d=>({value:d.code,label:title(d)}))}/>}
            <Input allowClear placeholder={search} value={query} onChange={e=>searchFor(e.target.value)}/>
            <Segmented options={[all,enabled,disabled]} value={state} onChange={filter}/>
            {(!entries||current&&!binding?.options)&&<Button type="primary" onClick={()=>edit({enabled:true})}>{rowText.create}</Button>}
            <Button onClick={refresh}>{text.refresh}</Button>
            {entries&&<Button href={link('@dictionary-types')}>{types}</Button>}
        </Space>
        {!entries&&!!missing.length&&<div style={{marginBottom:12}}><Space wrap>{registered}{missing.map(key=><Button key={key} onClick={()=>edit({code:key,label:key,enabled:true})}>{key}</Button>)}</Space></div>}
        {!entries?<Table<Dictionary> rowKey="id" loading={busy} dataSource={data.items.filter(d=>matches(d,d.code))} scroll={{x:'max-content'}} columns={[
            {title:code,dataIndex:'code'},{title:label,render:(_,d)=>title(d)},{title:description,dataIndex:'description',ellipsis:true,width:210},
            {title:enabled,render:(_,d)=>status(d)}, {title:refs,render:(_,d)=>data.bindings[d.code]?.references.join(', ')||'—'},
            {render:(_,d)=><Space><Button type="link" onClick={()=>enter(d.code)}>{items} ({d.entries.length})</Button><Button type="link" onClick={()=>edit(d)}>{rowText.edit}</Button>
                <Popconfirm title={`${rowText.remove} · ${title(d)}`} onConfirm={()=>commit(d,true)}><Button type="link" danger disabled={!!data.bindings[d.code]||!!d.entries.length}>{rowText.remove}</Button></Popconfirm></Space>},
        ]}/>:!current?<Empty description={types}><Button href={link('@dictionary-types')}>{rowText.create}</Button></Empty>:<>
            {binding&&<Alert type="info" title={locked} description={binding.references.join(', ')}/>}
            <Table<Entry> rowKey="value" loading={busy} scroll={{x:'max-content'}} dataSource={current.entries.filter(e=>matches(e,e.value))}
                onRow={row=>({draggable:sorting,onDragStart:e=>e.dataTransfer.setData('application/x-admin-entry',row.value),onDragOver:e=>e.preventDefault(),onDrop:e=>{e.preventDefault();if(sorting)move(current.entries.findIndex(i=>i.value===e.dataTransfer.getData('application/x-admin-entry')),current.entries.indexOf(row))}})} columns={[
                {title:order,render:(_,r)=>{const i=current.entries.indexOf(r);return <Space>{sorting&&<HolderOutlined/>}{i+1}<Button aria-label="↑" icon={<ArrowUpOutlined/>} disabled={!sorting||i===0} onClick={()=>move(i,i-1)}/><Button aria-label="↓" icon={<ArrowDownOutlined/>} disabled={!sorting||i===current.entries.length-1} onClick={()=>move(i,i+1)}/></Space>}},
                {title:value,dataIndex:'value'},{title:label,render:(_,e)=><Tag color={e.color||undefined}>{title(e)}</Tag>},{title:enabled,render:(_,e)=><Switch checked={e.enabled} disabled={busy} onChange={v=>commit({...current,entries:current.entries.map(r=>r===e?{...r,enabled:v}:r)})}/>},
                {render:(_,e)=><Space><Button type="link" onClick={()=>edit(e)}>{rowText.edit}</Button>{!binding&&<Popconfirm title={`${rowText.remove} · ${title(e)}`} onConfirm={()=>commit({...current,entries:current.entries.filter(r=>r!==e)})}><Button danger type="link">{rowText.remove}</Button></Popconfirm>}</Space>},
            ]}/></>}
        {editing&&<Modal open title={entries?items:types} onCancel={()=>edit(undefined)} confirmLoading={busy} okButtonProps={{htmlType:'submit',form:'dictionary-form'}}>
            <Form layout="vertical" id="dictionary-form" initialValues={editing} onFinish={save}>
                {entries?<Form.Item label={value} name="value" rules={[{required:true,whitespace:true}]}><Input disabled={'value' in editing} maxLength={128}/></Form.Item>:
                    <Form.Item label={code} name="code" rules={[{required:true,pattern:/^[a-z0-9_-]{1,64}$/}]}><Input disabled={'code' in editing} maxLength={64}/></Form.Item>}
                <Form.Item label={label} name="label" rules={[{required:true,whitespace:true}]}><Input maxLength={100}/></Form.Item>
                <Form.Item label="繁體中文" name="hant"><Input maxLength={100}/></Form.Item>
                <Form.Item label="English" name="en"><Input maxLength={100}/></Form.Item>
                {entries?<Form.Item label={color} name="color" rules={[{pattern:/^#[\da-f]{6}$/i}]}><Input placeholder="#1677ff" maxLength={7}/></Form.Item>:<Form.Item label={description} name="description"><Input.TextArea maxLength={500}/></Form.Item>}
                <Form.Item label={enabled} name="enabled" valuePropName="checked"><Switch/></Form.Item>
            </Form>
        </Modal>}
    </Card>
}
