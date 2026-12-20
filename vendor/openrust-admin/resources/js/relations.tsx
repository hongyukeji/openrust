import { useEffect, useRef, useState } from 'react'
import { Alert, Breadcrumb, Button, Descriptions, Form, Image, Input, Modal, Select, Table, Tag, Tooltip } from 'antd'
import { RightOutlined, TableOutlined } from '@ant-design/icons'
import { editorText, moduleText, text, treeText } from './languages'

type Choice = {id:number; label:string; has_children?:boolean}
export type Related = Record<string, Choice[]>
type Media = {base:string; policy?:(images:boolean)=>{accept?:string;hint:string;check:(file:File)=>void}; upload?:(file:File)=>Promise<number>}
export type Relation = {depends_on?:string; thumbnail?:boolean; media?:'avatar'|'file'|'image'; upload?:boolean; name:string; label:string; many:boolean; tree?:boolean; filterable?:boolean; max:number; writable:boolean}
type Request = (path:string)=>Promise<{data:Choice[]; meta?:{total:number}}>


// 列表筛选复用编辑选择器的层级、搜索、翻页和重试，单次只选一个条件。
export function RelationFilter({field, resource, request, value, onChange, id}:{
    field:Relation; resource:string; request:Request; value?:string|number; id?:string
    onChange?:(value?:string)=>void
}) {
    return <Lookup field={{...field,many:false,max:1}} path={resource+'/options/'+field.name}
        request={request} filter id={id} value={value?Number(value):null}
        onChange={next=>onChange?.(next?String(next):undefined)}/>
}

export function attachment(base:string,field:Relation,row:Choice) {
    const src=base+'/media/'+row.id
    if(field.media==='file')return <a key={row.id} href={src} download>{row.label}</a>
    return <Image loading="lazy" key={row.id} alt={row.label} width={64} height={64} style={{objectFit:'cover',borderRadius:field.media==='avatar'?'50%':6}}
        src={src+'/thumbnail'} preview={{src}}/>
}

