import { useEffect, useState } from 'react'
import { Alert, App, Button, Card, Drawer, Form, Input, Popconfirm, Select, Space, Table, Tabs } from 'antd'
import { ProTable } from '@ant-design/pro-components'
import type { Request } from './roles'

type Item = { id: number; name: string }
type Assignment = { department: number; position: number }
type Directory = { departments: Item[]; positions: Item[]; assignments: Assignment[] }
const labels = { departments: '部门', positions: '岗位' }
type Kind = keyof typeof labels

export function Organization({ request }: { request: Request }) {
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
            message.success('操作成功')
        } catch (e) { message.error((e as Error).message) }
        finally { setSaving(false) }
    }
    function catalog(kind: Kind) {
        return <Table<Item> rowKey="id" loading={!directory} dataSource={directory?.[kind]}
            title={() => <Button type="primary" onClick={() => setEditing({kind})}>新增{labels[kind]}</Button>}
            columns={[
                {title:labels[kind],dataIndex:'name'},
                {title:'操作',render:(_, item) => <Space>
                    <Button type="link" onClick={() => setEditing({kind,item})}>重命名</Button>
                    <Popconfirm title={`删除${item.name}？`} description="请先解除相关成员的任职。" onConfirm={() => save(`${kind}/${item.id}`, 'DELETE')}>
                        <Button type="link" danger disabled={saving}>删除</Button>
                    </Popconfirm>
                </Space>},
            ]}/>
    }
    const assignment = (row: Assignment) => `members/${user?.id}/${row.department}/${row.position}`
    if (error) return <Alert type="error" title={error} action={<Button onClick={() => refresh(v => v + 1)}>重试</Button>}/>
    return <Card>
        <Tabs items={[
            {key:'departments',label:'部门',children:catalog('departments')},
            {key:'positions',label:'岗位',children:catalog('positions')},
            {key:'users',label:'成员任职',children:<ProTable<Item> rowKey="id" pagination={{pageSize:20,showSizeChanger:false}}
                request={async ({current, name}) => {
                    const search = typeof name === 'string' && name.trim()
                    const result = await request<Item[]>(`organization/users?page=${current ?? 1}${search ? `&search=${encodeURIComponent(search)}` : ''}`)
                    return {data:result.data,total:result.meta?.total,success:true}
                }} onRequestError={e => message.error(e.message)} columns={[
                    {title:'编号',dataIndex:'id',search:false},
                    {title:'姓名或编号',dataIndex:'name'},
                    {title:'操作',valueType:'option',render:(_, item) => <Button type="link" onClick={() => { setDirectory(undefined); setUser(item) }}>分配岗位</Button>},
                ]}/>},
        ]}/>
        <Drawer open={!!editing} title={editing && `${editing.item ? '重命名' : '新增'}${labels[editing.kind]}`} destroyOnHidden onClose={() => setEditing(undefined)}>
            {editing && <Form initialValues={{name:editing.item?.name}} onFinish={values => editing.item ? save(`${editing.kind}/${editing.item.id}`, 'PUT', values) : save(editing.kind,'POST',values)}>
                <Form.Item name="name" label="名称" rules={[{required:true, whitespace:true}]}><Input maxLength={100}/></Form.Item>
                <Button type="primary" htmlType="submit" loading={saving}>保存</Button>
            </Form>}
        </Drawer>
        <Drawer open={!!user} title={`${user?.name} · 成员任职`} onClose={() => setUser(undefined)} destroyOnHidden loading={!directory}>
            {directory && user && <>
                <Form layout="vertical" onFinish={(row: Assignment) => save(assignment(row),'PUT')}>
                    {(['departments','positions'] as const).map(kind => <Form.Item key={kind} label={labels[kind]} name={kind === 'departments' ? 'department' : 'position'} rules={[{required:true}]}>
                        <Select placeholder={`请选择${labels[kind]}`} options={directory[kind].map(i => ({label:i.name,value:i.id}))}/>
                    </Form.Item>)}
                    <Button type="primary" htmlType="submit" loading={saving}>添加任职</Button>
                </Form>
                <Table<Assignment> rowKey={assignment} dataSource={directory.assignments} columns={[
                    {title:'部门',render:(_,r) => directory.departments.find(d => d.id === r.department)?.name},
                    {title:'岗位',render:(_,r) => directory.positions.find(p => p.id === r.position)?.name},
                    {title:'操作',render:(_,r) => <Popconfirm title="解除此任职？" onConfirm={() => save(assignment(r),'DELETE')}><Button type="link" danger disabled={saving}>解除</Button></Popconfirm>},
                ]}/>
            </>}
        </Drawer>
    </Card>
}
