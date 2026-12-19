import { useEffect, useState } from 'react'
import { Alert, Breadcrumb, Button, Descriptions, Form, Select, Tag } from 'antd'
import { RightOutlined } from '@ant-design/icons'
import { editorText, text, treeText } from './languages'

type Choice = {id:number; label:string; has_children?:boolean}
export type Related = Record<string, Choice[]>
export type Relation = {name:string; label:string; many:boolean; tree?:boolean; max:number; writable:boolean}
type Request = (path:string)=>Promise<{data:Choice[]; meta?:{total:number}}>


function Lookup({field, path, request, initial, value, onChange, id}:{
    field:Relation; path:string; request:Request; initial?:Choice[]
    value?:number|number[]|null; onChange?:(value:number|number[]|null)=>void; id?:string
}) {
    const [open,setOpen]=useState(false)
    const [trail,setTrail]=useState<Choice[]>([])
    const [term,setTerm]=useState('')
    const parent=field.tree&&!term.trim()?(trail.at(-1)?.id??0):undefined
    const [page,setPage]=useState(1)
    const [attempt,setAttempt]=useState(0)
    const [rows,setRows]=useState<Choice[]>([])
    const [total,setTotal]=useState(0)
    const [loading,setLoading]=useState(false)
    const [error,setError]=useState('')
    const [labels,setLabels]=useState(initial??[])
    const search=(text:string)=>{
        setTerm(text)
        setPage(1)
        setRows([])
        setTotal(0)
    }
    function browse(next:Choice[]) {
        setTrail(next)
        search('')
    }
    useEffect(()=>{
        if (!open) return
        let active=true
        setLoading(true)
        setError('')
        const timer=setTimeout(async()=>{
            try {
                const params=new URLSearchParams({page:String(page),per_page:'20'})
                if(parent!==undefined)params.set('parent',String(parent))
                if(term.trim())params.set('search',term.trim())
                const result=await request(path+'?'+params)
                if (!active) return
                setRows(previous=>page===1?result.data:previous.concat(result.data))
                setTotal(result.meta?.total??0)
            } catch(e) {
                if(active)setError((e as Error).message)
            } finally {
                if(active)setLoading(false)
            }
        },term&&page===1?250:0)
        return ()=>{active=false;clearTimeout(timer)}
    },[open,term,page,path,request,attempt,parent])
    return <Select id={id} allowClear value={value??undefined} open={open}
        mode={field.many?'multiple':undefined} maxCount={field.many?field.max:undefined}
        onOpenChange={next=>{setOpen(next);if(!next)browse([])}}
        showSearch={{filterOption:false,onSearch:search,autoClearSearchValue:false}}
        onChange={next=>{
            const selected=Array.isArray(next)?next:[next]
            const choices=new Map([...labels,...rows].map(row=>[row.id,row]))
            setLabels([...choices.values()].filter(c=>selected.includes(c.id)))
            onChange?.(next??(field.many?[]:null))
        }}
        options={rows.map(row=>({value:row.id,label:row.label,row}))}
        optionRender={option=>{
            const row:Choice=option.data.row
            return row.has_children?<div className="relation-branch">
                <span>{row.label}</span>
                <Button size="small" type="text" aria-label={row.label+' ›'} icon={<RightOutlined/>}
                    onClick={event=>{event.stopPropagation();browse([...trail,row])}}/>
            </div>:option.label
        }}
        labelRender={v=>labels.find(c=>c.id===v.value)?.label??v.label}
        loading={loading}
        popupRender={menu=><div onMouseDown={e=>e.preventDefault()}>
            {parent!==undefined&&trail.length>0&&<Breadcrumb className="relation-trail" items={[
                {title:<Button type="link" size="small" onClick={()=>browse([])}>{treeText.rootCategory}</Button>},
                ...trail.map((row,i)=>({title:i===trail.length-1?row.label:
                    <Button type="link" size="small" onClick={()=>browse(trail.slice(0,i+1))}>{row.label}</Button>}))
            ]}/>}
            {menu}
            {error?<Alert type="error" title={error} action={<Button onClick={()=>setAttempt(n=>n+1)}>{text.retry}</Button>}/>:
                rows.length<total&&<Button block type="link" loading={loading} onClick={()=>setPage(n=>n+1)}>{editorText.loadMore}</Button>}
        </div>}/>
}

export function Relations({fields,related,resource,request,mode}:{
    fields?:Relation[]; related?:Related; resource:string; request:Request; mode:'view'|'create'|'edit'
}) {
    return <>{fields?.map(field=>{
        const choices=related?.[field.name]
        if(mode!=='create'&&!choices)return null
        if(mode==='view'||!field.writable)return choices&&<Descriptions key={field.name} column={1}
            items={[{key:field.name,label:field.label,children:choices.length?choices.map(c=><Tag key={c.id}>{c.label}</Tag>):'—'}]}/>
        return <Form.Item name={field.name} label={field.label} key={field.name}>
            <Lookup field={field} initial={choices} path={resource+'/options/'+field.name} request={request}/>
        </Form.Item>
    })}</>
}
