import { useRef, useState } from 'react'
import { Alert, App, Button, Checkbox, Drawer, Form, Input, Popconfirm, Segmented, Space, Tag } from 'antd'
import { ProTable, type ActionType } from '@ant-design/pro-components'

type Role = { id: number; name: string; abilities: string[] }
type User = { id: number; name: string }
export type Request = <T>(path: string, method?: string, body?: unknown) => Promise<{ data: T; meta?: { total: number } }>
const labels: Record<string, string> = {
    'admin.access': '进入后台', 'admin.roles.manage': '管理角色',
    'admin.users.manage': '分配成员', 'admin.menus.manage': '管理菜单',
    'admin.organization.manage': '管理部门岗位与成员归属',
}
const label = (name: string) => labels[name] ?? name

export function Roles({ abilities, request }: { abilities: string[]; request: Request }) {
    const { message } = App.useApp()
    const table = useRef<ActionType>(undefined)
    const [editing, setEditing] = useState<Partial<Role>>()
    const [members, setMembers] = useState<Role>()
    const [saving, setSaving] = useState(false)
    const canEdit = abilities.includes('admin.roles.manage')
    const canAssign = abilities.includes('admin.users.manage')
    if (!canEdit && !canAssign) return <Alert type="warning" title="没有管理角色的权限"/>
    async function mutate(path: string, method: string, values?: unknown) {
        setSaving(true)
        try {
            await request(path, method, values)
            setEditing(undefined)
            await table.current?.reload()
            message.success('操作成功')
        } catch (e) { message.error((e as Error).message) }
        finally { setSaving(false) }
    }
    return <>
        <ProTable<Role> rowKey="id" actionRef={table} search={false} scroll={{ x: 600 }}
            headerTitle={canEdit ? '角色列表' : '可分配的角色'} toolBarRender={canEdit ? () => [<Button key="create" type="primary" onClick={() => setEditing({abilities:['admin.access']})}>新增角色</Button>] : false}
            request={async () => ({ data: (await request<Role[]>(canEdit ? 'roles' : 'assignable-roles')).data, success: true })}
            onRequestError={e => message.error(e.message)} pagination={false}
            columns={[
                {title:'角色', dataIndex:'name'},
                {title:'权限', hideInTable:!canEdit, render:(_, row) => <Space wrap>{row.abilities?.map(key => <Tag key={key}>{label(key)}</Tag>)}</Space>},
                {title:'操作', valueType:'option', render:(_, row) => row.name === 'administrator' ? '内置管理员' : <Space>
                    {canEdit && <Button type="link" onClick={() => setEditing(row)}>编辑</Button>}
                    {canAssign && <Button type="link" onClick={() => setMembers(row)}>成员</Button>}
                    {canEdit && <Popconfirm title="确认删除角色？" description="请先移除角色成员。" onConfirm={() => mutate(`roles/${row.id}`, 'DELETE')}>
                        <Button type="link" danger>删除</Button>
                    </Popconfirm>}
                </Space>},
            ]}/>
        <Drawer open={!!editing} title={editing?.id ? '编辑角色' : '新增角色'} onClose={() => setEditing(undefined)} destroyOnHidden>
            {editing && <Form layout="vertical" initialValues={editing} onFinish={values => mutate(editing.id ? `roles/${editing.id}` : 'roles', editing.id ? 'PUT' : 'POST', values)}>
                <Form.Item label="角色名称" name="name" rules={[{required:true, whitespace:true, message:'请输入角色名称'}]}><Input maxLength={100}/></Form.Item>
                <Form.Item label="权限" name="abilities" rules={[{required:true, type:'array', min:1, message:'请选择权限'}]}>
                    <Checkbox.Group options={abilities.map(value => ({value,label:label(value)}))}/>
                </Form.Item>
                <Button type="primary" htmlType="submit" loading={saving}>保存</Button>
            </Form>}
        </Drawer>
        <Drawer open={!!members} title={`${members?.name} · 成员`} onClose={() => setMembers(undefined)} destroyOnHidden>
            {members && <Members role={members} request={request}/>}
        </Drawer>
    </>
}

function Members({ role, request }: { role: Role; request: Request }) {
    const { message, modal } = App.useApp()
    const table = useRef<ActionType>(undefined)
    const path = `roles/${role.id}/users`
    const [mode, setMode] = useState('users')
    const adding = mode === 'candidates'
    const [saving, setSaving] = useState(false)
    async function change(id: number, method: string) {
        setSaving(true)
        try {
            await request(`${path}/${id}`, method)
            await table.current?.reload(true)
            message.success('角色成员已更新')
        } catch (e) { message.error((e as Error).message) }
        finally { setSaving(false) }
    }
    return <>
        <Segmented block value={mode} onChange={setMode} disabled={saving} options={[
            {label:'已有成员',value:'users'}, {label:'添加成员',value:'candidates'},
        ]}/>
        <ProTable<User> key={mode} rowKey="id" actionRef={table} search={false} options={{search:{placeholder:'姓名或用户编号'},reload:false,density:false,setting:false}} pagination={{pageSize:20,showSizeChanger:false}}
            request={async ({current, keyword}) => {
                const query = new URLSearchParams({ page: String(current ?? 1) })
                if (keyword?.trim()) query.set('search', keyword.trim())
                const result = await request<User[]>(`roles/${role.id}/${mode}?${query}`)
                return {data:result.data,total:result.meta?.total,success:true}
            }} onRequestError={e => message.error(e.message)} columns={[
                {title:'编号',dataIndex:'id'}, {title:'姓名',dataIndex:'name'},
                {title:'操作',valueType:'option',render:(_,row) => <Button type="link" disabled={saving} danger={!adding}
                    onClick={() => modal.confirm({
                        title: adding ? '确认添加成员？' : '确认移除成员？',
                        content: `${role.name} · ${row.name}（${row.id}）`,
                        okButtonProps: { danger: !adding },
                        onOk: () => change(row.id, adding ? 'PUT' : 'DELETE'),
                    })}>{adding ? '添加' : '移除'}</Button>},
            ]}/>
    </>
}
