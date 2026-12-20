import React, {useImperativeHandle, useState} from 'react'
import {Button, Divider, Form, Steps, Tabs} from 'antd'
import {ArrowLeftOutlined, ArrowRightOutlined} from '@ant-design/icons'
import {language} from './languages'

export type FormSection = {name:string;label:string;fields:string[];columns:number;collapsible:boolean}
export type FormLayout = 'sections'|'dividers'|'tabs'|'steps'
export type Flow = { reveal:(field:unknown)=>void; advance:()=>boolean }

export const discardMessage = {
    'zh-Hans':'放弃未保存的更改？','zh-Hant':'放棄未儲存的變更？',en:'Discard unsaved changes?',
    ja:'保存していない変更を破棄しますか？',ko:'저장하지 않은 변경사항을 취소할까요?',
    fr:'Abandonner les modifications non enregistrées ?',de:'Ungespeicherte Änderungen verwerfen?',
    es:'¿Descartar los cambios sin guardar?',pt:'Descartar alterações não salvas?',it:'Ignorare le modifiche non salvate?',
    ru:'Отменить несохранённые изменения?',ar:'هل تريد تجاهل التغييرات غير المحفوظة؟',hi:'बिना सहेजे बदलाव छोड़ें?',
    id:'Buang perubahan yang belum disimpan?',vi:'Bỏ thay đổi chưa lưu?',th:'ทิ้งการเปลี่ยนแปลงที่ยังไม่ได้บันทึกหรือไม่',
    tr:'Kaydedilmemiş değişiklikler silinsin mi?',nl:'Niet-opgeslagen wijzigingen verwijderen?',
}[language]

type BodyProps = {
    sections?:FormSection[]
    layout?:FormLayout
    controls:Map<string,React.ReactNode>
    ref:React.Ref<Flow>
    children:React.ReactNode
    submit:React.ReactNode
    exit:React.ReactNode
    busy:boolean
    standalone:boolean
}

type Controls=Map<string,React.ReactNode>

function groupControls(sections:FormSection[]|undefined,controls:Controls) {
    const pending=new Map(controls)
    const groups=(sections??[]).flatMap(section=>{
        const fields=section.fields.filter(name=>pending.delete(name))
        return fields.length?[{...section,fields}]:[]
    })
    return {groups,pending}
}

function renderSections(groups:FormSection[],controls:Controls,layout?:FormLayout,hideHeading=false) {
    return groups.map(section=>{
        const content=<div className="resource-form-grid" data-columns={section.columns}>
            {section.fields.map(name=><div key={name} data-control={name}>{controls.get(name)}</div>)}
        </div>
        if(section.collapsible)return <details key={section.name} className="resource-section" data-section={section.name} open>
            <summary>{section.label}</summary>{content}
        </details>
        return <section key={section.name} aria-label={section.label} data-section={section.name}
            className={layout==='dividers'?'resource-divider':'resource-section'}>
            {layout==='dividers'?<Divider titlePlacement="start">{section.label}</Divider>:!hideHeading&&<h3>{section.label}</h3>}
            {content}
        </section>
    })
}

export function DetailSections({sections,controls}:{sections:FormSection[];controls:Controls}) {
    const {groups,pending}=groupControls(sections,controls)
    return <>
        {renderSections(groups,controls)}
        {[...pending.values()]}
    </>
}

export function FormBody({sections,layout,controls,ref,children,submit,exit,busy,standalone}:BodyProps) {
    const form=Form.useFormInstance()
    const [active,change]=useState(0)
    const {groups,pending}=groupControls(sections,controls)
    const current=Math.min(active,Math.max(0,groups.length-1))
    const tabs=layout==='tabs'&&groups.length>1
    const steps=layout==='steps'&&groups.length>1
    const last=!steps||current===groups.length-1
    const root=React.useRef<HTMLDivElement>(null)
    function reveal(field:unknown) {
        const index=groups.findIndex(group=>group.fields.includes(String(field)))
        if(index<0)return
        change(index)
        const panel=root.current?.querySelectorAll('details.resource-section')
        panel?.forEach(node=>{
            if(node.getAttribute('data-section')===groups[index].name)node.setAttribute('open','')
        })
    }
    async function next() {
        try {
            await form.validateFields(groups[current].fields,{recursive:true})
            change(current+1)
        } catch (error) {
            const first=(error as {errorFields?:{name:string[]}[]}).errorFields?.[0]
            if(!first)throw error
            reveal(first.name[0])
            requestAnimationFrame(()=>form.scrollToField(first.name,{block:'center',focus:true}))
        }
    }
    useImperativeHandle(ref,()=>({reveal,advance(){
        if(last)return false
        if(!busy)void next()
        return true
    }}))
    const panels=renderSections(groups,controls,layout,tabs||steps)
    return <>
        <div ref={root}>
            {steps&&<Steps size="small" current={current} items={groups.map(group=>({title:group.label}))}/>}
            {tabs?<Tabs activeKey={groups[current].name} onChange={name=>change(groups.findIndex(g=>g.name===name))}
                items={groups.map((group,i)=>({key:group.name,label:group.label,forceRender:true,children:panels[i]}))}/>:
                panels.map((panel,i)=><div key={groups[i].name} hidden={steps&&i!==current}>{panel}</div>)}
            <div hidden={!last}>{[...pending.values()]}{children}</div>
        </div>
        <div className={standalone?'editor-actions':'drawer-actions'}>
            {steps&&current>0&&<Button disabled={busy} onClick={()=>change(current-1)} icon={<ArrowLeftOutlined/>}>{groups[current-1].label}</Button>}
            {last?submit:<Button type="primary" disabled={busy} onClick={next} icon={<ArrowRightOutlined/>} iconPlacement="end">{groups[current+1].label}</Button>}
            {exit}
        </div>
    </>
}
