import { useEffect, useRef, useState } from 'react'
import { Button, ConfigProvider, Space, Typography } from 'antd'
import { BoldOutlined, ItalicOutlined, UnderlineOutlined, StrikethroughOutlined } from '@ant-design/icons'
import Quill, { Delta } from 'quill/core'
import Bold from 'quill/formats/bold'
import Italic from 'quill/formats/italic'
import Underline from 'quill/formats/underline'
import Strike from 'quill/formats/strike'
import 'quill/dist/quill.core.css'

const formats={bold:Bold,italic:Italic,underline:Underline,strike:Strike}
const icons={bold:BoldOutlined,italic:ItalicOutlined,underline:UnderlineOutlined,strike:StrikethroughOutlined}
const names=Object.keys(formats) as (keyof typeof formats)[]
names.forEach(name=>Quill.register(formats[name]))

type Run={insert:string;attributes?:Partial<Record<keyof typeof formats,boolean>>}
type Props={value?:string|null;onChange?:(value:string|null)=>void;id?:string;label?:string;preview?:boolean;copy?:boolean}

// 只把已知的文字和样式送入编辑器，异常存量内容保留原文。
function read(value:string):Run[]|null {
    try {
        const doc=JSON.parse(value)
        if(Object.keys(doc).length!==1||!Array.isArray(doc.ops)||!doc.ops.length||doc.ops.length>1024)return null
        for(const op of doc.ops){
            if(typeof op.insert!=='string'||Object.keys(op).some(k=>k!=='attributes'&&k!=='insert'))return null
            const style=op.attributes
            if(style!==undefined&&(typeof style!=='object'||!style||Array.isArray(style)||
                Object.entries(style).some(([k,v])=>!Object.hasOwn(formats,k)||typeof v!=='boolean')))return null
        }
        return doc.ops.at(-1).insert.endsWith('\n')?doc.ops:null
    }catch{return null}
}

export default function RichText(props:Props){
    const ops=props.value?read(props.value):[]
    if(!ops)return <Typography.Text type="warning">{props.value}</Typography.Text>
    if(!props.preview)return <Input {...props} ops={ops}/>
    const text=ops.map(op=>op.insert).join('').slice(0,-1)
    return <Typography.Text style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere'}} copyable={props.copy&&{text}}>
        {ops.map(({insert,attributes:a},i)=><span key={i} style={{fontWeight:a?.bold?700:undefined,fontStyle:a?.italic?'italic':undefined,
            textDecoration:[a?.underline?'underline':'',a?.strike?'line-through':''].join(' ').trim()||undefined}}>
            {i===ops.length-1?insert.slice(0,-1):insert}
        </span>)}
    </Typography.Text>
}

function Input({ops,value,onChange,id,label}:Props & {ops:Run[]}) {
    const host=useRef<HTMLDivElement>(null)
    const editor=useRef<Quill|null>(null)
    const saved=useRef<string|null>(null)
    const change=useRef(onChange)
    const [active,setActive]=useState<Record<string,unknown>>({})
    const {componentDisabled}=ConfigProvider.useConfig()
    useEffect(()=>{change.current=onChange},[onChange])
    useEffect(()=>{
        const node=document.createElement('div')
        host.current!.append(node)
        const q=new Quill(node,{formats:names,modules:{uploader:{mimetypes:[]}}})
        editor.current=q
        q.root.setAttribute('role','textbox')
        q.root.setAttribute('aria-multiline','true')
        Object.assign(node.style,{font:'inherit',height:'auto'})
        Object.assign(q.root.style,{minHeight:'9em',maxHeight:'24em',overflowWrap:'anywhere'})
        q.on('editor-change',()=>{
            const range=q.getSelection()
            setActive(range?q.getFormat(range):{})
        })
        q.on('text-change',(_delta,_before,source)=>{
            if(source!=='user')return
            saved.current=q.getLength()===1?null:JSON.stringify(q.getContents())
            change.current?.(saved.current)
        })
        return ()=>{
            q.off('text-change')
            q.off('editor-change')
            q.scroll.observer.disconnect()
            editor.current=null
            saved.current=null
            node.remove()
        }
    },[])
    useEffect(()=>{
        const q=editor.current!
        q.root.id=id??''
        q.root.setAttribute('aria-label',label??'')
        q.enable(!componentDisabled)
    },[id,label,componentDisabled])
    useEffect(()=>{
        if(saved.current===(value??null))return
        const q=editor.current!
        saved.current=value??null
        q.setContents(new Delta(ops),'silent')
        q.history.clear()
    },[ops,value])
    return <div className="editor">
        <div className="editor-bar"><Space size={1} wrap>{names.map(name=>{
            const Icon=icons[name]
            return <Button key={name} type={active[name]?'primary':'text'} aria-label={name} aria-pressed={!!active[name]}
                onMouseDown={e=>e.preventDefault()} onClick={()=>{
                    const q=editor.current!
                    q.focus()
                    q.format(name,!q.getFormat()[name],'user')
                }}><Icon/></Button>
        })}</Space></div>
        <div ref={host} onPasteCapture={e=>{
            e.preventDefault()
            e.stopPropagation()
            const q=editor.current!
            const text=e.clipboardData.getData('text/plain').replace(/\r\n?/g,'\n')
            const range=q.getSelection()
            if(!text||!range||!q.isEnabled())return
            q.updateContents(new Delta().retain(range.index).delete(range.length).insert(text),'user')
            q.setSelection(range.index+text.length,0,'silent')
        }}/>
    </div>
}
