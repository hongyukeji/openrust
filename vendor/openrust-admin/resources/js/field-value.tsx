import { Icon } from './workspace'
import { ZonePicker } from './zone'
import { ArrowDownOutlined, ArrowUpOutlined, DeleteOutlined } from '@ant-design/icons'
import { editorText, language, moduleText, rowText } from './languages'
import { Button, Transfer, Cascader, TreeSelect, Tag, Form, Checkbox, ColorPicker, Input, InputNumber, Progress, Radio, Rate, Select, Slider, Typography, type InputProps } from 'antd'
import { lazy, Suspense, useState, type ReactNode } from 'react'
import { HostField } from './host-component'

const RichText = lazy(()=>import('./rich-text'))

function RichField(props:React.ComponentProps<typeof RichText>) {
    return <Suspense fallback={<span>…</span>}><RichText {...props}/></Suspense>
}

type FixedChoices = {max:number;choices:[string,string][]}
type Parents = [string,string][]
type Pair = [string,string|null]
export type ListValue = string[] | Pair[]

export type ValueField = {
    kind:'text'|'email'|'url'|'date'|'time'|'utc_date_time'|'textarea'|'integer'|'boolean'
    copyable?:boolean
    control?:{component:string}|'hidden'|'password'|'mobile'|'id_card'|'icon_picker'|'radio'|'checkbox'|'rich_text'|'code'|'json'|'color'|'rating'|{tree_select:Parents}|{cascader:Parents}|{region:Parents}|{tags:number}|{repeater:number}|{key_value:number}|{multi_select:FixedChoices}|{transfer:FixedChoices}|{after_or_equal:string}|{slider:{min:number;max:number}}|{decimal:number}|{money:{currency:string;places:number}}|{percent:number}
}

type ChoiceField = ValueField & {
    label:string
    options?:[string,string][]
    disabled_options?:string[]
}

// 新增主记录、子项和打开动作表单时共用初值。编辑已有记录优先保留实际值。
export function fieldDefaults(fields: (ValueField & {name:string; initial?:string; disabled_options?:string[]})[]) {
    const values:Record<string,unknown>={}
    for(const f of fields){
        if(f.control==='checkbox')values[f.name]=false
        else if(f.initial&&!f.disabled_options?.includes(f.initial))values[f.name]=f.initial
    }
    return values
}

// 显式区分标量类型，必填复选框允许提交 false，整数允许提交 0。
export function requiredRule(field:ValueField) {
    if(typeof field.control==='object'&&('tags' in field.control||'repeater' in field.control||'multi_select' in field.control||'transfer' in field.control||'key_value' in field.control))
        return {required:true,type:'array' as const,min:1}
    if(field.kind==='boolean')return {required:true,type:'boolean' as const}
    if(field.kind==='integer')return {required:true,type:'integer' as const}
    return {required:true,whitespace:field.kind==='text'}
}

type TemporalKind = 'date'|'time'|'utc_date_time'

type TextInputProps=Omit<InputProps,'value'|'onChange'> & {
    value?:string|null; onChange?:(value:string|null)=>void
}

// 原生控件会省略为零的秒。时间点直接编辑 UTC 墙钟值，避开本机时区和夏令时转换。
function TemporalInput({kind,value,onChange,...props}: TextInputProps & {kind:TemporalKind}) {
    const utc=kind==='utc_date_time'
    return <Input {...props} type={utc?'datetime-local':kind} suffix={utc?<ZonePicker value={value} onChange={onChange} min={props.min}/>:undefined}
        step={1} value={utc?value?.replace(/Z$/,'')??'':value??''}
        onChange={event=>{
            const raw=event.target.value
            if(!raw){onChange?.(null);return}
            const seconds=kind!=='date'&&raw.length===(utc?16:5)?':00':''
            onChange?.(raw+seconds+(utc?'Z':''))
        }}/>
}

// 金额和百分数从输入到提交始终使用原始十进制文本，保留末尾的零。
function decimalUnit({control}:ValueField) {
    if(typeof control!=='object'||!control)return
    if('money' in control)return control.money.currency
    if('percent' in control)return '%'
}

