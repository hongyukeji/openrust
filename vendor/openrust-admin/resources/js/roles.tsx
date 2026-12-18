import { directoryText as directoryLabels, moduleText, rowText, sections, sheetText } from './languages'
import { ui } from './workspace'
import { useRef, useState } from 'react'
import { Alert, App, Button, Checkbox, Drawer, Form, Input, Popconfirm, Segmented, Space, Tag } from 'antd'
import { ProTable, type ActionType } from '@ant-design/pro-components'

type Role = { id: number; name: string; abilities: string[] }
type User = { id: number; name: string }
export type Request = <T>(path: string, method?: string, body?: unknown) => Promise<{ data: T; meta?: { total: number } }>
const labels: Record<string, string> = {
    'admin.access': directoryLabels.access, 'admin.roles.manage': sections.roles,
    'admin.users.manage': sections.members, 'admin.menus.manage': sections.menu,
    'admin.organization.manage': sections.organization, 'admin.audit.view':sections.audit,
}
export type PermissionLabels = Record<string,{group:string;action?:string}>
const actions:Record<string,string> = {view:rowText.view,view_any:rowText.records,create:rowText.create,update:rowText.edit,delete:rowText.remove,upload:moduleText.uploadFile,manage_all:ui.all,import:sheetText.upload,export:sheetText.download}
function permission(key:string, metadata:PermissionLabels) {
    const group = metadata[key]?.group ?? (key.startsWith('admin.media.') ? sections.media : '')
    const action = metadata[key]?.action ?? labels[key] ?? actions[key.split('.').at(-1)!] ?? key
    return {group,action}
}
export function Grants({keys,metadata}:{keys:string[];metadata:PermissionLabels}) {
    return <Space size={[2,4]} wrap>{keys.map(key=>{
        const {group,action}=permission(key,metadata)
        return <Tag key={key} title={key}>{[group,action].filter(Boolean).join(' · ')}</Tag>
    })}</Space>
}
function Permissions({abilities,metadata,value=[],onChange}:{abilities:string[];metadata:PermissionLabels;value?:string[];onChange?:(keys:string[])=>void}) {
    const groups = new Map<string,string[]>()
    for(const key of abilities){
        const group=permission(key,metadata).group || 'OpenRust Admin'
        if(!groups.has(group))groups.set(group,[])
        groups.get(group)!.push(key)
    }
    return <div className="permissions">{Array.from(groups,([group,keys])=>{
        const selected=keys.filter(k=>value.includes(k))
        const change=(next:string[])=>onChange?.([...value.filter(k=>!keys.includes(k)),...next])
        return <section key={group}>
            <Checkbox checked={selected.length===keys.length} indeterminate={!!selected.length&&selected.length<keys.length} onChange={e=>change(e.target.checked?keys:[])}>{group} · {selected.length}/{keys.length}</Checkbox>
            <Checkbox.Group value={selected} onChange={change} options={keys.map(key=>({value:key,label:<span title={key}>{permission(key,metadata).action}</span>}))}/>
        </section>
    })}</div>
}

export function Roles({ abilities, request, metadata }: { abilities: string[]; request: Request; metadata:PermissionLabels }) {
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
                {title:directoryLabels.role, dataIndex:'name',width:145,render:(_,row)=><strong>{row.name}</strong>},
                {title:directoryLabels.permissions, hideInTable:!canEdit, render:(_, row) => <Grants keys={row.abilities??[]} metadata={metadata}/>},
                {title:rowText.actions, valueType:'option', render:(_, row) => row.name === 'administrator' ? directoryLabels.administrator : <Space>
                    {canEdit && <Button type="link" onClick={() => setEditing(row)}>{rowText.edit}</Button>}
                    {canAssign && <Button type="link" onClick={() => setMembers(row)}>{sections.members}</Button>}
                    {canEdit && <Popconfirm title={`${rowText.remove} · ${row.name}`} description={directoryLabels.removeMembers} onConfirm={() => mutate(`roles/${row.id}`, 'DELETE')}>
                        <Button type="link" danger>{rowText.remove}</Button>
                    </Popconfirm>}
                </Space>},
            ]}/>
        <Drawer size={580} open={!!editing} title={`${editing?.id ? rowText.edit : rowText.create} · ${directoryLabels.role}`} onClose={() => setEditing(undefined)} destroyOnHidden>
            {editing && <Form layout="vertical" initialValues={editing} onFinish={values => mutate(editing.id ? `roles/${editing.id}` : 'roles', editing.id ? 'PUT' : 'POST', values)}>
                <Form.Item label={directoryLabels.role} name="name" rules={[{required:true, whitespace:true}]}><Input maxLength={100}/></Form.Item>
                <Form.Item label={directoryLabels.permissions} name="abilities" rules={[{required:true, type:'array', min:1}]}>
                    <Permissions abilities={abilities} metadata={metadata}/>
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
