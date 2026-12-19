import { Checkbox, Input, Radio, Select, Typography, type InputProps } from 'antd'
import type { ReactNode } from 'react'

export type ValueField = {
    kind:'text'|'email'|'url'|'date'|'time'|'utc_date_time'|'textarea'|'integer'|'boolean'
    copyable?:boolean
    control?:'radio'|'checkbox'|{decimal:number}|{money:{currency:string;places:number}}|{percent:number}
}

type ChoiceField = ValueField & {
    label:string
    options?:[string,string][]
    disabled_options?:string[]
}

// 显式区分标量类型，必填复选框允许提交 false，整数允许提交 0。
export function requiredRule(field:ValueField) {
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

export function controlInput(field:ChoiceField) {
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

export function fieldValue(field:ValueField,value:string|number,content:ReactNode=value) {
    const unit=decimalUnit(field)
    if(unit&&value!=='')content=<bdi dir="ltr">{content}{unit==='%'?'':' '}{unit}</bdi>
    const url=field.kind==='url'&&typeof value==='string'?webAddress(value):undefined
    const body=url?<a href={url} target="_blank" rel="noopener noreferrer">{content}</a>:content
    if(!field.copyable||value==='')return body
    return <Typography.Text style={{overflowWrap:'anywhere'}} copyable={{text:String(value)}}>{body}</Typography.Text>
}