function DecimalInput({value,onChange,...props}:TextInputProps) {
    return <Input {...props} inputMode="decimal" value={value??''}
        onChange={event=>onChange?.(event.target.value||null)}/>
}

function CodeInput({value,onChange,...props}: Omit<React.ComponentProps<typeof Input.TextArea>,'value'|'onChange'> & {
    value?:string|null; onChange?:(value:string|null)=>void
}){
    return <Input.TextArea {...props} dir="ltr" style={{fontFamily:'monospace'}} spellCheck={false}
        autoSize={{minRows:4,maxRows:14}} value={value??''} onChange={event=>onChange?.(event.target.value||null)}/>
}

type IntegerProps={value?:number|null;onChange?:(value:number|null)=>void;id?:string;label:string}

function RangeInput({value,onChange,id,label,min,max}:IntegerProps & {min:number;max:number}) {
    return <div style={{display:'flex',alignItems:'center',gap:12}}>
        <Slider aria-label={label} min={min} max={max} style={{flex:1}} value={value??min} onChange={onChange}/>
        <InputNumber id={id} aria-label={label} value={value} min={min} max={max} precision={0} onChange={onChange}/>
    </div>
}

function Stars({value,onChange,id,label}:IntegerProps){
    return <Rate id={id} aria-label={label} value={value??0} onChange={stars=>onChange?.(stars||null)}/>
}

const rgb=/^#[0-9a-f]{6}$/i

function ColorInput({value,onChange,label,...props}:TextInputProps & {label:string}) {
    const color=value&&rgb.test(value)?value:null
    return <div style={{display:'flex',gap:8}}>
        <ColorPicker aria-label={label} disabledAlpha format="hex" value={color}
            onChange={v=>onChange?.(v.toHexString())}/>
        <Input {...props} placeholder="#1677ff" dir="ltr" allowClear value={value??''}
            onChange={event=>onChange?.(event.target.value||null)}/>
    </div>
}

// 只观察所在行的起点。两端仍以原始列名提交，不因修改起点而悄悄重写终点。
function EndInput({start,row,kind,...props}:TextInputProps & {start:string;row?:[string,number];kind:TemporalKind}) {
    const form=Form.useFormInstance()
    const min=Form.useWatch(values=>row?values[row[0]]?.[row[1]]?.[start]:values[start], form)
    return <TemporalInput {...props} kind={kind} min={typeof min==='string'?min.replace(/Z$/,''):undefined}/>
}

const pairTitles={
    en:['Key','Value'],'zh-Hans':['键','值'],'zh-Hant':['鍵','值'],ja:['キー','値'],ko:['키','값'],
    fr:['Clé','Valeur'],de:['Schlüssel','Wert'],es:['Clave','Valor'],pt:['Chave','Valor'],it:['Chiave','Valore'],
    ru:['Ключ','Значение'],ar:['المفتاح','القيمة'],hi:['कुंजी','मान'],id:['Kunci','Nilai'],vi:['Khóa','Giá trị'],
    th:['คีย์','ค่า'],tr:['Anahtar','Değer'],nl:['Sleutel','Waarde']
}[language]

function PairInput({value,onChange,id,label,max}:{
    value?:Pair[]|null;onChange?:(value:Pair[])=>void;id?:string;label:string;max:number
}){
    const rows=value??[]
    return <div id={id} role="group" aria-label={label} style={{display:'grid',gap:8}}>
        {rows.map((row,i)=><div key={i} style={{display:'grid',alignItems:'start',gridTemplateColumns:'minmax(0,2fr) minmax(0,3fr) auto',gap:6}}>
            {row.map((text,j)=><Input key={j} aria-label={pairTitles[j]+' '+(i+1)} placeholder={pairTitles[j]}
                value={text??''} onChange={event=>{
                    const next:Pair=[...row]
                    next[j]=event.target.value
                    onChange?.(rows.map((item,k)=>k===i?next:item))
                }}/>)}
            <Button type="text" danger icon={<DeleteOutlined/>} aria-label={rowText.remove+' '+(i+1)}
                onClick={()=>onChange?.(rows.filter((_,k)=>k!==i))}/>
        </div>)}
        <Button type="dashed" disabled={rows.length>=max?true:undefined} onClick={()=>onChange?.([...rows,['','']])}>{editorText.addRow}</Button>
    </div>
}

