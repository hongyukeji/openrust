import { useRef, useState } from 'react'
import { Alert, App, AutoComplete, Button, Card, Empty, Form, Input, Space, Tree, type TreeDataNode, type TreeProps } from 'antd'
import { ArrowDownOutlined, ArrowUpOutlined, FolderOpenOutlined } from '@ant-design/icons'
import { directoryText, language, moduleText, rowText, sections } from './languages'
import { groupOf } from './navigation'
import { Icon, type MenuItem } from './workspace'
import type { Request } from './roles'

const [find,changed,readAgain,discard]=language==='zh-Hans'?
    ['搜索名称、分组或资源键','其他人已调整菜单。请先核对本页草稿，再载入最新菜单。','放弃草稿并重新载入','放弃修改']:language==='zh-Hant'?
    ['搜尋名稱、分組或資源鍵','其他人已調整選單。請先核對本頁草稿，再載入最新選單。','捨棄草稿並重新載入','捨棄修改']:
    ['Search name, group or resource key','The menu changed. Review your draft before loading the latest menu.','Discard draft and reload','Discard changes']

function grouped(items:MenuItem[]) {
    const groups=new Map<string,MenuItem[]>()
    for(const item of items){
        const name=groupOf(item)
        if(!groups.has(name))groups.set(name,[])
        groups.get(name)!.push(item)
    }
    return [...groups.entries()]
}

export function MenuEditor({menus,request,reload}:{menus:MenuItem[];request:Request;reload:()=>Promise<void>}) {
    const {message}=App.useApp()
    const [items,setItems]=useState(menus)
    const [selected,select]=useState(menus[0].resource)
    const [saving,setSaving]=useState(false)
    const [query,search]=useState('')
    const [stale,conflict]=useState(false)
    const groups=grouped(items)
    const keyword=query.trim().toLowerCase()
    const matches=keyword?grouped(items.filter(i=>[i.label,i.resource,groupOf(i)].some(s=>s.toLowerCase().includes(keyword)))):groups
    const item=items.find(i=>i.resource===selected)!
    const siblings=groups.find(([name])=>name===groupOf(item))![1]
    const index=siblings.indexOf(item)
    function change(values:Partial<MenuItem>){
        setItems(items.map(i=>i===item?{...item,...values}:i))
    }
    function move(source:MenuItem,target:MenuItem,after:boolean){
        if(source===target)return
        const next=items.filter(i=>i!==source)
        const group=groupOf(source)===groupOf(target)?source.group:groupOf(target)
        next.splice(next.indexOf(target)+Number(after),0,{...source,group})
        setItems(next);select(source.resource)
    }
    const dragging=useRef<string>('')
    function moveGroup(from:string,to:string,after:boolean){
        const origin=groups.find(([name])=>`group:${name}`===from)
        const target=groups.find(([name])=>name===to)
        if(!origin||!target||origin===target)return
        const next=groups.filter(g=>g!==origin)
        next.splice(next.indexOf(target)+Number(after),0,origin)
        setItems(next.flatMap(g=>g[1]))
    }
    // 组标题的上半区会被树组件识别成上一行的间隙，标题本身始终接收整组或资源。
    function dropOnGroup(event:React.DragEvent<HTMLSpanElement>,name:string,children:MenuItem[]){
        if(!dragging.current)return
        event.preventDefault();event.stopPropagation()
        const source=items.find(i=>i.resource===dragging.current)
        if(source)move(source,children.at(-1)!,true)
        else {
            const rect=event.currentTarget.getBoundingClientRect()
            moveGroup(dragging.current,name,event.clientY>=rect.top+rect.height/2)
        }
    }
    const drop:TreeProps['onDrop']=({node,dragNode,dropPosition})=>{
        const after=dropPosition>Number(node.pos.split('-').at(-1))
        const group=groups.find(([name])=>`group:${name}`===node.key)
        const source=items.find(i=>i.resource===dragNode.key)
        if(source){
            const target=group?.[1].at(-1)??items.find(i=>i.resource===node.key)
            if(target)move(source,target,!!group||after)
        }else if(group)moveGroup(String(dragNode.key),group[0],after)
    }
    async function save(){
        setSaving(true)
        try{
            await request('menus','PUT',{items:groups.flatMap(g=>g[1]),original:menus})
            await reload()
            conflict(false)
            message.success(rowText.success)
        }catch(e){if((e as {status?:number}).status===409)conflict(true);else message.error((e as Error).message)}finally{setSaving(false)}
    }
    async function recover(){
        setSaving(true)
        try{await reload();setItems(menus);conflict(false)}catch(e){message.error((e as Error).message)}finally{setSaving(false)}
    }
    return <div className="menu-editor">
        <Card title={sections.menu}>
            <Input allowClear value={query} placeholder={find} onChange={e=>search(e.target.value)} style={{marginBottom:12}}/>
            {!matches.length?<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>:<Tree<TreeDataNode> key={keyword?'filtered':'all'} blockNode showIcon defaultExpandAll draggable={!saving&&!keyword} onDrop={drop}
            onDragStart={({node})=>{dragging.current=String(node.key)}} onDragEnd={()=>{dragging.current=''}}
            allowDrop={({dragNode,dropNode,dropPosition})=>{
                if(!dragNode.isLeaf)return !dropNode.isLeaf||dropPosition!==0
                return dropNode.isLeaf?dropPosition!==0:dropPosition===0
            }}
            selectedKeys={[selected]} onSelect={keys=>{if(keys.length)select(String(keys[0]))}}
            treeData={matches.map(([name,children])=>({key:`group:${name}`,title:<span onDragOver={e=>e.preventDefault()} onDrop={e=>dropOnGroup(e,name,children)}>{name}</span>,icon:<FolderOpenOutlined/>,selectable:false,
                children:children.map(i=>({key:i.resource,title:i.label||i.resource,icon:<Icon name={i.resource}/>,isLeaf:true}))}))}/>}</Card>
        <Card title={<Space><Icon name={selected}/>{item.label||selected}</Space>} extra={<Space>
            <Button disabled={saving||!!keyword||index===0} aria-label={moduleText.up} onClick={()=>move(item,siblings[index-1],false)} icon={<ArrowUpOutlined/>}/>
            <Button disabled={saving||!!keyword||index===siblings.length-1} aria-label={moduleText.down} onClick={()=>move(item,siblings[index+1],true)} icon={<ArrowDownOutlined/>}/>
        </Space>}><Form layout="vertical" disabled={saving} onFinish={save}>
            <Form.Item label={moduleText.resource}><Input value={selected} readOnly/></Form.Item>
            <Form.Item label={directoryText.name} required><Input maxLength={100} value={item.label} onChange={e=>change({label:e.target.value})}/></Form.Item>
            <Form.Item label={moduleText.group}><AutoComplete key={selected} value={item.group??''} placeholder={groupOf({...item,group:undefined})} allowClear
                options={groups.map(([value])=>({value}))} onChange={group=>change({group:group||undefined})}><Input maxLength={100}/></AutoComplete></Form.Item>
            {stale?<Alert type="warning" title={changed} description={<Button onClick={recover}>{readAgain}</Button>}/>:
                <Space wrap><Button type="primary" htmlType="submit" loading={saving} disabled={items.some(i=>!i.label.trim())}>{rowText.save}</Button>
                    <Button onClick={()=>setItems(menus)} disabled={items===menus}>{discard}</Button></Space>}
        </Form></Card>
    </div>
}
