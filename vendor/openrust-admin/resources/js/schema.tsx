import {useEffect,useState} from 'react'
import {Alert, Button, Card, Empty, Input, Select, Space, Table, Tag} from 'antd'
import {language} from './languages'
import type {Request} from './roles'

const labels=language==='zh-Hans'
    ?['数据表结构','连接','表名','字段','类型','默认值','注释','索引','外键','引用表','带入生成器','默认连接','未登记','可空']
    :language==='zh-Hant'
    ?['資料表結構','連線','資料表','欄位','類型','預設值','註解','索引','外鍵','參照表','帶入產生器','預設連線','未登記','可空']
    :['Database schema','Connection','Table','Column','Type','Default','Comment','Indexes','Foreign keys','References','Open generator','Default connection','Unregistered','Nullable']
export const schemaLabel=labels[0]
type Entry={id:string;table:string;connection:string|null}
type Column={name:string;type:string;nullable:boolean;primary:boolean;auto_increment:boolean;default:string|null;comment:string|null}
type Index={name:string;columns:(string|null)[];primary:boolean;unique:boolean;type:string|null}
type Foreign={name:string|null;columns:string[];target:{table:string;columns:string[]}|null}
type Detail={table:string;connection:string;columns:Column[];indexes:Index[];foreign_keys:Foreign[];generator:{model:string;module:string|null}|null}
const tuple=(keys:(string|null)[])=>keys.map(k=>k??'…').join(', ')

export function SchemaBrowser({request,generatorUrl}:{request:Request;generatorUrl?:string}){
    const [entries,setEntries]=useState<Entry[]>()
    const [connection,filter]=useState<string>()
    const [id,select]=useState<string>()
    const [query,search]=useState('')
    const [error,report]=useState('')
    const [detail,show]=useState<Detail>()
    useEffect(()=>{
        let active=true
        request<Entry[]>('dashboard/schema').then(({data})=>{if(active)setEntries(data)}).catch(e=>{if(active)report(e.message)})
        return ()=>{active=false}
    },[request])
    useEffect(()=>{
        if(!id)return
        let active=true
        request<Detail>('dashboard/schema/'+encodeURIComponent(id)).then(({data})=>{if(active)show(data)}).catch(e=>{if(active)report(e.message)})
        return ()=>{active=false}
    },[id,request])
    function choose(value?:string){
        if(value===id)return
        show(undefined)
        report('')
        search('')
        select(value)
    }
    const link=generatorUrl&&detail?.generator?new URL(generatorUrl,location.origin):undefined
    if(link&&detail?.generator){
        link.searchParams.set('model',detail.generator.model)
        if(detail.generator.module)link.searchParams.set('module',detail.generator.module)
    }
    return <Card title={schemaLabel} extra={link&&<Button href={link.href}>{labels[10]}</Button>} loading={!entries&&!error}>
        {error&&<Alert type="error" title={error}/>}
        {entries?.length===0?<Empty/>:<Space wrap style={{marginBottom:16}}>
            <Select aria-label={labels[1]} allowClear placeholder={labels[1]} style={{minWidth:180}} value={connection}
                options={[...new Set(entries?.map(row=>row.connection??''))].map(value=>({value,label:value||labels[11]}))}
                onChange={value=>{filter(value);choose()}}/>
            <Select aria-label={labels[2]} showSearch={{optionFilterProp:'label'}} placeholder={labels[2]} style={{width:245}} value={id}
                options={entries?.filter(row=>connection===undefined||(row.connection??'')===connection).map(row=>({value:row.id,label:row.table+' · '+row.id}))}
                onChange={choose}/>
            <Input aria-label={labels[3]} placeholder={labels[3]} value={query} allowClear onChange={e=>search(e.target.value)}/>
        </Space>}
        {id&&<Table loading={!detail&&!error} size="small" rowKey="name" scroll={{x:740}}
            dataSource={detail?.columns.filter(column=>column.name.toLowerCase().includes(query.trim().toLowerCase()))} columns={[
                {title:labels[3],dataIndex:'name',render:(name,c)=><Space>{name}{c.primary&&<Tag>PK</Tag>}{c.auto_increment&&<Tag>AI</Tag>}</Space>},
                {title:labels[4],dataIndex:'type'},
                {title:labels[13],dataIndex:'nullable',render:v=>v?'✓':'—'},
                {title:labels[5],dataIndex:'default',render:v=>v??'—'},
                {title:labels[6],dataIndex:'comment',render:v=>v??'—'},
            ]}/>}
        {detail&&<>
            <Table size="small" rowKey="name" scroll={{x:540}} dataSource={detail.indexes} columns={[
                {title:labels[7],dataIndex:'name'},{title:labels[3],dataIndex:'columns',render:tuple},
                {title:labels[4],render:(_,i)=>[i.primary?'PRIMARY':i.unique?'UNIQUE':'',i.type].filter(Boolean).join(' ')||'—'},
            ]}/>
            <Table size="small" rowKey="key" scroll={{x:540}} dataSource={detail.foreign_keys.map((item,key)=>({...item,key}))} columns={[
                {title:labels[8],dataIndex:'name',render:v=>v??'—'},{title:labels[3],dataIndex:'columns',render:tuple},
                {title:labels[9],render:(_,f)=>f.target?f.target.table+' ('+tuple(f.target.columns)+')':labels[12]},
            ]}/>
        </>}
    </Card>
}
