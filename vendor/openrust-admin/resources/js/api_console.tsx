import {useState} from 'react'
import {Alert, Button, Card, Input, Popconfirm, Space, Typography} from 'antd'
import type {Request} from './roles'
import {language} from './languages'

const [label,params,payload,send,confirm,copy,result,invalid,failed,readOnly]=language==='zh-Hans'
    ?['接口调试','路径和查询参数','JSON 请求体','发送请求','使用当前身份执行写操作？','复制脱敏示例','响应','请检查参数和请求体','请求失败','仅支持已登记的 JSON 接口']
    :language==='zh-Hant'
    ?['介面測試','路徑和查詢參數','JSON 請求內容','傳送請求','使用目前身分執行寫入？','複製遮罩範例','回應','請檢查參數和請求內容','請求失敗','僅支援已登記的 JSON 介面']
    :['API console','Path and query parameters','JSON body','Send request','Write using your current account?','Copy redacted example','Response','Check parameters and body','Request failed','Only registered JSON endpoints are supported']
export const consoleLabel=label

type Parameter={name:string;in:string;required?:boolean}
type Body={required?:boolean;content:Record<string,{schema?:{required?:string[]}}>}
type Action={verb:string;uri:string;parameters:unknown[];operation:Record<string,unknown>}
function record(source:string){
    const value:unknown=JSON.parse(source)
    if(!value||typeof value!=='object'||Array.isArray(value))throw Error(invalid)
    return value as Record<string,unknown>
}

// 地址只能由当前契约给出。路径值限单段，禁止二次解码、点段和方法覆盖。
function pathFor(action:Action,values:Record<string,unknown>){
    const query=new URLSearchParams()
    const allowed=new Set<string>()
    let path=action.uri.slice(1)
    if(!action.uri.startsWith('/')||!path||path.startsWith('/'))throw Error(invalid)
    for(const entry of action.parameters as Parameter[]){
        const k=entry.name
        if(entry.in!=='path'&&entry.in!=='query')continue
        allowed.add(k)
        if(!Object.hasOwn(values,k)){
            if(entry.in==='path'||entry.required)throw Error(invalid)
            continue
        }
        const v=values[k]
        if(!['string','number','boolean'].includes(typeof v)||k==='_method')throw Error(invalid)
        const raw=String(v)
        if(entry.in==='query')query.set(k,raw)
        else{
            if(!/^[a-zA-Z0-9_-]+$/.test(raw))throw Error(invalid)
            path=path.replace('{'+k+'}',raw)
        }
    }
    if(Object.keys(values).some(k=>!allowed.has(k))||!path.split('/').every(s=>/^[a-zA-Z0-9_.~-]+$/.test(s)&&s!=='.'&&s!=='..'))throw Error(invalid)
    return path+(query.size?'?'+query:'')
}
export function ApiConsole({request,action}:{request:Request;action:Action}){
    const [input,edit]=useState('{}')
    const [body,change]=useState('{}')
    const [busy,setBusy]=useState(false)
    const [output,show]=useState('')
    const [problem,report]=useState('')
    const definition=action.operation.requestBody as Body|undefined
    const schema=definition?.content['application/json']
    const write=action.verb!=='GET'
    if(!['GET','POST','PUT','PATCH','DELETE'].includes(action.verb)||definition&&!schema)return <Alert type="info" title={readOnly}/>
    async function submit(){
        if(busy)return
        report('')
        show('')
        let endpoint:string,data:Record<string,unknown>|undefined
        try{
            endpoint=pathFor(action,record(input))
            if(schema){
                const fields=record(body)
                if(Object.hasOwn(fields,'_method')||schema.schema?.required?.some(k=>!Object.hasOwn(fields,k)))throw Error(invalid)
                data=fields
            }
        }catch{report(invalid);return}
        setBusy(true)
        const start=performance.now()
        try{
            // 使用当前会话复核调试权限。页面可能跨过撤权或部署切换。
            const latest=await request<{paths:Record<string,Record<string,unknown>>}>('dashboard/api-console')
            if(!latest.data.paths[action.uri]?.[action.verb.toLowerCase()])throw Error(failed)
            const response=await request(endpoint,action.verb,data)
            show(JSON.stringify(response,null,2))
        }catch(error){
            const status=error instanceof Error&&'status' in error?error.status:''
            report(failed+' '+status)
        }finally{
            const elapsed=Math.round(performance.now()-start)
            show(value=>elapsed+' ms\n'+value)
            setBusy(false)
        }
    }
    // 仅复制模板，用户输入、响应、Cookie 和令牌不进入剪贴板。
    const example=action.verb+' '+action.uri+(schema?'\nContent-Type: application/json\n\n{}':'')
    const button=<Button type="primary" loading={busy} onClick={write?undefined:submit}>{send}</Button>
    return <Card size="small" title={label} extra="local">
        <Space orientation="vertical" style={{width:'100%'}}>
            <label>{params}<Input.TextArea value={input} disabled={busy} onChange={e=>edit(e.target.value)} rows={2}/></label>
            {schema&&<label>{payload}<Input.TextArea value={body} disabled={busy} onChange={e=>change(e.target.value)} rows={5}/></label>}
            <Space wrap>
                {write?<Popconfirm title={confirm} onConfirm={submit}>{button}</Popconfirm>:button}
                <Typography.Text copyable={{text:example}}>{copy}</Typography.Text>
            </Space>
            {problem&&<Alert type="error" title={problem}/>}
            {output&&<pre aria-label={result} style={{overflowWrap:'anywhere',whiteSpace:'pre-wrap'}}>{output}</pre>}
        </Space>
    </Card>
}