function Lookup({field, path, request, initial, value, onChange, id, media, filter=false,source}:{
    source?:number
    media?:Media
    filter?:boolean
    field:Relation; path:string; request:Request; initial?:Choice[]
    value?:number|number[]|null; onChange?:(value:number|number[]|null)=>void; id?:string
}) {
    const [open,setOpen]=useState(false)
    // 表格复用相同的候选接口，暂存跨页选择，确认后才回填表单。
    const [draft,setDraft]=useState<Choice[]>()
    const table=draft!==undefined
    const [trail,setTrail]=useState<Choice[]>([])
    const [term,setTerm]=useState('')
    const parent=!table&&field.tree&&!term.trim()?(trail.at(-1)?.id??0):undefined
    const [page,setPage]=useState(1)
    const [attempt,setAttempt]=useState(0)
    const [rows,setRows]=useState<Choice[]>([])
    const [total,setTotal]=useState(0)
    const [loading,setLoading]=useState(false)
    const [error,setError]=useState('')
    const [labels,setLabels]=useState(initial??[])
    const selected=filter && typeof value==='number' ? value : undefined
    useEffect(()=>{
        if (!filter) return
        if (!selected) { setLabels([]);return }
        if (labels.some(row=>row.id===selected)) return
        let active=true
        // 还原网址时只查当前账号能看到的名称，失效编号不会自动放宽列表条件。
        request(path+'?filter=1&id='+selected).then(result=>{
            if(active)setLabels(result.data)
        }).catch(()=>{if(active)setLabels([])})
        return ()=>{active=false}
    },[filter,selected,path,request])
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
        if (!open && !table) {
            setLoading(false)
            setError('')
            return
        }
        let active=true
        setLoading(true)
        setError('')
        const timer=setTimeout(async()=>{
            try {
                const params=new URLSearchParams({page:String(page),per_page:table?'10':'20'})
                if(source)params.set('source',String(source))
                if(filter)params.set("filter","1")
                if(parent!==undefined)params.set('parent',String(parent))
                if(term.trim())params.set('search',term.trim())
                const result=await request(path+'?'+params)
                if (!active) return
                if(table && page>1 && !result.data.length){
                    setPage(Math.max(1,Math.ceil((result.meta?.total??0)/10)))
                    return
                }
                setRows(previous=>table||page===1?result.data:previous.concat(result.data))
                setTotal(result.meta?.total??0)
            } catch(e) {
                if(active){
                    setError((e as Error).message)
                    if(table)setRows([])
                }
            } finally {
                if(active)setLoading(false)
            }
        },term&&page===1?250:0)
        return ()=>{active=false;clearTimeout(timer)}
    },[open,table,term,page,path,request,attempt,parent,source])
    const input=useRef<HTMLInputElement>(null)
    const policy=field.upload&&field.media?media?.policy?.(field.media!=='file'):undefined
    async function upload(file:File){
        if(!policy||!media?.upload)return
        try{
            setError('')
            policy.check(file)
            const next=await media.upload(file)
            const added={id:next,label:file.name}
            setLabels(field.many?[...labels,added]:[added])
            onChange?.(field.many?[...(Array.isArray(value)?value:[]),next]:next)
        }catch(e){setError((e as Error).message)}
    }
    const pickerLabel=editorText.tablePicker+' · '+field.label
    const failure=error&&<Alert type="error" title={error} action={<Button onClick={()=>setAttempt(n=>n+1)}>{text.retry}</Button>}/>
    function closeTable(){
        setDraft(undefined)
        browse([])
    }
    return <div className="relation-lookup">
        <Select id={id} allowClear value={value??undefined} open={open}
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
                {failure||
                    rows.length<total&&<Button block type="link" loading={loading} onClick={()=>setPage(n=>n+1)}>{editorText.loadMore}</Button>}
            </div>}/>
        <Tooltip title={editorText.tablePicker}>
            <Button icon={<TableOutlined/>} aria-label={pickerLabel} onClick={()=>{
                setOpen(false)
                browse([])
                setDraft(labels)
            }}/>
        </Tooltip>
        {field.media&&media&&<div style={{gridColumn:'1/-1',display:'flex',alignItems:'center',flexWrap:'wrap',gap:8,overflowWrap:'anywhere'}}>
            {labels.map(item=>attachment(media.base,field,item))}
            {policy&&<>
                <input type="file" hidden id={id+'-upload'} ref={input} accept={policy.accept} onChange={e=>{
                    const file=e.target.files?.[0]
                    e.target.value=''
                    if(file)void upload(file)
                }}/>
                <Button size="small" title={policy.hint} aria-label={moduleText.uploadFile+' · '+field.label}
                    disabled={!policy.accept||(field.many&&labels.length>=field.max)?true:undefined}
                    onClick={()=>input.current?.click()}>{moduleText.uploadFile}</Button>
            </>}
            {error&&!open&&!table&&<Alert type="error" title={error}/>}
        </div>}
        {draft&&<Modal open className="relation-picker" title={pickerLabel} onCancel={closeTable}
            okButtonProps={{disabled:loading||!!error}} onOk={()=>{
                setLabels(draft)
                onChange?.(field.many?draft.map(row=>row.id):draft[0]?.id??null)
                closeTable()
            }}>
            <Input.Search allowClear value={term} aria-label={field.label} placeholder={field.label}
                onSearch={()=>setAttempt(n=>n+1)} onChange={event=>search(event.target.value)}/>
            <div className="relation-picked">
                <span>{draft.length} / {field.max}</span>
                {draft.map(item=><Tag key={item.id} closable onClose={()=>setDraft(draft.filter(v=>v.id!==item.id))}>
                    {item.label} · {item.id}
                </Tag>)}
            </div>
            {failure||<Table<Choice> size="small" rowKey="id" dataSource={rows} loading={loading}
                columns={[{title:'ID',dataIndex:'id',width:94},{title:field.label,dataIndex:'label'}]}
                pagination={{current:page,pageSize:10,total,showSizeChanger:false,simple:true,hideOnSinglePage:true,
                    onChange:n=>{setRows([]);setPage(n)}}}
                rowSelection={{type:field.many?'checkbox':'radio',hideSelectAll:true,preserveSelectedRowKeys:true,
                    selectedRowKeys:draft.map(row=>row.id),
                    getCheckboxProps:item=>({'aria-label':item.label+' · '+item.id,
                        disabled:field.many&&draft.length>=field.max&&!draft.some(v=>v.id===item.id)}),
                    onChange:keys=>{
                        if(keys.length>field.max)return
                        const choices=new Map([...draft,...rows].map(item=>[item.id,item]))
                        setDraft(keys.flatMap(key=>choices.get(Number(key))??[]))
                    }
                }}/>}
        </Modal>}
    </div>
}

export function Relations({fields,related,resource,request,mode,media}:{
    media?:Media
    fields?:Relation[]; related?:Related; resource:string; request:Request; mode:'view'|'create'|'edit'
}) {
    return <>{fields?.map(field=>{
        const choices=related?.[field.name]
        if(mode!=='create'&&!choices)return null
        if(mode==='view'||!field.writable)return choices&&<Descriptions key={field.name} column={1}
            items={[{key:field.name,label:field.label,children:choices.length?field.media&&media?<div style={{display:'flex',gap:8,flexWrap:'wrap',overflowWrap:'anywhere'}}>{choices.map(c=>attachment(media.base,field,c))}</div>:choices.map(c=><Tag key={c.id}>{c.label}</Tag>):'—'}]}/>
        const input=(source?:number)=> <Form.Item name={field.name} label={field.label} key={field.name}>
            {field.depends_on&&!source?<Select disabled/>:
                <Lookup key={source} source={source} media={media} field={field} initial={choices} path={resource+'/options/'+field.name} request={request}/>}
        </Form.Item>
        const key=field.depends_on
        // 上级变化时卸载旧选择器，清理搜索、翻页、弹窗及未完成的请求。
        return key?<Form.Item key={field.name} noStyle dependencies={[key]}>
            {({getFieldValue})=>input(getFieldValue(key))}
        </Form.Item>:input()
    })}</>
}
