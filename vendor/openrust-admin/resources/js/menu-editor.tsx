import { useRef, useState } from 'react'
import { Alert, App, AutoComplete, Button, Card, Empty, Form, Input, Select, Space, Switch, Tree, type TreeDataNode, type TreeProps } from 'antd'
import { ArrowDownOutlined, ArrowUpOutlined, FolderOpenOutlined } from '@ant-design/icons'
import { directoryText, language, moduleText, rowText, sections } from './languages'
import { branches, groupOf } from './navigation'
import { Icon, type MenuItem, type MenuOptions } from './workspace'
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

const [displayIcon,translation,requireAbility,hideLink,disableItem,resetOptions]=language==='zh-Hans'?
    ['图标','多语名称','额外显示权限','隐藏入口','停用入口','清空显示选项']:language==='zh-Hant'?
    ['圖示','多語名稱','額外顯示權限','隱藏入口','停用入口','清空顯示選項']:
    ['Icon','Localized label','Additional menu permission','Hide entry','Disable entry','Clear display options']
const [addLink,removeLink,preview,byKind,byStatus,resourceLabel,routeLabel,externalLabel,enabled,disabled]=language==='zh-Hans'?
    ['添加链接','移除链接','名称预览','节点类型','启停状态','资源与页面','命名路由','外部链接','启用','停用']:language==='zh-Hant'?
    ['新增連結','移除連結','名稱預覽','節點類型','啟停狀態','資源與頁面','命名路由','外部連結','啟用','停用']:
    ['Add link','Remove link','Label preview','Node type','Entry status','Resources and pages','Named route','External link','Enabled','Disabled']