function Repeater({value,onChange,id,label,max}:{
    value?:string[]|null;onChange?:(value:string[])=>void;id?:string;label:string;max:number
}) {
    const rows=value??[]
    const seen=new Set<string>()
    const {status}=Form.Item.useStatus()
    function move(i:number,to:number){
        const next=rows.slice()
        next.splice(to,0,...next.splice(i,1))
        onChange?.(next)
    }
    return <div id={id} role="group" aria-label={label} style={{display:'grid',gap:8}}>
        {rows.map((row,i)=>{
            const key=row.trim()
            const invalid=!key||seen.has(key)||Array.from(key).length>500||/[\u0000-\u001f\u007f-\u009f]/.test(key)
            seen.add(key)
            return <div key={i} style={{display:'grid',gridTemplateColumns:'minmax(0,1fr) auto auto auto',gap:2}}>
                <Input aria-label={label+' '+(i+1)} aria-invalid={invalid&&status==='error'}
                    style={invalid&&status==='error'?{borderWidth:2}:undefined} value={row} onChange={event=>onChange?.(rows.map((v,j)=>i===j?event.target.value:v))}/>
                <Button type="text" aria-label={moduleText.up+' '+(i+1)} icon={<ArrowUpOutlined/>}
                    disabled={i===0?true:undefined} onClick={()=>move(i,i-1)}/>
                <Button type="text" aria-label={moduleText.down+' '+(i+1)} icon={<ArrowDownOutlined/>}
                    disabled={i===rows.length-1?true:undefined} onClick={()=>move(i,i+1)}/>
                <Button type="text" danger aria-label={rowText.remove+' '+(i+1)} icon={<DeleteOutlined/>}
                    onClick={()=>onChange?.(rows.filter((_,j)=>i!==j))}/>
            </div>
        })}
        <Button type="dashed" disabled={rows.length>=max?true:undefined} onClick={()=>onChange?.([...rows,''])}>{editorText.addRow}</Button>
    </div>
}

type OptionNode = {value:string;label:string;title:string;disabled:boolean;children?:OptionNode[]}

export function optionLabel(field:ValueField,key:unknown,label:ReactNode) {
    if(field.control!=='icon_picker'||typeof key!=='string')return label
    return <span><span aria-hidden="true"><Icon name={key}/></span> {label}</span>
}

function IconChoice({field,value,onChange,id}:{
    field:ChoiceField;value?:string|null;id?:string;onChange?:(key:string|null)=>void
}) {
    return <Select id={id} aria-label={field.label} allowClear showSearch={{optionFilterProp:'label'}}
        value={value??undefined} onChange={key=>onChange?.(key??null)}
        options={field.options?.map(([value,label])=>({value,label,disabled:field.disabled_options?.includes(value)}))}
        optionRender={({value,label})=>optionLabel(field,value,label)}
        labelRender={({value,label})=>optionLabel(field,value,label??value)}/>
}

function NestedChoice({field,parents,cascade,leafOnly,value,onChange,id}:{
    field:ChoiceField;parents:Parents;cascade:boolean;leafOnly?:boolean;value?:string|null;id?:string;onChange?:(key:string|null)=>void
}) {
    const nodes=new Map<string,OptionNode>()
    for(const [key,label] of field.options??[])nodes.set(key,{
        value:key,label,title:label,disabled:!!field.disabled_options?.includes(key)
    })
    const links=new Map(parents)
    const roots:OptionNode[]=[]
    for(const node of nodes.values()){
        const key=links.get(node.value)
        const parent=key&&nodes.get(key)
        if(parent)(parent.children??=[]).push(node)
        else roots.push(node)
    }
    if(!cascade)return <TreeSelect id={id} aria-label={field.label} allowClear showSearch treeNodeFilterProp="title"
        treeData={roots} value={value??undefined} onChange={key=>onChange?.(key??null)}/>
    // UI 用路径回显，服务端、初始值和条件规则始终使用同一个选项键。
    const path:string[]=[]
    for(let key=value;key&&path.length<nodes.size;key=links.get(key))path.unshift(key)
    return <Cascader id={id} aria-label={field.label} options={roots} changeOnSelect={!leafOnly} showSearch
        value={path} onChange={keys=>onChange?.(keys?.at(-1)??null)}/>
}

