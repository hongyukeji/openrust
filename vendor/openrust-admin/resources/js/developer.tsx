import {ApiConsole} from './api_console'
import {useEffect,useState} from 'react'
import {Alert, Button, Card, Drawer, Input, Select, Space, Table, Typography} from 'antd'
import {language} from './languages'
import type {Request} from './roles'

const [docs,method,path,group,handler,stack,copy,view,download,types,version,label]=language==='zh-Hans'
    ?['接口文档','请求方法','路径','模块','处理器','中间件','复制','查看','下载契约','复制类型生成命令','版本','名称']
    :language==='zh-Hant'
    ?['介面文件','請求方法','路徑','模組','處理器','中介層','複製','檢視','下載契約','複製型別產生命令','版本','名稱']
    :['API docs','Method','Path','Module','Handler','Middleware','Copy','View','Download contract','Copy type generation command','Version','Name']
export const docsLabel=docs
type Route={methods:string[];uri:string;name?:string;handler?:string;middleware?:string[]}
type Operation={parameters?:unknown[];responses:Record<string,unknown>;[key:string]:unknown}
type Spec={info:{version:string};servers:{url:string}[];paths:Record<string,Record<string,Operation>>}
const options=(values:string[])=>[...new Set(values)].sort().map(value=>({label:value,value}))
const verbs=['get','head','post','put','patch','delete','options']
const key=(verb:string,uri:string)=>verb.toUpperCase()+' '+uri.replace(/^\/+|\/+$/g,'')
function operations(spec:Spec){
    const prefix=new URL(spec.servers[0].url,location.origin).pathname.replace(/\/$/,'')
    return Object.entries(spec.paths).flatMap(([uri,methods])=>Object.entries(methods)
        .filter(([verb])=>verbs.includes(verb))
        .map(([verb,operation])=>({
            id:key(verb,prefix+uri),uri,verb:verb.toUpperCase(),operation,
            group:uri.split('/').filter(Boolean)[0]??'/',
            parameters:[...(Array.isArray(methods.parameters)?methods.parameters:[]),...(operation.parameters??[])]
        })))
}
function save(spec:Spec){
    const link=document.createElement('a')
    const url=URL.createObjectURL(new Blob([JSON.stringify(spec,null,2)],{type:'application/json'}))
    link.href=url
    link.download='admin.json'
    link.click()
    setTimeout(()=>URL.revokeObjectURL(url),1000)
}

export function DeveloperCatalog({request,routes,docsUrl,title,debug}:{debug?:boolean;request:Request;routes:boolean;docsUrl?:string;title:string}){
    const [records,show]=useState<Route[]>()
    const [spec,setSpec]=useState<Spec>()
    const [problem,report]=useState('')
    const [query,search]=useState('')
    const [selected,choose]=useState<string>()
    const [methodName,filterMethod]=useState<string>()
    const [moduleName,filterModule]=useState<string>()
    useEffect(()=>{
        let active=true
        if(routes)request<Route[]>('dashboard/routes').then(r=>{if(active)show(r.data)}).catch(e=>{if(active)report(e.message)})
        if(docsUrl||!routes)request<Spec>(debug?'dashboard/api-console':'dashboard/api-docs').then(r=>{if(active)setSpec(r.data)}).catch(e=>{if(active)report(e.message)})
        return ()=>{active=false}
    },[request,routes,docsUrl,debug])
    const endpoints=spec?operations(spec):[]
    const current=new URLSearchParams(location.search).get('endpoint')
    const open=endpoints.find(e=>e.id===(selected??(routes?'':current)))
    const links=new Map(endpoints.map(e=>[e.id,e]))
    const data=routes?(records??[]).map((r,i)=>({
        ...r,id:String(i),group:r.name?.split('.')[0]||r.uri.split('/').filter(Boolean)[0]||'/',
        endpoint:r.methods.map(m=>links.get(key(m,r.uri))).find(Boolean)
    })):endpoints.map(e=>({
        ...e,methods:[e.verb],name:undefined,handler:undefined,middleware:undefined,endpoint:e
    }))
    function action(id:string){
        if(!routes)return <Button onClick={()=>choose(id)}>{view}</Button>
        if(!docsUrl)return
        const url=new URL(docsUrl,location.origin)
        url.searchParams.set('endpoint',id)
        return <Button href={url.href}>{docs}</Button>
    }
    return <Card title={title} loading={!problem&&!(routes?records:spec)}>
        {problem&&<Alert type="error" title={problem}/>}
        <Space wrap style={{marginBottom:16}}>
            {debug&&<Typography.Text code>local</Typography.Text>}
            <Select aria-label={method} allowClear placeholder={method} style={{width:138}} options={options(data.flatMap(r=>r.methods))} onChange={filterMethod}/>
            <Select aria-label={group} allowClear placeholder={group} style={{width:162}} options={options(data.map(r=>r.group))} onChange={filterModule}/>
            <Input placeholder={path} aria-label={path} value={query} allowClear onChange={e=>search(e.target.value)}/>
            {!routes&&!debug&&spec&&<>
                <Select aria-label={version} value={spec.info.version} options={options([spec.info.version])}/>
                <Button onClick={()=>save(spec)}>{download}</Button>
                <Typography.Text copyable={{text:'npx openapi-typescript@7.13.0 admin.json -o schema.d.ts'}}>{types}</Typography.Text>
            </>}
        </Space>
        <Table rowKey="id" scroll={{x:routes?960:620}} size="small" dataSource={data.filter(row=>
            (!methodName||row.methods.includes(methodName))&&(!moduleName||row.group===moduleName)
            &&[row.name,row.uri,row.handler,...row.methods].some(v=>v?.toLowerCase().includes(query.trim().toLowerCase()))
        )} columns={[
            {title:method,dataIndex:'methods',render:methods=>methods.join(', ')},
            {title:'URI',dataIndex:'uri',render:v=><Typography.Text code copyable={{tooltips:[copy,copy]}}>{v}</Typography.Text>},
            {title:label,dataIndex:'name',hidden:!routes},
            {title:handler,dataIndex:'handler',hidden:!routes},
            {title:stack,dataIndex:'middleware',hidden:!routes,render:v=>v?.join(', ')},
            {title:docs,render:(_,row)=>row.endpoint&&action(row.endpoint.id)}
        ]}/>
        <Drawer open={!!open} title={open?.id} onClose={()=>choose('')} size="large">
            {open&&debug&&<ApiConsole key={open.id} action={open} request={request}/>}
            {open&&<pre style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere'}}>{JSON.stringify({...open.operation,parameters:open.parameters},null,2)}</pre>}
        </Drawer>
    </Card>
}