const kindOf=(item:MenuItem)=>!item.href?resourceLabel:item.href.startsWith('/')?routeLabel:externalLabel
const icons=['articles','media','menus','settings','todos','tags','roles','audit','organization','notifications','briefing','history']
const locales=['en','zh-Hans','zh-Hant','ja','ko','fr','de','es','pt','it','ru','ar','hi','id','vi','th','tr','nl']
export function MenuEditor({menus,request,reload,abilities,depth}:{depth:number;menus:MenuItem[];abilities:string[];request:Request;reload:()=>Promise<void>}) {
    const levels=language==='zh-Hans'?`子目录（最多${depth-1}级，按回车添加）`:language==='zh-Hant'?`子目錄（最多${depth-1}級，按 Enter 新增）`:`Subfolders (up to ${depth-1}, press Enter to add)`
    const {message}=App.useApp()
    const [initial]=useState(()=>menus.filter(item=>!item.unplaced))
    const [items,setItems]=useState(initial)
    const [selected,select]=useState(initial[0].resource)
    const [kind,setKind]=useState<string>()
    const [status,setStatus]=useState<string>()
    const available=menus.filter(m=>m.href&&!items.some(i=>i.resource===m.resource))
    function reset(){
        setItems(initial)
        select(initial[0].resource)
    }
    const [saving,setSaving]=useState(false)
    const [query,search]=useState('')
    const [stale,conflict]=useState(false)
    const [locale,setLocale]=useState<string>(language)
    const groups=grouped(items)
    const keyword=query.trim().toLowerCase()
    const filtered=!!(keyword||kind||status)
    const matches=filtered?grouped(items.filter(i=>
        (!kind||kindOf(i)===kind)&&(!status||(i.options?.disabled?disabled:enabled)===status)&&
        [i.label,i.resource,groupOf(i),...i.subgroups??[],...Object.values(i.options?.labels??{})].some(s=>s.toLowerCase().includes(keyword)))):groups
    const item=items.find(i=>i.resource===selected)!
    const siblings=groups.find(([name])=>name===groupOf(item))![1].filter(i=>JSON.stringify(i.subgroups??[])===JSON.stringify(item.subgroups??[]))
    const folders=new Map<string,MenuItem[]>()
    const nodes=matches.map(([name,children])=>({
        key:`group:${name}`,title:<span onDragOver={e=>e.preventDefault()} onDrop={e=>dropOnGroup(e,name,children)}>{name}</span>,icon:<FolderOpenOutlined/>,selectable:false,
        children:branches<TreeDataNode>(name,children,i=>({key:i.resource,title:i.label||i.resource,icon:<Icon name={i.options?.icon??i.resource}/>,isLeaf:true}),
          (key,title,rows,members)=>{
            folders.set(key,members)
            return {key,title,children:rows,icon:<FolderOpenOutlined/>,selectable:false}
          })
    }))
    const index=siblings.indexOf(item)
    function change(values:Partial<MenuItem>){
        setItems(items.map(i=>i===item?{...item,...values}:i))
    }
    function customize(options:MenuOptions){
        change({options:{...item.options,...options}})
    }
    function translate(name:string){
        const labels={...item.options?.labels}
        if(name)labels[locale]=name
        else delete labels[locale]
        customize({labels})
    }
    function move(source:MenuItem,target:MenuItem,after:boolean,level=target.subgroups?.length??0){
        if(source===target)return
        const next=items.filter(i=>i!==source)
        const group=groupOf(source)===groupOf(target)?source.group:groupOf(target)
        next.splice(next.indexOf(target)+Number(after),0,{...source,group:level?groupOf(target):group,subgroups:level?target.subgroups?.slice(0,level):undefined})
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
        if(source)move(source,children.at(-1)!,true,0)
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
            const target=folders.get(String(node.key))?.at(-1)??group?.[1].at(-1)??items.find(i=>i.resource===node.key)
            if(target)move(source,target,!node.isLeaf||after,node.isLeaf?undefined:node.pos.split('-').length-2)
        }else if(group)moveGroup(String(dragNode.key),group[0],after)
    }
    async function save(){
        setSaving(true)
        try{
            await request('menus','PUT',{items:[...groups.flatMap(g=>g[1]),...available.map(i=>({...i,unplaced:true}))],original:menus})
            await reload()
            conflict(false)
            message.success(rowText.success)
        }catch(e){if((e as {status?:number}).status===409)conflict(true);else message.error((e as Error).message)}finally{setSaving(false)}
    }
    async function recover(){
        setSaving(true)
        try{await reload();reset();conflict(false)}catch(e){message.error((e as Error).message)}finally{setSaving(false)}
    }
    return <div className="menu-editor">
        <Card title={sections.menu}>
            <Input allowClear value={query} placeholder={find} onChange={e=>search(e.target.value)} style={{marginBottom:12}}/>
            <Space wrap style={{marginBottom:12}}>
                <Select aria-label={byKind} placeholder={byKind} allowClear value={kind} onChange={setKind} style={{width:164}}
                    options={[resourceLabel,routeLabel,externalLabel].map(value=>({value}))}/>
                <Select aria-label={byStatus} placeholder={byStatus} allowClear value={status} onChange={setStatus} style={{width:144}}
                    options={[enabled,disabled].map(value=>({value}))}/>
                {!!available.length&&<Select aria-label={addLink} placeholder={addLink} value={null} disabled={saving} style={{width:200}}
                    options={available.map(m=>({value:m.resource,label:m.label}))} onChange={(key:string)=>{
                        const entry=available.find(i=>i.resource===key)
                        if(!entry)return
                        setItems([...items,{...entry,unplaced:false}])
                        select(key);search('');setKind(undefined);setStatus(undefined)
                    }}/>}
            </Space>
            {!matches.length?<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>:<Tree<TreeDataNode> key={filtered?'filtered':'all'} blockNode showIcon defaultExpandAll draggable={!saving&&!filtered} onDrop={drop}
            onDragStart={({node})=>{dragging.current=String(node.key)}} onDragEnd={()=>{dragging.current=''}}
            allowDrop={({dragNode,dropNode,dropPosition})=>{
                if(!dragNode.isLeaf)return String(dragNode.key).startsWith("group:")&&String(dropNode.key).startsWith("group:")
                return dropNode.isLeaf?dropPosition!==0:dropPosition===0
            }}
            selectedKeys={[selected]} onSelect={keys=>{if(keys.length)select(String(keys[0]))}}
            treeData={nodes}/>}</Card>
        <Card title={<Space><Icon name={item.options?.icon??selected}/>{item.label||selected}</Space>} extra={<Space>
            <Button disabled={saving||filtered||index===0} aria-label={moduleText.up} onClick={()=>move(item,siblings[index-1],false)} icon={<ArrowUpOutlined/>}/>
            <Button disabled={saving||filtered||index===siblings.length-1} aria-label={moduleText.down} onClick={()=>move(item,siblings[index+1],true)} icon={<ArrowDownOutlined/>}/>
        </Space>}><Form layout="vertical" disabled={saving} onFinish={save}>
            {item.href&&<Form.Item label={kindOf(item)}>
                <Space wrap><a target="_blank" rel="noopener noreferrer" href={item.href}>{item.href}</a>
                    <Button danger onClick={()=>{
                        const next=items.filter(i=>i!==item)
                        setItems(next);select(next[0].resource)
                    }}>{removeLink}</Button>
                </Space>
            </Form.Item>}
            <Form.Item label={moduleText.resource}><Input value={selected} readOnly/></Form.Item>
            <Form.Item label={directoryText.name} required><Input maxLength={100} value={item.label} onChange={e=>change({label:e.target.value})}/></Form.Item>
            <Form.Item label={moduleText.group}><AutoComplete key={selected} value={item.group??''} placeholder={groupOf({...item,group:undefined})} allowClear
                options={groups.map(([value])=>({value}))} onChange={group=>change({group:group||undefined,subgroups:group?item.subgroups:undefined})}><Input maxLength={100}/></AutoComplete></Form.Item>
            <Form.Item label={levels}><Select mode="tags" aria-label={levels} maxCount={depth-1}
                value={item.subgroups??[]} options={[...new Set(items.flatMap(i=>i.subgroups??[]))].map(value=>({value}))}
                onChange={(values:string[])=>change({group:groupOf(item),subgroups:values.map(s=>s.trim())})}/></Form.Item>
            <Form.Item label={translation}><Space.Compact block>
                <Select aria-label={translation+' · locale'} value={locale} options={locales.map(value=>({value}))} onChange={setLocale} style={{width:128}}/>
                <Input aria-label={translation} maxLength={100} placeholder={item.label} value={item.options?.labels?.[locale]??''} onChange={event=>translate(event.target.value)}/>
            </Space.Compact></Form.Item>
            <Form.Item label={preview}><output>{item.options?.labels?.[locale]||item.label}</output></Form.Item>
            <Form.Item label={displayIcon}><Select aria-label={displayIcon} allowClear value={item.options?.icon} onChange={icon=>customize({icon})}
                options={icons.map(value=>({value,label:<Space><Icon name={value}/>{value}</Space>}))}/></Form.Item>
            {selected!=='menus'&&<>
                <Form.Item label={requireAbility}><Select aria-label={requireAbility} allowClear showSearch options={abilities.map(value=>({value}))} value={item.options?.ability}
                    onChange={ability=>customize({ability})}/></Form.Item>
                <Form.Item><Space wrap>
                    <Switch aria-label={hideLink} checked={!!item.options?.hidden} onChange={hidden=>customize({hidden})}/>{hideLink}
                    <Switch aria-label={disableItem} checked={!!item.options?.disabled} onChange={disabled=>customize({disabled})}/>{disableItem}
                </Space></Form.Item>
            </>}
            <Form.Item><Button disabled={!item.options} onClick={()=>change({options:undefined})}>{resetOptions}</Button></Form.Item>
            {stale?<Alert type="warning" title={changed} description={<Button onClick={recover}>{readAgain}</Button>}/>:
                <Space wrap><Button type="primary" htmlType="submit" loading={saving} disabled={items.some(i=>!i.label.trim())}>{rowText.save}</Button>
                    <Button onClick={()=>reset()} disabled={items===initial}>{discard}</Button></Space>}
        </Form></Card>
    </div>
}
