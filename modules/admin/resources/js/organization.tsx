import { directoryText as directoryLabels, rowText, text, treeText } from './languages'
import { useEffect, useState, type ReactElement } from 'react'
import { Alert, App, Button, Card, Drawer, Form, Input, Popconfirm, Select, Space, Table, Tabs } from 'antd'
import { ProTable } from '@ant-design/pro-components'
import type { Request } from './roles'

type Item = { id: number; name: string; organization_id?:number; department_id?:number }
type Assignment = { department: number; position: number }
type Directory = { companies:Item[]; departments: Item[]; positions: Item[]; assignments: Assignment[] }
const labels = { companies:treeText.company, departments: directoryLabels.department, positions: directoryLabels.position }
type Kind = keyof typeof labels

export function Organization({ request, initial, navigate }: { request: Request; initial:string; navigate:(key:string)=>void }) {
    const { message } = App.useApp()
    const [user, setUser] = useState<Item>()
    const [editing, setEditing] = useState<{ kind: Kind; item?: Item; parent?:number }>()
    const [directory, setDirectory] = useState<Directory>()
    const [error, setError] = useState('')
    const [saving, setSaving] = useState(false)
    const [version, refresh] = useState(0)
    const [assignmentForm]=Form.useForm()
    const company=Form.useWatch('company',assignmentForm)
    const department=Form.useWatch('department',assignmentForm)
    const companyName=(id?:number)=>directory?.companies.find(i=>i.id===id)?.name??treeText.unassigned
    const departmentPath=(id?:number)=>{
        const item=directory?.departments.find(i=>i.id===id)
        return item?`${companyName(item.organization_id)} / ${item.name}`:treeText.unassigned
    }
    const options=(items:Item[])=>items.map(i=>({value:i.id,label:i.name}))
    useEffect(() => {
        let active = true
        setError('')
        request<Directory>(user ? `organization?user=${user.id}` : 'organization')
            .then(result => { if (active) setDirectory(result.data) })
            .catch(e => { if (active) setError(e.message) })
        return () => { active = false }
    }, [request, user, version])

    async function save(path: string, method: string, body?: unknown) {
        setSaving(true)
        try {
            await request(`organization/${path}`, method, body)
            setEditing(undefined)
            refresh(v => v + 1)
            message.success(rowText.success)
        } catch (e) { message.error((e as Error).message) }
        finally { setSaving(false) }
    }
    function catalog(kind: Kind, parent?:number):ReactElement {
        const child=kind==='companies'?'departments':kind==='departments'?'positions':undefined
        const rows=directory?.[kind].filter(i=>!parent||(kind==='departments'?i.organization_id:i.department_id)===parent)
        return <Table<Item> size={parent?'small':'middle'} scroll={{x:'max-content'}} rowKey="id" loading={!directory} dataSource={rows}
            expandable={child?{expandedRowRender:item=>catalog(child,item.id)}:undefined}
            title={() => <Button type={parent?'default':'primary'} onClick={() => setEditing({kind,parent})}>{rowText.create} · {labels[kind]}</Button>}
            columns={[
                {title:labels[kind],dataIndex:'name'},
                ...(parent||kind==='companies'?[]:[{title:kind==='departments'?labels.companies:`${labels.companies} / ${labels.departments}`,render:(_:unknown,item:Item)=>kind==='departments'?companyName(item.organization_id):departmentPath(item.department_id)}]),
                {title:rowText.actions,render:(_, item) => <Space>
                    <Button type="link" onClick={() => setEditing({kind,item})}>{rowText.edit}</Button>
                    <Popconfirm title={`${rowText.remove} · ${item.name}`} description={directoryLabels.removeAssignments} onConfirm={() => save(`${kind}/${item.id}`, 'DELETE')}>
                        <Button type="link" danger disabled={saving}>{rowText.remove}</Button>
                    </Popconfirm>
                </Space>},
            ]}/>
    }
    const assignment = (row: Assignment) => `members/${user?.id}/${row.department}/${row.position}`
    if (error) return <Alert type="error" title={error} action={<Button onClick={() => refresh(v => v + 1)}>{text.retry}</Button>}/>
    return <Card>
        <Tabs activeKey={initial} onChange={key=>navigate(key==='departments'?'organization':key==='users'?'@assignments':`@${key}`)} items={[
            {key:'companies',label:treeText.company,children:catalog('companies')},
            {key:'departments',label:directoryLabels.department,children:catalog('departments')},
            {key:'positions',label:directoryLabels.position,children:catalog('positions')},
            {key:'users',label:directoryLabels.assignments,children:<ProTable<Item> rowKey="id" pagination={{pageSize:20,showSizeChanger:false}}
                search={{labelWidth:'auto',span:{xs:24,sm:24,md:12}}}
                request={async ({current, name}) => {
                    const search = typeof name === 'string' && name.trim()
                    const result = await request<Item[]>(`organization/users?page=${current ?? 1}${search ? `&search=${encodeURIComponent(search)}` : ''}`)
                    return {data:result.data,total:result.meta?.total,success:true}
                }} onRequestError={e => message.error(e.message)} columns={[
                    {title:'ID',dataIndex:'id',search:false},
                    {title:directoryLabels.lookup,dataIndex:'name'},
                    {title:rowText.actions,valueType:'option',render:(_, item) => <Button type="link" onClick={() => { setDirectory(undefined); setUser(item) }}>{directoryLabels.assign}</Button>},
                ]}/>},
        ]}/>
        <Drawer open={!!editing} title={editing && `${editing.item ? rowText.edit : rowText.create} · ${labels[editing.kind]}`} destroyOnHidden onClose={() => setEditing(undefined)}>
            {editing && <Form layout="vertical" initialValues={editing.item??{[editing.kind==='departments'?'organization_id':'department_id']:editing.parent}} onFinish={values => editing.item ? save(`${editing.kind}/${editing.item.id}`, 'PUT', values) : save(editing.kind,'POST',values)}>
                {editing.kind==='departments'&&<Form.Item name="organization_id" label={labels.companies} rules={[{required:true}]}><Select options={options(directory?.companies??[])}/></Form.Item>}
                {editing.kind==='positions'&&<Form.Item name="department_id" label={labels.departments} rules={[{required:true}]}><Select options={directory?.departments.map(d=>({value:d.id,label:departmentPath(d.id)}))}/></Form.Item>}
                <Form.Item name="name" label={directoryLabels.name} rules={[{required:true, whitespace:true}]}><Input maxLength={100}/></Form.Item>
                <Button type="primary" htmlType="submit" loading={saving}>{rowText.save}</Button>
            </Form>}
        </Drawer>
        <Drawer open={!!user} title={`${user?.name} · ${directoryLabels.assignments}`} onClose={() => setUser(undefined)} destroyOnHidden loading={!directory}>
            {directory && user && <>
                <Form form={assignmentForm} clearOnDestroy layout="vertical" onFinish={(row: Assignment) => save(assignment(row),'PUT')}>
                    <Form.Item name="company" label={labels.companies} rules={[{required:true}]}><Select onChange={()=>assignmentForm.resetFields(['department','position'])} options={[...options(directory.companies),...(directory.departments.some(d=>!d.organization_id)?[{value:0,label:treeText.unassigned}]:[])]}/></Form.Item>
                    <Form.Item name="department" label={labels.departments} rules={[{required:true}]}><Select disabled={company==null} onChange={()=>assignmentForm.resetFields(['position'])} options={options(directory.departments.filter(d=>(d.organization_id??0)===company))}/></Form.Item>
                    <Form.Item name="position" label={labels.positions} rules={[{required:true}]}><Select disabled={!department} options={options(directory.positions.filter(p=>p.department_id===department||(!p.department_id&&company===0)))}/></Form.Item>
                    <Button type="primary" htmlType="submit" loading={saving}>{directoryLabels.assign}</Button>
                </Form>
                <Table<Assignment> scroll={{x:'max-content'}} rowKey={assignment} dataSource={directory.assignments} columns={[
                    {title:`${labels.companies} / ${labels.departments}`,render:(_,r) => departmentPath(r.department)},
                    {title:directoryLabels.position,render:(_,r) => directory.positions.find(p => p.id === r.position)?.name},
                    {title:rowText.actions,render:(_,r) => <Popconfirm title={`${directoryLabels.detach} · ${directoryLabels.assignments}`} onConfirm={() => save(assignment(r),'DELETE')}><Button type="link" danger disabled={saving}>{directoryLabels.detach}</Button></Popconfirm>},
                ]}/>
            </>}
        </Drawer>
    </Card>
}
