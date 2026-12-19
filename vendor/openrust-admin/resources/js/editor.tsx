import { useRef, useState } from 'react'
import { Button, ConfigProvider, Input, Segmented, Space, Tooltip } from 'antd'
import { BoldOutlined, CodeOutlined, ItalicOutlined, LinkOutlined, OrderedListOutlined, UnorderedListOutlined } from '@ant-design/icons'
import Markdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { ui } from './workspace'
import { language } from './languages'

export function Preview({value}:{value:string}) {
    return <article className="markdown" dir="auto"><Markdown remarkPlugins={[remarkGfm]} skipHtml components={{
        img:({alt})=><span>{alt}</span>,
        a:({href,children})=><a href={href} target="_blank" rel="noopener noreferrer">{children}</a>,
    }}>{value}</Markdown></article>
}

export function Editor({value='',onChange,id,max}:{value?:string;onChange?:(value:string)=>void;id?:string;max?:number}) {
    value=value??''
    const {componentDisabled}=ConfigProvider.useConfig()
    const [preview,setPreview] = useState(false)
    const area = useRef<React.ComponentRef<typeof Input.TextArea>>(null)
    function surround(left:string,right:string) {
        const input = area.current?.resizableTextArea?.textArea
        if (!input) return
        const {selectionStart:start,selectionEnd:end} = input
        onChange?.(value.slice(0,start)+left+value.slice(start,end)+right+value.slice(end))
        requestAnimationFrame(()=>{input.focus();input.setSelectionRange(start+left.length,end+left.length)})
    }
    const tools = [
        ['**','**',<BoldOutlined/>],['_','_',<ItalicOutlined/>],['## ','','H2'],['> ','','❞'],
        ['- ','',<UnorderedListOutlined/>],['1. ','',<OrderedListOutlined/>],['[','](https://)',<LinkOutlined/>],['`','`',<CodeOutlined/>],
    ] as const
    return <div className="editor">
        <div className="editor-bar"><Space size={1} wrap>{tools.map(([left,right,icon])=>{
            const title = left+'…'+right
            return <Tooltip title={title} key={left}><Button type="text" disabled={componentDisabled||preview} aria-label={title} onMouseDown={e=>e.preventDefault()} onClick={()=>surround(left,right)}>{icon}</Button></Tooltip>
        })}</Space>
        <Segmented options={[ui.write,ui.preview]} value={preview?ui.preview:ui.write} onChange={mode=>setPreview(mode===ui.preview)}/></div>
        {preview ? <Preview value={value}/> : <Input.TextArea variant="borderless" ref={area} id={id} value={value} onChange={e=>onChange?.(e.target.value)} autoSize={{minRows:14,maxRows:36}}/>}
        <footer>Markdown <span>{new Intl.NumberFormat(language).format(Array.from(value).length)}{max && ` / ${max}`}</span></footer>
    </div>
}
