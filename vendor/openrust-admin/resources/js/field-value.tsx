import { DeleteOutlined } from '@ant-design/icons'
import { editorText, language, rowText } from './languages'
import { Button, Tag, Form, Checkbox, ColorPicker, Input, InputNumber, Progress, Radio, Rate, Select, Slider, Typography, type InputProps } from 'antd'
import type { ReactNode } from 'react'

type Pair = [string,string|null]
export type ListValue = string[] | Pair[]

export type ValueField = {
    kind:'text'|'email'|'url'|'date'|'time'|'utc_date_time'|'textarea'|'integer'|'boolean'
    copyable?:boolean
    control?:'radio'|'checkbox'|'code'|'json'|'color'|'rating'|{tags:number}|{key_value:number}|{multi_select:{max:number;choices:[string,string][]}}|{after_or_equal:string}|{slider:{min:number;max:number}}|{decimal:number}|{money:{currency:string;places:number}}|{percent:number}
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
    if(typeof field.control==='object'&&('tags' in field.control||'multi_select' in field.control||'key_value' in field.control))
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
    return <Input {...props} type={utc?'datetime-local':kind} suffix={utc?'UTC':undefined}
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

export function controlInput(field:ChoiceField,row?:[string,number]) {
    const control=field.control
    if(typeof control==='object'){
        if('tags' in control)return <Select mode="tags" maxCount={control.tags} allowClear/>
        if('multi_select' in control)return <Select mode="multiple" maxCount={control.multi_select.max} allowClear
            options={control.multi_select.choices.map(([value,label])=>({value,label}))}/>
        if('key_value' in control)return <PairInput label={field.label} max={control.key_value}/>
    }
    if(typeof field.control==='object'&&'after_or_equal' in field.control&&(field.kind==='date'||field.kind==='utc_date_time'))
        return <EndInput kind={field.kind} row={row} start={field.control.after_or_equal}/>
    if(field.control==='color')return <ColorInput label={field.label}/>
    if(field.control==='rating')return <Stars label={field.label}/>
    if(typeof field.control==='object'&&'slider' in field.control)return <RangeInput label={field.label} {...field.control.slider}/>
    if(field.control==='code'||field.control==='json')return <CodeInput/>
    if(typeof field.control==='object')return <DecimalInput suffix={decimalUnit(field)}/>
    if(field.kind==='date'||field.kind==='time'||field.kind==='utc_date_time')return <TemporalInput kind={field.kind}/>
    if(field.control==='checkbox')return <Checkbox aria-label={field.label}/>
    if(!field.options)return null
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
        const options=typeof field.control==='object'&&'multi_select' in field.control?field.control.multi_select.choices:[]
        const tags=value.map(item=>{
            const [key,text]=Array.isArray(item)?item:[item,options.find(([key])=>key===item)?.[1]??item]
            return <Tag key={key} style={{maxWidth:'100%',whiteSpace:'normal',overflowWrap:'anywhere'}}>
                {Array.isArray(item)&&<strong>{key} = </strong>}{text}
            </Tag>
        })
        return field.copyable?<Typography.Text copyable={{text:JSON.stringify(value)}}>{tags}</Typography.Text>:tags
    }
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