function TransferInput({value,onChange,label,max,choices,id}:FixedChoices & {
    value?:string[]|null; onChange?:(keys:string[])=>void; label:string; id?:string
}) {
    const [checked,setChecked]=useState<string[]>([])
    const target=value??[]
    const available=Math.max(0,max-target.length)
    const adding=checked.filter(key=>!target.includes(key))
    const data=choices.map(([key,title])=>({key,title,
        disabled:!target.includes(key)&&!adding.includes(key)&&adding.length>=available}))
    return <div id={id} role="group" aria-label={label}>
        <Transfer dataSource={data} render={item=>item.title} showSearch showSelectAll={false}
            styles={{section:{flex:1,minWidth:0,width:0}}} targetKeys={target} selectedKeys={checked}
            onSelectChange={(left,right)=>setChecked([...left.slice(0,available),...right].map(String))}
            onChange={keys=>{
                if(keys.length>max)return
                setChecked([])
                onChange?.(keys.map(String))
            }}/>
        <small>{target.length} / {max}</small>
    </div>
}

export function controlInput(field:ChoiceField,row?:[string,number]) {
    const control=field.control
    if(typeof control==='object'){
        if('component' in control)return <HostField key={control.component} label={field.label} name={control.component}/>
        if('tree_select' in control)return <NestedChoice field={field} parents={control.tree_select} cascade={false}/>
        if('region' in control)return <NestedChoice field={field} parents={control.region} cascade leafOnly/>
        if('cascader' in control)return <NestedChoice field={field} parents={control.cascader} cascade/>
        if('repeater' in control)return <Repeater label={field.label} max={control.repeater}/>
        if('tags' in control)return <Select mode="tags" maxCount={control.tags} allowClear/>
        if('transfer' in control)return <TransferInput label={field.label} {...control.transfer}/>
        if('multi_select' in control)return <Select mode="multiple" maxCount={control.multi_select.max} allowClear
            options={control.multi_select.choices.map(([value,label])=>({value,label}))}/>
        if('key_value' in control)return <PairInput label={field.label} max={control.key_value}/>
    }
    if(typeof field.control==='object'&&'after_or_equal' in field.control&&(field.kind==='date'||field.kind==='time'||field.kind==='utc_date_time'))
        return <EndInput kind={field.kind} row={row} start={field.control.after_or_equal}/>
    if(field.control==='password')return <Input.Password aria-label={field.label} autoComplete="new-password"/>
    if(field.control==='mobile')return <Input aria-label={field.label} type="tel" autoComplete="off" maxLength={16}/>
    if(field.control==='id_card')return <Input aria-label={field.label} autoComplete="off" maxLength={18}/>
    if(field.control==='color')return <ColorInput label={field.label}/>
    if(field.control==='rating')return <Stars label={field.label}/>
    if(typeof field.control==='object'&&'slider' in field.control)return <RangeInput label={field.label} {...field.control.slider}/>
    if(field.control==='rich_text')return <RichField label={field.label}/>
    if(field.control==='code'||field.control==='json')return <CodeInput/>
    if(typeof field.control==='object')return <DecimalInput suffix={decimalUnit(field)}/>
    if(field.kind==='date'||field.kind==='time'||field.kind==='utc_date_time')return <TemporalInput kind={field.kind}/>
    if(field.control==='checkbox')return <Checkbox aria-label={field.label}/>
    if(!field.options)return null
    if(field.control==='icon_picker')return <IconChoice field={field}/>
    const options=field.options.map(([value,label])=>({value,label,disabled:field.disabled_options?.includes(value)}))
    return field.control==='radio'
        ? <Radio.Group aria-label={field.label} options={options}/>
        : <Select options={options}/>
}

