import { directoryText as directoryLabels, rowText, text } from './languages'
import { useEffect, useState } from 'react'
import { Alert, App, Button, Card, Drawer, Form, Input, Popconfirm, Select, Space, Table, Tabs } from 'antd'
import { ProTable } from '@ant-design/pro-components'
import type { Request } from './roles'

type Item = { id: number; name: string }
type Assignment = { department: number; position: number }
type Directory = { departments: Item[]; positions: Item[]; assignments: Assignment[] }
const labels = { departments: directoryLabels.department, positions: directoryLabels.position }
type Kind = keyof typeof labels

export function Organization({ request, initial }: { request: Request; initial:string }) {
    const { message } = App.useApp()
    const [user, setUser] = useState<Item>()
    const [editing, setEditing] = useState<{ kind: Kind; item?: Item }>()
    const [directory, setDirectory] = useState<Directory>()
    const [error, setError] = useState('')
    const [saving, setSaving] = useState(false)
    const [version, refresh] = useState(0)
    useEffect(() => {
        let active = true
        setError('')
        setDirectory(undefined)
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
    function catalog(kind: Kind) {
        return <Table<Item> rowKey="id" loading={!directory} dataSource={directory?.[kind]}
            title={() => <Button type="primary" onClick={() => setEditing({kind})}>{rowText.create} · {labels[kind]}</Button>}
            columns={[
                {title:labels[kind],dataIndex:'name'},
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
        <Tabs activeKey={initial} onChange={key=>{
            const url=new URL(location.href)
            if(key==='departments')url.searchParams.delete('tab')
            else url.searchParams.set('tab',key==='positions'?'positions':'assignments')
            location.assign(url)
        }} items={[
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
            {editing && <Form initialValues={{name:editing.item?.name}} onFinish={values => editing.item ? save(`${editing.kind}/${editing.item.id}`, 'PUT', values) : save(editing.kind,'POST',values)}>
                <Form.Item name="name" label={directoryLabels.name} rules={[{required:true, whitespace:true}]}><Input maxLength={100}/></Form.Item>
                <Button type="primary" htmlType="submit" loading={saving}>{rowText.save}</Button>
            </Form>}
        </Drawer>
        <Drawer open={!!user} title={`${user?.name} · ${directoryLabels.assignments}`} onClose={() => setUser(undefined)} destroyOnHidden loading={!directory}>
            {directory && user && <>
                <Form layout="vertical" onFinish={(row: Assignment) => save(assignment(row),'PUT')}>
                    {(['departments','positions'] as const).map(kind => <Form.Item key={kind} label={labels[kind]} name={kind === 'departments' ? 'department' : 'position'} rules={[{required:true}]}>
                        <Select placeholder={labels[kind]} options={directory[kind].map(i => ({label:i.name,value:i.id}))}/>
                    </Form.Item>)}
                    <Button type="primary" htmlType="submit" loading={saving}>{directoryLabels.assign}</Button>
                </Form>
                <Table<Assignment> rowKey={assignment} dataSource={directory.assignments} columns={[
                    {title:directoryLabels.department,render:(_,r) => directory.departments.find(d => d.id === r.department)?.name},
                    {title:directoryLabels.position,render:(_,r) => directory.positions.find(p => p.id === r.position)?.name},
                    {title:rowText.actions,render:(_,r) => <Popconfirm title={`${directoryLabels.detach} · ${directoryLabels.assignments}`} onConfirm={() => save(assignment(r),'DELETE')}><Button type="link" danger disabled={saving}>{directoryLabels.detach}</Button></Popconfirm>},
                ]}/>
            </>}
        </Drawer>
    </Card>
}
