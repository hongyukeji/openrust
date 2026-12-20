import { Alert, ConfigProvider, Input } from 'antd'
import { createElement, useEffect, useRef, useState, type FormEvent } from 'react'
import { notice } from './languages'

// 资源只能声明元素名。模块地址由后台配置确定，页面和字段共用浏览器模块缓存。
async function load(name:string) {
    const url=document.getElementById('admin')?.dataset.components
    if(!url || !/^admin-[a-z0-9-]+$/.test(name))throw Error()
    await import(/* @vite-ignore */ url)
    if(!customElements.get(name))throw Error()
}

export function HostComponent({name,data}:{name:string;data:unknown}) {
    const host=useRef<HTMLDivElement>(null)
    const [error,setError]=useState(false)
    useEffect(()=>{
        const target=host.current!
        let active=true
        setError(false)
        load(name).then(()=>{
            if(!active)return
            const element=document.createElement(name)
            Object.assign(element,{data})
            target.replaceChildren(element)
        }).catch(()=>{if(active)setError(true)})
        return ()=>{active=false;target.replaceChildren()}
    },[name,data])
    return <>{error&&<Alert type="error" title={`${notice.component} ${name}`}/>}<div ref={host}/></>
}

type Props = { name:string;label:string;id?:string;value?:string|null;onChange?:(value:string)=>void }

export function HostField({name,label,id,value,onChange}:Props) {
    const {componentDisabled:disabled}=ConfigProvider.useConfig()
    const [loaded,setLoaded]=useState<boolean>()
    useEffect(()=>{
        let active=true
        load(name).then(()=>{if(active)setLoaded(true)},()=>{if(active)setLoaded(false)})
        return ()=>{active=false}
    },[name])
    if(loaded===undefined)return <Input disabled value={value??''} id={id}/>
    if(!loaded)return <>
        <Alert type="warning" title={`${notice.component} ${name}`}/>
        <Input id={id} value={value??''} onChange={e=>onChange?.(e.target.value)}/>
    </>
    return createElement(name,{
        id,'aria-label':label,value:value??'',disabled:!!disabled,
        onInput:(event:FormEvent<HTMLElement & {value:string}>)=>{
            const next=event.currentTarget.value
            if(!disabled && typeof next==='string')onChange?.(next)
        },
    })
}
