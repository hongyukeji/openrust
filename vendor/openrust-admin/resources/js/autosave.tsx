import {useEffect,useRef,useState} from 'react'
import {Alert,Button,Space,type FormInstance} from 'antd'
import {language} from './languages'

type Draft={revision:number;fields:Record<string,string|null>}
type Editor={
    active:boolean;resource:string;user:number;fields:string[];id?:number;revision:number
    form:FormInstance;edited:()=>void
    request:<T>(path:string,method?:string,body?:unknown)=>Promise<{data:T}>
}
const translations={
    'zh-Hans':['文字已暂存 24 小时','有暂存的文字','版本已变化，请先核对再恢复','恢复文字','丢弃暂存','暂存不可用，请保留当前页面'],
    'zh-Hant':['文字已暫存 24 小時','有暫存的文字','版本已變更，請先核對再還原','還原文字','捨棄暫存','暫存無法使用，請保留目前頁面'],
    en:['Text autosaved for 24 hours','Unsaved text available','Revision changed. Check the current text before restoring.','Restore text','Discard autosave','Autosave unavailable. Keep this page open.']
}
const [saved,available,conflict,restore,discard,failed]=translations[language==='zh-Hans'||language==='zh-Hant'?language:'en']

// 浏览器只保存随机定位符，正文由宿主缓存管理。不同编辑页的暂存互不覆盖。
export function useAutosave({active,resource,user,fields,id,revision,request,form,edited}:Editor){
    const enabled=active&&fields.length>0
    const key=`openrust.autosave.${user}.${resource}.${id??'new'}`
    const path=(token:string)=>`${resource}/drafts/${token}${id?'?record='+id:''}`
    const [recovery,setRecovery]=useState<Draft>()
    const [status,setStatus]=useState<'ready'|'saved'|'failed'>('ready')
    const timer=useRef<number|undefined>(undefined)
    const pending=useRef(Promise.resolve())
    const touched=useRef(new Set<string>())
    const generation=useRef(0)
    const blocked=useRef(false)
    const current=useRef<string|undefined>(undefined)
    useEffect(()=>{
        if(!enabled)return
        let live=true
        try{
            const token=sessionStorage.getItem(key)
            if(token){
                current.current=token
                blocked.current=true
                request<{draft:Draft|null}>(path(token)).then(({data:{draft:data}})=>{
                    if(!live||current.current!==token)return
                    if(data)setRecovery(data)
                    else{
                        sessionStorage.removeItem(key)
                        current.current=undefined
                        blocked.current=false
                        if(touched.current.size)save()
                    }
                }).catch(()=>{if(live)setStatus('failed')})
            }
        }catch{setStatus('failed')}
        return ()=>{live=false;window.clearTimeout(timer.current)}
    },[enabled,key])
    function save(now=false,changes?:Record<string,unknown>){
        if(!enabled)return
        if(changes){
            const keys=fields.filter(k=>Object.hasOwn(changes,k))
            if(!keys.length)return
            for(const key of keys)touched.current.add(key)
        }
        if(blocked.current||!touched.current.size)return
        const version=++generation.current
        window.clearTimeout(timer.current)
        setStatus('ready')
        const write=()=>{
            const values=Object.fromEntries([...touched.current].map(k=>[k,form.getFieldValue(k)??null]))
            pending.current=pending.current.then(async()=>{
                const token=current.current??Array.from(crypto.getRandomValues(new Uint8Array(16)),v=>v.toString(16).padStart(2,'0')).join('')
                sessionStorage.setItem(key,token)
                current.current=token
                await request(path(token),'PUT',{revision,fields:values})
                if(generation.current===version)setStatus('saved')
            }).catch(()=>setStatus('failed'))
        }
        if(now)write()
        else timer.current=window.setTimeout(write,900)
    }
    async function clear(){
        if(!enabled)return
        window.clearTimeout(timer.current)
        ++generation.current
        touched.current.clear()
        await pending.current
        try{
            const token=current.current
            if(token){
                sessionStorage.removeItem(key)
                current.current=undefined
                await request(path(token),'DELETE')
            }
            setStatus('ready')
        }catch{setStatus('failed')}
        blocked.current=false
        setRecovery(undefined)
    }
    function recover(draft:Draft){
        form.setFieldsValue(Object.fromEntries(Object.entries(draft.fields).filter(([k])=>fields.includes(k))))
        edited()
        blocked.current=false
        setRecovery(undefined)
        save(false,draft.fields)
    }
    const notice=enabled&&(recovery?<Alert type="warning" showIcon title={revision===recovery.revision?available:conflict}
        description={<Space wrap><Button htmlType="button" onClick={()=>recover(recovery)}>{restore}</Button>
            <Button htmlType="button" onClick={clear}>{discard}</Button></Space>}/>:
        status!=='ready'&&<div role="status">{status==='saved'?saved:failed}</div>)
    return {save,clear,notice}
}
