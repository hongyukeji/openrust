import { directoryText as directoryLabels, rowText, sections } from './languages'
import { useRef, useState } from 'react'
import { Alert, App, Button, Checkbox, Drawer, Form, Input, Popconfirm, Segmented, Space, Tag } from 'antd'
import { ProTable, type ActionType } from '@ant-design/pro-components'

type Role = { id: number; name: string; abilities: string[] }
type User = { id: number; name: string }
export type Request = <T>(path: string, method?: string, body?: unknown) => Promise<{ data: T; meta?: { total: number } }>
const labels: Record<string, string> = {
    'admin.access': directoryLabels.access, 'admin.roles.manage': sections.roles,
    'admin.users.manage': sections.members, 'admin.menus.manage': sections.menu,
    'admin.organization.manage': sections.organization,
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
    if (!canEdit && !canAssign) return <Alert type="warning" title={directoryLabels.noAccess}/>
    async function mutate(path: string, method: string, values?: unknown) {
        setSaving(true)
        try {
            await request(path, method, values)
            setEditing(undefined)
            await table.current?.reload()
            message.success(rowText.success)
        } catch (e) { message.error((e as Error).message) }
        finally { setSaving(false) }
    }
    return <>
        <ProTable<Role> rowKey="id" actionRef={table} search={false} scroll={{ x: 600 }}
            headerTitle={canEdit ? sections.roles : sections.members} toolBarRender={canEdit ? () => [<Button key="create" type="primary" onClick={() => setEditing({abilities:['admin.access']})}>{rowText.create} · {directoryLabels.role}</Button>] : false}
            request={async () => ({ data: (await request<Role[]>(canEdit ? 'roles' : 'assignable-roles')).data, success: true })}
            onRequestError={e => message.error(e.message)} pagination={false}
            columns={[
                {title:directoryLabels.role, dataIndex:'name'},
                {title:directoryLabels.permissions, hideInTable:!canEdit, render:(_, row) => <Space wrap>{row.abilities?.map(key => <Tag key={key}>{label(key)}</Tag>)}</Space>},
                {title:rowText.actions, valueType:'option', render:(_, row) => row.name === 'administrator' ? directoryLabels.administrator : <Space>
                    {canEdit && <Button type="link" onClick={() => setEditing(row)}>{rowText.edit}</Button>}
                    {canAssign && <Button type="link" onClick={() => setMembers(row)}>{sections.members}</Button>}
                    {canEdit && <Popconfirm title={`${rowText.remove} · ${row.name}`} description={directoryLabels.removeMembers} onConfirm={() => mutate(`roles/${row.id}`, 'DELETE')}>
                        <Button type="link" danger>{rowText.remove}</Button>
                    </Popconfirm>}
                </Space>},
            ]}/>
        <Drawer open={!!editing} title={`${editing?.id ? rowText.edit : rowText.create} · ${directoryLabels.role}`} onClose={() => setEditing(undefined)} destroyOnHidden>
            {editing && <Form layout="vertical" initialValues={editing} onFinish={values => mutate(editing.id ? `roles/${editing.id}` : 'roles', editing.id ? 'PUT' : 'POST', values)}>
                <Form.Item label={directoryLabels.role} name="name" rules={[{required:true, whitespace:true}]}><Input maxLength={100}/></Form.Item>
                <Form.Item label={directoryLabels.permissions} name="abilities" rules={[{required:true, type:'array', min:1}]}>
                    <Checkbox.Group options={abilities.map(value => ({value,label:label(value)}))}/>
                </Form.Item>
                <Button type="primary" htmlType="submit" loading={saving}>{rowText.save}</Button>
            </Form>}
        </Drawer>
        <Drawer open={!!members} title={`${members?.name} · ${sections.members}`} onClose={() => setMembers(undefined)} destroyOnHidden>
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
            message.success(rowText.success)
        } catch (e) { message.error((e as Error).message) }
        finally { setSaving(false) }
    }
    return <>
        <Segmented block value={mode} onChange={setMode} disabled={saving} options={[
            {label:sections.members,value:'users'}, {label:directoryLabels.add,value:'candidates'},
        ]}/>
        <ProTable<User> key={mode} rowKey="id" actionRef={table} search={false} options={{search:{placeholder:directoryLabels.lookup},reload:false,density:false,setting:false}} pagination={{pageSize:20,showSizeChanger:false}}
            request={async ({current, keyword}) => {
                const query = new URLSearchParams({ page: String(current ?? 1) })
                if (keyword?.trim()) query.set('search', keyword.trim())
                const result = await request<User[]>(`roles/${role.id}/${mode}?${query}`)
                return {data:result.data,total:result.meta?.total,success:true}
            }} onRequestError={e => message.error(e.message)} columns={[
                {title:'ID',dataIndex:'id'}, {title:directoryLabels.name,dataIndex:'name'},
                {title:rowText.actions,valueType:'option',render:(_,row) => <Button type="link" disabled={saving} danger={!adding}
                    onClick={() => modal.confirm({
                        title: adding ? directoryLabels.add : directoryLabels.detach,
                        content: `${role.name} · ${row.name}（${row.id}）`,
                        okButtonProps: { danger: !adding },
                        onOk: () => change(row.id, adding ? 'PUT' : 'DELETE'),
                    })}>{adding ? directoryLabels.add : directoryLabels.detach}</Button>},
            ]}/>
    </>
}