export function inputType(field:ValueField) {
    return field.kind==='email'||field.kind==='url'?field.kind:'text'
}

// 详情还可能包含通过导入或业务代码写入的值。非网页地址和带凭据的链接仅按文本显示。
function webAddress(value:string) {
    if(!/^https?:\/\/[^/?#]/i.test(value)||/[\s\\]/u.test(value))return
    try {
        const url=new URL(value)
        if(!url.username&&!url.password)return url.href
    } catch {return}
}

// 只对小文档做展示缩进。数值精度、重复键、转义或键顺序变化时保留原文。
function jsonPreview(source:string) {
    if(source.length>8192)return source
    try {
        const pretty=JSON.stringify(JSON.parse(source),null,2)
        const compact=(text:string)=>text.replace(/"(?:[^"\\]|\\.)*"|\s+/g,token=>token.startsWith('"')?token:'')
        return compact(pretty)===compact(source)?pretty:source
    } catch {return source}
}

export function fieldValue(field:ValueField,value:string|number|ListValue,content:ReactNode=value) {
    if(Array.isArray(value)){
        if(!value.length)return '—'
        const control=field.control
        if(typeof control==='object'&&'repeater' in control){
            const list=<ol style={{margin:0,paddingInlineStart:22,overflowWrap:'anywhere'}}>{value.map((line,i)=><li key={i}>{line}</li>)}</ol>
            return field.copyable?<Typography.Paragraph copyable={{text:JSON.stringify(value)}}>{list}</Typography.Paragraph>:list
        }
        const options=typeof control!=='object'?[]:'multi_select' in control?control.multi_select.choices:
            'transfer' in control?control.transfer.choices:[]
        const tags=value.map(item=>{
            const [key,text]=Array.isArray(item)?item:[item,options.find(([key])=>key===item)?.[1]??item]
            return <Tag key={key} style={{maxWidth:'100%',whiteSpace:'normal',overflowWrap:'anywhere'}}>
                {Array.isArray(item)&&<strong>{key} = </strong>}{text}
            </Tag>
        })
        return field.copyable?<Typography.Text copyable={{text:JSON.stringify(value)}}>{tags}</Typography.Text>:tags
    }
    if(typeof value==='string'&&field.control==='rich_text')
        return <RichField value={value} preview copy={field.copyable}/>
    if(typeof value==='string'&&(field.control==='code'||field.control==='json')){
        const source=field.control==='json'?jsonPreview(value):value
        const copy=field.copyable&&<Typography.Text copyable={{text:value}}/>
        return <div>{copy}<pre dir="ltr" style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere',maxHeight:320,overflow:'auto',margin:0}}><code>{source}</code></pre></div>
    }
    if(field.control==='color'&&typeof value==='string'&&rgb.test(value)){
        content=<bdi dir="ltr"><span aria-hidden="true" style={{display:'inline-block',width:'1em',height:'1em',verticalAlign:'middle',
            borderRadius:3,border:'1px solid currentColor',backgroundColor:value}}/> {content}</bdi>
    }
    const unit=decimalUnit(field)
    if(unit&&value!=='')content=<bdi dir="ltr">{content}{unit==='%'?'':' '}{unit}</bdi>
    if(unit==='%'&&value!==''&&Number(value)>=0&&Number(value)<=100){
        content=<div>{content}<Progress aria-hidden="true" size="small" showInfo={false} percent={Number(value)}/></div>
    }
    if(field.control==='rating'&&/^[1-5]$/.test(String(value))){
        content=<span>{content}/5 <span aria-hidden="true">★</span></span>
    }
    const url=field.kind==='url'&&typeof value==='string'?webAddress(value):undefined
    const body=url?<a href={url} target="_blank" rel="noopener noreferrer">{content}</a>:content
    if(!field.copyable||value==='')return body
    return <Typography.Text style={{overflowWrap:'anywhere'}} copyable={{text:String(value)}}>{body}</Typography.Text>
}
