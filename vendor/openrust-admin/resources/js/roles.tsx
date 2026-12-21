import { directoryText as directoryLabels, language, loginLabel, moduleText, rowText, sections, sheetText, text } from './languages'
import { ui } from './workspace'
import { accountText } from './navigation'
import { listTitles, passwordHint, type PasswordPolicy } from './languages'
import { inspectionLabels } from './inspection'
import { AssignmentEditor, AssignmentLabel, assignmentNodes, assignmentConflict, organizationPaths, type Catalog, type Assignment } from './organization'
import { Collapse, Grid, Tree, TreeSelect, type TreeDataNode } from 'antd'
import { useEffect, useState, useRef } from 'react'
import { Alert, App, Avatar, Button, Card, Checkbox, Drawer, Empty, Form, Input, Popconfirm, Segmented, Select, Space, Tag } from 'antd'
import { ReloadOutlined, UserOutlined } from '@ant-design/icons'
import { ProTable, type ActionType } from '@ant-design/pro-components'

type Role = { id: number; name: string; abilities: string[]; code:string; description:string; editable:boolean; members:number; scoped:boolean }
const [roleCode,roleNote,roleCount,copyLabel,copyNote,scopeNote,roleSearch,allKinds,builtin,customRole,added,removed,roleConflict,autoCode]=language==='zh-Hans'?
    ['角色标识','角色说明','成员数','复制角色','复制当前能力和数据范围，不复制成员。','已设置数据范围，请先在数据权限中恢复继承再删除。','角色名或标识','全部角色','内置','自定义','新增授权','撤销授权','角色已变化、仍被引用或名称与标识冲突。请刷新核对。','留空自动生成，保留 role- 前缀']:language==='zh-Hant'?
    ['角色識別碼','角色說明','成員數','複製角色','複製目前能力與資料範圍，不複製成員。','已設定資料範圍，請先在資料權限中恢復繼承再刪除。','角色名稱或識別碼','全部角色','內建','自訂','新增授權','撤銷授權','角色已變更、仍被引用或名稱與識別碼衝突。請重新整理並確認。','留空自動產生，保留 role- 前綴']:
    ['Role code','Description','Member count','Copy role','Copies current permissions and data scopes, without members.','Restore inherited data scopes before deleting this role.','Role name or code','All roles','Built-in','Custom','Granted','Revoked','The role changed, is still in use or has a duplicate name or code. Reload and check the role.','Leave blank to generate. The role- prefix is reserved.']
const roleSnapshot=({name,code,description,abilities}:Role)=>({name,code,description,abilities})
const [abilitySearch,grantFilter,grantedOnly,missingOnly]=language==='zh-Hans'?
    ['资源、操作或能力键','全部授权状态','已授权','未授权']:language==='zh-Hant'?
    ['資源、操作或能力鍵','全部授權狀態','已授權','未授權']:
    ['Resource, action or permission key','All permissions','Granted only','Not granted']
type User = { id: number; name: string; avatar_id?:number }
type StaleGrant={role:number;name:string;original:string[];inactive:string[]}
type CatalogResponse={abilities:string[];permission_labels:PermissionLabels;stale:StaleGrant[]}
const [syncTitle,syncHint,cleanLabel,currentLabel,inactiveLabel,allChanges]=language==='zh-Hans'?
    ['同步能力','仅清理已从所有节点永久移除的能力。若模块只是暂时停用，请保留授权。','清理授权','没有待清理的自定义角色授权','未登记能力','全部变更']:language==='zh-Hant'?
    ['同步能力','只清理已從所有節點永久移除的能力。若模組只是暫時停用，請保留授權。','清理授權','沒有待清理的自訂角色授權','未登記能力','全部變更']:
    ['Sync permissions','Only remove permissions retired on every node. Keep grants for temporarily disabled modules.','Remove grants','No custom role grants to clean up','Unregistered permissions','All changes']
const [teamDevices,revokeDevices]=language==='zh-Hans'?['成员登录设备','强退成员设备']:language==='zh-Hant'?['成員登入裝置','強制登出成員裝置']:['Member devices','Revoke member sessions']
const [resetTitle,resetNote,resetConflict]=language==='zh-Hans'?
    ['重置成员密码','输入你本人的当前密码，并为该成员设置新密码。该成员需要重新登录后台，记住登录凭据会失效。','成员凭据或登录会话已变化，请关闭后重新打开。']:language==='zh-Hant'?
    ['重設成員密碼','輸入你本人的目前密碼，並為成員設定新密碼。成員需要重新登入後台，記住登入憑證會失效。','成員憑證或登入工作階段已變更，請關閉後重新開啟。']:
    ['Reset member password','Enter your own current password and set a new one for this member. They must sign in to Admin again. Remembered sign-ins will expire.','The credentials or session changed. Close and reopen this form.']
export type Request = <T>(path: string, method?: string, body?: unknown) => Promise<{ data: T; meta?: { total: number } }>
const labels: Record<string, string> = {
    ...inspectionLabels,
    'admin.access': directoryLabels.access, 'admin.roles.manage': sections.roles,
    'admin.users.manage': sections.members, 'admin.menus.manage': sections.menu,
    'admin.users.export': `${sections.members} · ${sheetText.download}`,
    'admin.users.reset_password':resetTitle,
    'admin.dictionaries.manage':language==='zh-Hans'?'字典管理':language==='zh-Hant'?'字典管理':'Manage dictionaries',
    'admin.sessions.view':teamDevices,'admin.sessions.revoke':revokeDevices,
    'admin.maintenance.control':language==='zh-Hans'?'切换维护模式':language==='zh-Hant'?'切換維護模式':'Control maintenance mode',
    'admin.messages.dispatch': language==='zh-Hans'?'向全站后台账号派发消息':language==='zh-Hant'?'向全站後台帳號派發訊息':'Deliver to staff across the site',
    'admin.messages.manage': language==='zh-Hans'?'管理消息模板':language==='zh-Hant'?'管理訊息範本':'Manage message templates',
    'admin.announcements.manage': language==='zh-Hans'?'管理本部门公告':language==='zh-Hant'?'管理本部門公告':'Manage department announcements',
    'admin.announcements.all': language==='zh-Hans'?'公告可选全部部门和全站':language==='zh-Hant'?'公告可選全部部門和全站':'Target all departments and members',
    'admin.tasks.dispatch': language==='zh-Hans'?'派发团队待办':language==='zh-Hant'?'派發團隊待辦':'Assign team tasks',
    'admin.organization.manage': sections.organization, 'admin.audit.view':sections.audit,
    'admin.exceptions.view':language==='zh-Hans'?'异常摘要':language==='zh-Hant'?'例外摘要':'Exception summaries',
    'admin.exceptions.trace':language==='zh-Hans'?'查看异常堆栈':language==='zh-Hant'?'檢視例外堆疊':'Exception stack frames',
    'admin.exceptions.resolve':language==='zh-Hans'?'标记异常处理':language==='zh-Hant'?'標記例外處理':'Resolve exceptions',
    'admin.audit.respond':language==='zh-Hans'?'处置安全事件':language==='zh-Hant'?'處置安全事件':'Respond to security events',
    'admin.audit.export':language==='zh-Hans'?'导出审计记录':language==='zh-Hant'?'匯出稽核紀錄':'Export audit records',
}
export type PermissionLabels = Record<string,{group:string;action?:string}>
const actions:Record<string,string> = {view:rowText.view,view_any:rowText.records,create:rowText.create,update:rowText.edit,delete:rowText.remove,upload:moduleText.uploadFile,manage_all:ui.all,import:sheetText.upload,export:sheetText.download}
function permission(key:string, metadata:PermissionLabels) {
    const group = metadata[key]?.group ?? (key.startsWith('admin.media.') ? sections.media : '')
    if(/\.fields\.\w+\.(read|write)$/.test(key))return {group,action:key.endsWith('.read')?rowText.view:rowText.edit}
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
        const group=permission(key,metadata).group
        if(!groups.has(group))groups.set(group,[])
        groups.get(group)!.push(key)
    }
    return <div className="permissions">{Array.from(groups,([group,keys])=>{
        const selected=keys.filter(k=>value.includes(k))
        const change=(next:string[])=>onChange?.([...value.filter(k=>!keys.includes(k)),...next])
        return <section key={group}>
            <Checkbox checked={selected.length===keys.length} indeterminate={!!selected.length&&selected.length<keys.length} onChange={e=>change(e.target.checked?keys:[])}>{group || (language==='zh-Hans'?'通用权限':language==='zh-Hant'?'一般權限':'General permissions')} · {selected.length}/{keys.length}</Checkbox>
            <Checkbox.Group value={selected} onChange={change} options={keys.map(key=>({value:key,label:<span title={key}>{permission(key,metadata).action}</span>}))}/>
        </section>
    })}</div>
}

export function Roles({ abilities:initial, request, metadata:initialLabels, matrix=false,managesScopes=false }: { abilities: string[]; request: Request; metadata:PermissionLabels; matrix?:boolean;managesScopes?:boolean }) {
    const { message } = App.useApp()
    const table = useRef<ActionType>(undefined)
    const [editing, setEditing] = useState<{source?:Role;copy?:boolean}>()
    const [search,setSearch]=useState('')
    const [kind,setKind]=useState('')
    const [filter,setFilter]=useState('')
    const [grant,setGrant]=useState('all')
    const [rows,setRows]=useState<Role[]>([])
    const [catalog,setCatalog]=useState<CatalogResponse>()
    const [review,setReview]=useState(false)
    const [syncing,setSyncing]=useState(false)
    const [change,setChange]=useState('all')
    const abilities=matrix&&catalog?catalog.abilities:initial
    const metadata=matrix&&catalog?catalog.permission_labels:initialLabels
    async function synchronize(stale?:StaleGrant) {
        setSyncing(true)
        try {
            if(stale){
                const {role,...snapshot}=stale
                await request(`roles/${role}/permissions/sync`,'POST',snapshot)
                message.success(rowText.success)
            }
            const {data}=await request<CatalogResponse>('permissions')
            setCatalog(data)
            setReview(true)
            void table.current?.reload()
        } catch(e) {
            setReview(false)
            message.error((e as {status?:number}).status===409?roleConflict:(e as Error).message)
        } finally { setSyncing(false) }
    }
    const params=new URLSearchParams()
    if(search)params.set('search',search)
    if(kind)params.set('kind',kind)
    const listPath=`roles${params.size?'?'+params:''}`
    const source=editing?.source
    const copying=!!editing?.copy
    const [form]=Form.useForm()
    const selected=Form.useWatch('abilities',form) as string[]|undefined
    const gains=selected?.filter(k=>!source?.abilities.includes(k))??[]
    const losses=source?.abilities.filter(k=>!selected?.includes(k))??[]
    const [members, setMembers] = useState<Role>()
    const [saving, setSaving] = useState(false)
    const canEdit = abilities.includes('admin.roles.manage')
    const canAssign = abilities.includes('admin.users.manage')
    const columns=matrix?abilities.filter(key=>{
        const {group,action}=permission(key,metadata)
        if(!`${group??''} ${action} ${key}`.toLowerCase().includes(filter.trim().toLowerCase()))return false
        return grant==='all'||rows.some(role=>role.abilities.includes(key)===(grant==='granted'))
    }):[]
    if (!canEdit && (!canAssign || matrix)) return <Alert type="warning" title={directoryLabels.noAccess}/>
    async function mutate(path: string, method: string, values?: unknown) {
        setSaving(true)
        try {
            await request(path, method, values)
            setEditing(undefined)
            // 切换筛选会取消表格的防抖刷新，保存状态只跟随写请求。
            void table.current?.reload()
            message.success(rowText.success)
        } catch (e) { message.error((e as {status?:number}).status===409?roleConflict:(e as Error).message) }
        finally { setSaving(false) }
    }
    return <>
        {canEdit&&<Space wrap className="role-filters" style={{marginBottom:12}}>
            <Input.Search allowClear placeholder={roleSearch} maxLength={100} onSearch={v=>setSearch(v.trim())}/>
            <Segmented options={[{label:allKinds,value:''},{label:builtin,value:'builtin'},{label:customRole,value:'custom'}]} value={kind} onChange={setKind}/>
            {matrix&&<><Input allowClear value={filter} onChange={e=>setFilter(e.target.value)} placeholder={abilitySearch}/>
                <Select aria-label={grantFilter} style={{minWidth:160}} value={grant} onChange={setGrant} options={[{label:grantFilter,value:'all'},{label:grantedOnly,value:'granted'},{label:missingOnly,value:'missing'}]}/>
                <small>{columns.length} / {abilities.length}</small>
                <Button loading={syncing} onClick={()=>synchronize()}>{syncTitle}</Button></>}
        </Space>}
        {matrix&&<Drawer title={syncTitle} open={review} onClose={()=>setReview(false)}>
            {catalog&&<div className="permission-sync" style={{overflowWrap:'anywhere'}}>
                <p>{grantFilter} · {abilities.length}</p>
                {!catalog.stale.length?<Alert type="success" title={currentLabel}/>:<>
                    <Alert type="warning" title={inactiveLabel} description={syncHint}/>
                    {catalog.stale.map(row=><section key={row.role} style={{marginTop:16}}>
                        <strong>{row.name} · #{row.role}</strong>
                        {row.inactive.map(key=><div key={key}><code>{key}</code></div>)}
                        <Popconfirm title={`${cleanLabel} · ${row.name}`} description={syncHint} onConfirm={()=>synchronize(row)}>
                            <Button danger disabled={syncing}>{cleanLabel} · {row.inactive.length}</Button>
                        </Popconfirm>
                    </section>)}
                </>}
            </div>}
        </Drawer>}
        {matrix ? <ProTable<Role> rowKey="id" actionRef={table} search={false} pagination={false} params={{listPath}}
            aria-label={listTitles.matrix} scroll={{x:'max-content'}}
            request={async()=>{const {data}=await request<Role[]>(listPath);setRows(data);return {data,success:true}}}
            onRequestError={e=>message.error(e.message)}
            columns={[
                {title:directoryLabels.role,dataIndex:'name',fixed:'start',width:150,render:(_,row)=>row.name==='administrator'?directoryLabels.administrator:row.editable?<Button type="link" onClick={()=>setEditing({source:row})}>{row.name}</Button>:row.name},
                ...columns.map(key=>{
                    const {group,action}=permission(key,metadata)
                    return {title:<span title={key}>{group&&<>{group}<br/></>}{action}</span>,key,render:(_:unknown,row:Role)=><Checkbox disabled checked={row.abilities.includes(key)} aria-label={`${row.name} · ${action}`}/>}
                }),
            ]}/> : <ProTable<Role> className="role-grid" rowKey="id" actionRef={table} search={false} scroll={{ x: 850 }} params={{listPath}}
            aria-label={canEdit ? listTitles.roles : listTitles.users} toolBarRender={canEdit ? () => [<Button key="create" type="primary" onClick={() => setEditing({})}>{rowText.create} · {directoryLabels.role}</Button>] : false}
            request={async () => ({ data: (await request<Role[]>(canEdit ? listPath : 'assignable-roles')).data, success: true })}
            onRequestError={e => message.error(e.message)} pagination={false}
            columns={[
                {title:directoryLabels.role, dataIndex:'name',width:190,render:(_,row)=><div style={{overflowWrap:'anywhere'}}><strong>{row.name}</strong>{canEdit&&<><div><code>{row.code}</code></div><small>{row.description}</small></>}</div>},
                {title:roleCount,dataIndex:'members',width:96,hideInTable:!canEdit},
                {title:directoryLabels.permissions, hideInTable:!canEdit, render:(_, row) => row.abilities?.length>6?
                    <details><summary style={{cursor:'pointer'}}>{directoryLabels.permissions} · {row.abilities.length}</summary><Grants keys={row.abilities} metadata={metadata}/></details>:
                    <Grants keys={row.abilities??[]} metadata={metadata}/>},
                {title:rowText.actions, valueType:'option',width:230, render:(_, row) => row.name === 'administrator' ? directoryLabels.administrator : row.editable===false ? directoryLabels.noAccess : <Space wrap>
                    {canEdit && <Button type="link" onClick={() => setEditing({source:row})}>{rowText.edit}</Button>}
                    {canEdit&&(!row.scoped||managesScopes)&&<Button type="link" onClick={()=>setEditing({source:row,copy:true})}>{copyLabel}</Button>}
                    {canAssign && <Button type="link" onClick={() => setMembers(row)}>{sections.members}</Button>}
                    {canEdit && <Popconfirm title={`${rowText.remove} · ${row.name}`} description={directoryLabels.removeMembers} onConfirm={() => mutate(`roles/${row.id}`, 'DELETE')}>
                        <Button type="link" disabled={row.scoped||row.members>0} title={row.scoped?scopeNote:row.members?directoryLabels.removeMembers:undefined} danger>{rowText.remove}</Button>
                    </Popconfirm>}
                </Space>},
            ]}/>}
        <Drawer size={580} open={!!editing} title={copying?`${copyLabel} · ${source?.name}`:`${source ? rowText.edit : rowText.create} · ${directoryLabels.role}`} onClose={() => setEditing(undefined)} destroyOnHidden>
            {editing && <Form className="role-editor" layout="vertical" form={form} clearOnDestroy initialValues={copying?{description:source?.description}:source??{abilities:['admin.access']}} onFinish={values => mutate(source?`roles/${source.id}${copying?'/copy':''}`:'roles',source&&!copying?'PUT':'POST',source?{...values,original:roleSnapshot(source)}:values)}>
                <Form.Item label={directoryLabels.role} name="name" rules={[{required:true, whitespace:true}]}><Input maxLength={100}/></Form.Item>
                <Form.Item label={roleCode} name="code" extra={autoCode}><Input allowClear maxLength={64} dir="ltr"/></Form.Item>
                <Form.Item label={roleNote} name="description"><Input.TextArea maxLength={500} autoSize={{minRows:2,maxRows:5}}/></Form.Item>
                {copying&&source?<><Alert type="info" title={copyNote}/><Grants keys={source.abilities} metadata={metadata}/></>:<Form.Item label={directoryLabels.permissions} name="abilities" rules={[{required:true, type:'array', min:1}]}>
                    <Permissions abilities={abilities} metadata={metadata}/>
                </Form.Item>}
                {!copying&&source&&selected&&<div className="permission-changes" style={{marginBottom:12}}>
                    <Segmented value={change} options={[{label:allChanges,value:'all'},{label:added,value:'add'},{label:removed,value:'remove'}]} onChange={setChange}/>
                    {change!=='remove'&&<div><strong>{added} · {gains.length}</strong> <Grants keys={gains} metadata={metadata}/></div>}
                    {change!=='add'&&<div><strong>{removed} · {losses.length}</strong> <Grants keys={losses} metadata={metadata}/></div>}
                </div>}
                <Button type="primary" htmlType="submit" loading={saving}>{rowText.save}</Button>
            </Form>}
        </Drawer>
        <Drawer open={!!members} title={`${members?.name} · ${sections.members}`} onClose={() => {setMembers(undefined);void table.current?.reload()}} destroyOnHidden>
            {members && <Members role={members} request={request}/>}
        </Drawer>
    </>
}

const assignableLabels:Record<typeof language,string> = {
    'zh-Hans':'可分配角色','zh-Hant':'可指派角色',en:'Assignable roles',ja:'割り当て可能なロール',ko:'할당 가능한 역할',
    fr:'Rôles attribuables',de:'Zuweisbare Rollen',es:'Roles asignables',pt:'Funções atribuíveis',it:'Ruoli assegnabili',
    ru:'Доступные для назначения роли',ar:'الأدوار القابلة للتعيين',hi:'असाइन करने योग्य भूमिकाएँ',id:'Peran yang dapat ditetapkan',
    vi:'Vai trò có thể gán',th:'บทบาทที่กำหนดได้',tr:'Atanabilir roller',nl:'Toewijsbare rollen',
}
const suspensionLabels:Record<typeof language,[string,string,string]>={
    'zh-Hans':['已禁用','禁用后台访问','恢复后台访问'],'zh-Hant':['已停用','停用後台存取','恢復後台存取'],
    en:['Suspended','Suspend admin access','Restore admin access'],ja:['停止中','管理画面へのアクセスを停止','管理画面へのアクセスを再開'],
    ko:['정지됨','관리자 접근 중지','관리자 접근 복원'],fr:['Suspendu','Suspendre l’accès admin','Rétablir l’accès admin'],
    de:['Gesperrt','Adminzugriff sperren','Adminzugriff wiederherstellen'],es:['Suspendido','Suspender acceso al panel','Restaurar acceso al panel'],
    pt:['Suspenso','Suspender acesso ao painel','Restaurar acesso ao painel'],it:['Sospeso','Sospendi accesso al pannello','Ripristina accesso al pannello'],
    ru:['Заблокирован','Закрыть доступ к панели','Вернуть доступ к панели'],ar:['موقوف','إيقاف الوصول إلى لوحة الإدارة','استعادة الوصول إلى لوحة الإدارة'],
    hi:['निलंबित','एडमिन पहुँच रोकें','एडमिन पहुँच बहाल करें'],id:['Ditangguhkan','Tangguhkan akses admin','Pulihkan akses admin'],
    vi:['Đã khóa','Khóa quyền quản trị','Khôi phục quyền quản trị'],th:['ระงับแล้ว','ระงับการเข้าถึงแผงควบคุม','คืนสิทธิ์เข้าถึงแผงควบคุม'],
    tr:['Askıya alındı','Panel erişimini askıya al','Panel erişimini geri yükle'],nl:['Geblokkeerd','Beheerderstoegang blokkeren','Beheerderstoegang herstellen'],
}
type Identifier = 'username'|'phone'
type LoginRecord={created_at:number;ip:string|null}
type Member = User & Partial<Record<Identifier,string|null>> & {email?:string;created_at?:string|null;role_ids:number[];group_ids:number[];assignments?:Assignment[];last_login?:LoginRecord|null;status:'granted'|'unassigned'|'suspended';suspended:boolean;can_suspend:boolean;can_export:boolean;can_view_devices?:boolean;can_reset_password?:boolean}

function ResetMemberPassword({user,request,done}:{user:User;request:Request;done:()=>void}){
    const {message}=App.useApp()
    const [policy,setPolicy]=useState<PasswordPolicy & {revision:string}>()
    const [error,setError]=useState('')
    const [busy,setBusy]=useState(false)
    const [form]=Form.useForm()
    const path=`roles/members/${user.id}/password`
    useEffect(()=>{
        let active=true
        request<PasswordPolicy & {revision:string}>(path).then(({data})=>{if(active)setPolicy(data)}).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[request,path])
    async function submit(values:Record<string,string>){
        if(!policy||busy)return
        setBusy(true);setError('')
        try{
            await request(path,'PUT',{...values,revision:policy.revision})
            form.resetFields();message.success(rowText.success);done()
        }catch(e){
            const {fields,status,message}=e as {fields?:Record<string,string[]>;status?:number;message:string}
            if(status===409){form.resetFields();setPolicy(undefined);setError(resetConflict)}
            else if(fields&&Object.keys(fields).length)form.setFields(Object.entries(fields).map(([name,errors])=>({name,errors})))
            else setError(message)
        }finally{setBusy(false)}
    }
    return <div className="member-password">
        {error&&<Alert type="error" title={error}/>}
        {policy&&<Form form={form} layout="vertical" clearOnDestroy disabled={busy} onFinish={submit}>
            <Alert type="warning" showIcon title={`${user.name} #${user.id}`} description={resetNote} style={{marginBottom:12}}/>
            <Form.Item name="current_password" label={accountText.currentPassword} rules={[{required:true}]}><Input.Password autoComplete="current-password"/></Form.Item>
            <Form.Item name="password" label={accountText.newPassword} extra={passwordHint(policy)} rules={[{required:true,min:policy.password_min}]}><Input.Password autoComplete="new-password"/></Form.Item>
            <Form.Item name="password_confirmation" label={accountText.confirmPassword} rules={[{required:true}]}><Input.Password autoComplete="new-password"/></Form.Item>
            <Button danger htmlType="submit" loading={busy}>{resetTitle}</Button>
        </Form>}
    </div>
}
const lastLogin=language==='zh-Hans'?'最近后台登录':language==='zh-Hant'?'最近後台登入':'Last Admin sign-in'
const loginLine=(item:LoginRecord)=><div style={{overflowWrap:'anywhere'}}>{new Date(item.created_at).toLocaleString(language)}<br/><bdi>{item.ip??'—'}</bdi></div>
function MemberLogins({id,request}:{id:number;request:Request}){
    const [cursors,setCursors]=useState<number[]>([])
    const [page,setPage]=useState<{items:(LoginRecord&{id:number})[];next:number|null}>()
    const [error,setError]=useState('')
    useEffect(()=>{
        let active=true
        setPage(undefined);setError('')
        const params=new URLSearchParams({event:'admin.api.login',actor:String(id)})
        if(cursors.length)params.set('before',String(cursors.at(-1)))
        request<NonNullable<typeof page>>(`audit?${params}`).then(r=>{if(active)setPage(r.data)}).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[id,request,cursors])
    return <div className="member-logins">
        {error&&<Alert type="error" title={error}/>}
        {page&&!page.items.length&&<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>}
        {page?.items.map(item=><div style={{marginBottom:10}} key={item.id}>{loginLine(item)}</div>)}
        <Space wrap>
            <Button loading={!page&&!error} onClick={()=>setCursors([])}>{text.refresh}</Button>
            <Button disabled={!page||!cursors.length} onClick={()=>setCursors(cursors.slice(0,-1))}>{moduleText.previous}</Button>
            <Button disabled={!page?.next} onClick={()=>page?.next&&setCursors([...cursors,page.next])}>{moduleText.next}</Button>
        </Space>
    </div>
}
type MemberGroup={id:number;name:string;code:string;enabled:boolean}
const [groupLabel,ungrouped,inactive,joinGroup,leaveGroup,groupNote]=language==='zh-Hans'?
    ['用户分组','未分组','已停用','加入分组','移出分组','不会授予角色，但可能改变共享分组策略允许访问的记录。']:language==='zh-Hant'?
    ['使用者分組','未分組','已停用','加入分組','移出分組','不會授予角色，但可能改變共享分組規則允許存取的記錄。']:
    ['User groups','Ungrouped','Disabled','Join group','Leave group','Membership does not grant roles but can change access under shared group policies.']
const groupName=(g:MemberGroup)=>`${g.name} (${g.code})${g.enabled?'':` · ${inactive}`}`
const accessLabels:Record<typeof language,[string,string]>={
    'zh-Hans':['已授权','未授权'],'zh-Hant':['已授權','未授權'],en:['Granted','Not granted'],ja:['許可済み','未許可'],ko:['허용됨','미허용'],
    fr:['Autorisé','Non autorisé'],de:['Erteilt','Nicht erteilt'],es:['Concedido','Sin conceder'],pt:['Concedido','Não concedido'],it:['Concesso','Non concesso'],
    ru:['Разрешено','Нет доступа'],ar:['مصرح','غير مصرح'],hi:['अनुमति प्राप्त','अनुमति नहीं'],id:['Diizinkan','Belum diizinkan'],
    vi:['Đã cấp','Chưa cấp'],th:['อนุญาตแล้ว','ยังไม่อนุญาต'],tr:['İzin verildi','İzin verilmedi'],nl:['Toegekend','Niet toegekend'],
}
const createdLabels:Record<typeof language,string>={
    'zh-Hans':'创建时间','zh-Hant':'建立時間',en:'Created at',ja:'作成日時',ko:'생성 일시',fr:'Créé le',de:'Erstellt am',es:'Fecha de creación',pt:'Criado em',
    it:'Data di creazione',ru:'Дата создания',ar:'تاريخ الإنشاء',hi:'बनाने का समय',id:'Dibuat pada',vi:'Ngày tạo',th:'วันที่สร้าง',tr:'Oluşturulma tarihi',nl:'Aangemaakt op',
}
type MemberQuery={page:number;size:number;search:string;login?:string;role?:string;group?:string;assignment?:string;status?:string;sort?:string;from?:string;through?:string}
const [createdFrom,createdThrough]=language==='zh-Hans'?['创建起日','创建止日']:language==='zh-Hant'?['建立起日','建立迄日']:['Created from','Created through']
const filterLabels:Record<typeof language,string>={
    'zh-Hans':'筛选','zh-Hant':'篩選',en:'Filters',ja:'絞り込み',ko:'필터',fr:'Filtres',de:'Filter',es:'Filtros',pt:'Filtros',
    it:'Filtri',ru:'Фильтры',ar:'تصفية',hi:'फ़िल्टर',id:'Filter',vi:'Bộ lọc',th:'ตัวกรอง',tr:'Filtreler',nl:'Filters',
}
const resetLabels:Record<typeof language,string>={
    'zh-Hans':'重置','zh-Hant':'重設',en:'Reset',ja:'リセット',ko:'초기화',fr:'Réinitialiser',de:'Zurücksetzen',es:'Restablecer',pt:'Redefinir',
    it:'Reimposta',ru:'Сбросить',ar:'إعادة ضبط',hi:'रीसेट',id:'Atur ulang',vi:'Đặt lại',th:'รีเซ็ต',tr:'Sıfırla',nl:'Herstellen',
}
function memberQuery():MemberQuery {
    const params=new URLSearchParams(location.search)
    const size=Number(params.get('per_page'))
    return {page:Number(params.get('page'))||1,size:Number.isInteger(size)&&size>0&&size<=100?size:20,search:params.get('search')??'',role:params.get('role')||undefined,group:params.get('group_id')||undefined,assignment:params.get('assignment')||undefined,status:params.get('status')||undefined,sort:params.get('sort')||undefined,from:params.get('created_from')||undefined,through:params.get('created_through')||undefined}
}
type Directory = {items:Member[];organization:Catalog|null;groups:MemberGroup[];roles:Pick<Role,'id'|'name'>[];manage_accounts:boolean;initial_roles:number[];member_fields:Identifier[];initial_identifiers:Identifier[]|null;has_created_at:boolean}

// 树和窄屏选择器共用任职标识，数据范围、总数与分页均由服务端决定。
function MemberTree({org,value,onChange}:{org:Catalog;value?:string;onChange:(key?:string)=>void}) {
    const [search,setSearch]=useState('')
    const entries=assignmentNodes(org)
    const nodes=new Map<string,TreeDataNode>()
    const query=search.trim().toLocaleLowerCase()
    for(const {id,title} of entries)nodes.set(id,{key:id,title,children:[]})
    const roots:TreeDataNode[]=[]
    const parents=new Map<string,string>()
    for(const {id,pId} of entries){
        const parent=pId&&nodes.get(pId)
        const item=nodes.get(id)!
        if(parent&&pId){parent.children!.push(item);parents.set(id,pId)}
        else roots.push(item)
    }
    // 在多个组织的同名部门之间保留完整的父级路径。
    const visible=new Set<string>()
    for(const {id,title} of entries){
        if(!query||!title.toLocaleLowerCase().includes(query))continue
        let current:string|undefined=id
        while(current&&!visible.has(current)){
            visible.add(current)
            current=parents.get(current)
        }
    }
    const include=(node:TreeDataNode)=>!query||visible.has(String(node.key))
    if(query)for(const node of nodes.values())node.children=node.children?.filter(include)
    return <Card className="member-tree" title={directoryLabels.assignments}
        extra={<Button type="link" onClick={()=>{setSearch('');onChange()}}>{ui.all}</Button>}>
        <Input allowClear aria-label={directoryLabels.assignments} placeholder={directoryLabels.assignments}
            value={search} onChange={e=>setSearch(e.target.value)}/>
        {query&&!visible.size ? <Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/> :
            <Tree key={query?'search':'browse'} blockNode showLine
                treeData={roots.filter(include)} selectedKeys={value?[value]:[]}
                defaultExpandedKeys={value?[...roots.map(n=>n.key),value]:roots.map(n=>n.key)} defaultExpandParent
                {...(query?{expandedKeys:[...visible]}:{})}
                onSelect={keys=>onChange(keys.length?String(keys[0]):undefined)}/>}
    </Card>
}

export function MemberDirectory({request,download,policy,devices,avatarUrl,focusDevices=false}:{focusDevices?:boolean;policy:PasswordPolicy;request:Request;download:(ids:number[])=>Promise<void>;devices:(user:User)=>React.ReactNode;avatarUrl:(user:User)=>string|undefined}) {
    const {message}=App.useApp()
    const [query,setQuery]=useState(memberQuery)
    const [filters,showFilters]=useState(false)
    const activeFilters=[query.status,query.role,query.group,query.assignment,query.from,query.through].filter(Boolean).length
    const [result,setResult]=useState<Directory & {total:number}>()
    const [error,setError]=useState('')
    const [selected,setSelected]=useState<number>()
    const [creating,setCreating]=useState(false)
    const [search,setSearch]=useState(query.search)
    const [byLogin,setByLogin]=useState(false)
    const [checked,setChecked]=useState<number[]>([])
    useEffect(()=>setChecked([]),[query.search,query.login,query.role,query.group,query.assignment,query.status,query.sort,query.size,query.from,query.through])
    const [form]=Form.useForm()
    const [saving,setSaving]=useState(false)
    const loading=!result&&!error
    const user=result?.items.find(item=>item.id===selected)
    const reload=()=>{setChecked([]);setQuery(q=>({...q}))}
    useEffect(()=>{
        let active=true
        setResult(undefined);setError('')
        const params=new URLSearchParams({page:String(query.page)})
        if(query.size!==20)params.set('per_page',String(query.size))
        if(query.search)params.set('search',query.search)
        if(query.role)params.set('role',query.role)
        if(query.group)params.set('group_id',query.group)
        if(query.assignment)params.set('assignment',query.assignment)
        if(query.from)params.set('created_from',query.from)
        if(query.through)params.set('created_through',query.through)
        if(query.status)params.set('status',query.status)
        if(query.sort)params.set('sort',query.sort)
        const url=new URL(location.href)
        for(const key of ['search','role','group_id','assignment','status','page','per_page','sort','created_from','created_through']){
            const value=params.get(key)
            if(value&&!(key==='page'&&value==='1'))url.searchParams.set(key,value)
            else url.searchParams.delete(key)
        }
        history.replaceState(history.state,'',url)
        const response=query.login
            ? request<Directory>(`roles/members/lookup?${params}`,'POST',{login:query.login})
            : request<Directory>(`roles/members?${params}`)
        response.then(({data,meta})=>{
            if(!active)return
            if(!data.manage_accounts&&byLogin){setByLogin(false);setSearch('')}
            if(!data.items.length&&query.page>1){setQuery({...query,page:Math.max(1,Math.ceil((meta?.total??0)/query.size))});return}
            if(selected!==undefined&&!data.items.some(row=>row.id===selected))setSelected(undefined)
            setResult({...data,total:meta?.total??0})
        }).catch(e=>{if(active){setError(e.message);setSelected(undefined);setChecked([])}})
        return ()=>{active=false}
    },[query,request])
    async function change(id:number,role:number,remove:boolean){
        setSaving(true)
        try {
            await request(`roles/${role}/users/${id}`,remove?'DELETE':'PUT',{})
            message.success(rowText.success)
        } catch(e){message.error((e as Error).message)}
        finally {setSaving(false);reload()}
    }
    async function membership(id:number,group:number,remove:boolean){
        setSaving(true)
        try{
            await request(`roles/groups/${group}/members`,remove?'DELETE':'PUT',{ids:[id]})
            message.success(rowText.success)
        }catch(e){message.error((e as Error).message)}finally{setSaving(false);reload()}
    }
    const title=assignableLabels[language]
    const org=result?.organization
    const wide=Grid.useBreakpoint().xl
    const showTree=wide && org && !error && (org.companies.length+org.departments.length+org.positions.length)>0
    const chooseAssignment=(assignment?:string)=>setQuery({...query,assignment,page:1})
    const {departmentPath}=organizationPaths(org??undefined)
    async function saveAssignment(path:string,method:string,body?:unknown){
        setSaving(true)
        try{await request(`organization/${path}`,method,body);message.success(rowText.success)}
        catch(e){message.error((e as {status:number}).status===409?assignmentConflict(path):(e as Error).message)}finally{setSaving(false);reload()}
    }
    const requiredLogins=creating?result?.initial_identifiers:null
    const hostRequired=language==='zh-Hans'?'请先在宿主系统创建可登录账号，再为其分配角色。':language==='zh-Hant'?'請先在宿主系統建立可登入帳號，再為其分配角色。':'Create an account in the host application first, then assign a role.'
    const loginHint=language==='zh-Hans'?'至少填写一项登录标识':language==='zh-Hant'?'至少填寫一項登入識別資料':'Enter at least one sign-in identifier'
    const initialRoles=result?.roles.filter(role=>result.initial_roles.includes(role.id))??[]
    async function saveAccount(values:Record<string,unknown>){
        setSaving(true)
        try {
            const payload={...values}
            for(const key of result?.member_fields??[]){
                if(!payload[key]||payload[key]===user?.[key])delete payload[key]
            }
            if(creating){
                const {data}=await request<{id:number}>('roles/members','POST',payload)
                setCreating(false);setByLogin(false);setSearch(String(data.id));setQuery({page:1,size:query.size,search:String(data.id)})
            }else if(user){
                await request(`roles/members/${user.id}`,'PATCH',payload)
                setSelected(undefined);reload()
            }
            message.success(rowText.success)
        } catch(e){
            const fields=(e as {fields?:Record<string,string[]>}).fields
            if(fields&&Object.keys(fields).length)form.setFields(Object.entries(fields).map(([name,errors])=>({name,errors})))
            else message.error((e as Error).message)
        } finally {setSaving(false)}
    }
    const [suspended,suspend,resume]=suspensionLabels[language]
    const [granted,unassigned]=accessLabels[language]
    const statuses={granted,unassigned,suspended}
    const badge=(row:Member)=><Tag color={row.suspended?'red':row.status==='granted'?'green':'default'}>{statuses[row.status]}</Tag>
    async function toggleAccess(member:Member){
        setSaving(true)
        try {
            await request(`roles/members/${member.id}/suspension`,member.suspended?'DELETE':'PUT',{})
            message.success(rowText.success)
        } catch(e){message.error((e as Error).message)}
        finally {setSaving(false);reload()}
    }
    const identifiers=loginLabel(['email',...result?.member_fields??[]])
    const canExport=result?.items.some(row=>row.can_export)
    const canSuspend=result?.items.some(row=>row.can_suspend)
    async function exportSelected(){
        setSaving(true)
        try{await download(checked)}catch(e){message.error((e as Error).message)}finally{setSaving(false)}
    }
    async function batchAccess(restore:boolean){
        setSaving(true)
        try{
            await request('roles/members/suspensions',restore?'DELETE':'PUT',{ids:checked})
            message.success(`${rowText.success} · ${checked.length}`)
        }catch(e){message.error((e as Error).message)}
        finally{setSaving(false);reload()}
    }
    const placeholder=byLogin?identifiers:directoryLabels.lookup
    return <div className={showTree?'member-layout':undefined}>
        {showTree&&<MemberTree org={org} value={query.assignment} onChange={chooseAssignment}/>}
        <Card>
        {result?.manage_accounts&&<Segmented className="member-search-mode" value={byLogin?'login':'name'}
            options={[{label:directoryLabels.lookup,value:'name'},{label:identifiers,value:'login'}]}
            onChange={value=>{setByLogin(value==='login');setSearch('');if(query.login||query.search)setQuery({...query,page:1,search:'',login:undefined})}}/>}
        <div className="member-tools">
            <Input.Search allowClear autoComplete="off" value={search} onChange={e=>setSearch(e.target.value)} aria-label={placeholder} placeholder={placeholder}
                onSearch={v=>setQuery({...query,page:1,search:byLogin?'':v.trim(),login:byLogin?v.trim():undefined})}/>
            <Button className="member-expand" aria-expanded={filters} aria-controls="member-choices" onClick={()=>showFilters(!filters)}>
                <span>{filterLabels[language]}{activeFilters>0&&" ("+activeFilters+")"}</span>
            </Button>
            <div id="member-choices" className={filters?'expanded':''}>
            <Select allowClear aria-label={moduleText.status} placeholder={moduleText.status} value={query.status} options={Object.entries(statuses).map(([value,label])=>({value,label}))} onChange={status=>setQuery({...query,status,page:1})}/>
            <Select allowClear aria-label={directoryLabels.role} placeholder={directoryLabels.role} value={query.role} options={result?.roles.map(r=>({value:String(r.id),label:r.name}))} onChange={role=>setQuery({...query,role,page:1})}/>
            <Select className="member-group-filter" allowClear showSearch={{optionFilterProp:'label'}} aria-label={groupLabel} placeholder={groupLabel} value={query.group} options={[{value:'0',label:ungrouped},...(result?.groups??[]).map(g=>({value:String(g.id),label:groupName(g)}))]} onChange={group=>setQuery({...query,group,page:1})}/>
            {org&&!showTree&&<TreeSelect className="member-org-filter" allowClear showSearch={{treeNodeFilterProp:'title'}} treeDataSimpleMode treeData={assignmentNodes(org)} aria-label={directoryLabels.assignments} placeholder={directoryLabels.assignments} value={query.assignment} onChange={chooseAssignment}/>}
            {(result?.has_created_at||query.from||query.through)&&<Space wrap>
                <label>{createdFrom}<Input type="date" max={query.through} value={query.from??''} onChange={e=>setQuery({...query,page:1,from:e.target.value})}/></label>
                <label>{createdThrough}<Input type="date" min={query.from} value={query.through??''} onChange={e=>setQuery({...query,page:1,through:e.target.value})}/></label>
            </Space>}
            </div>
            <div className="member-buttons">
                <Button onClick={()=>{setChecked([]);setByLogin(false);setSearch('');setQuery({page:1,size:query.size,search:''})}}>{resetLabels[language]}</Button>
                {result?.manage_accounts&&<Button type="primary" onClick={()=>setCreating(true)}>{rowText.create}</Button>}
                <Button aria-label={text.refresh} icon={<ReloadOutlined/>} onClick={reload} loading={loading}/>
            </div>
        </div>
        {error?<Alert type="error" title={error} action={<Button onClick={reload}>{text.retry}</Button>}/>:
        <ProTable<Member> className="member-grid" scroll={showTree?{x:"max-content"}:undefined} rowKey="id" dataSource={result?.items??[]} loading={loading}
            search={false} cardBordered={false} cardProps={false} options={{reload:false,fullScreen:true,density:true,setting:true}}
            aria-label={listTitles.users}
            rowSelection={canSuspend||canExport||checked.length?{
                preserveSelectedRowKeys:true,selectedRowKeys:checked,
                getCheckboxProps:row=>({disabled:saving||!(row.can_suspend||row.can_export)}),
                onChange:keys=>{if(keys.length>100)message.warning(`${rowText.bulk} ≤ 100`);else setChecked(keys.map(Number))},
            }:false}
            tableAlertRender={false}
            toolBarRender={()=>checked.length?[<Button key="clear" type="link" onClick={()=>setChecked([])}>{resetLabels[language]} ({checked.length})</Button>,
                canExport&&<Button key="export" disabled={saving||loading} onClick={exportSelected}>{sheetText.download}</Button>,
                ...(canSuspend?[false,true]:[]).map(restore=><Popconfirm key={String(restore)} title={`${restore?resume:suspend} · ${checked.length}`}
                    description={<div style={{maxWidth:240,overflowWrap:'anywhere'}}>ID {checked.join(', ')}</div>}
                    okButtonProps={{danger:!restore}} onConfirm={()=>batchAccess(restore)}>
                    <Button disabled={saving||loading} danger={!restore}>{restore?resume:suspend}</Button>
                </Popconfirm>)] : []}
            onChange={(_,__,sorter,extra)=>{
                if(extra.action!=='sort'||Array.isArray(sorter))return
                const sort=sorter.order==='descend'?'-created_at':sorter.order==='ascend'?'created_at':undefined
                setQuery({...query,sort,page:1})
            }}
            pagination={{current:query.page,pageSize:query.size,total:result?.total,showSizeChanger:true,responsive:true,
                showTotal:(total,[start,end])=>`${start}–${end} / ${total}`,
                onChange:(page,size)=>setQuery({...query,page:size===query.size?page:1,size})}}
            columns={[
                {title:directoryLabels.user,dataIndex:'name',render:(_,row)=><div className="member-name"><Avatar src={avatarUrl(row)} icon={<UserOutlined/>}/><div>{row.name}{row.username&&` · ${row.username}`}<small>ID {row.id}{row.email&&` · ${row.email}`}</small><div className="member-compact-status">{badge(row)}</div></div></div>},
                {title,dataIndex:'role_ids',render:(_,row)=>row.role_ids.length ? <Space wrap size={[2,4]}>{result?.roles.filter(r=>row.role_ids.includes(r.id)).map(r=><Tag color="processing" key={r.id}>{r.name}</Tag>)}</Space>:'—'},
                {title:groupLabel,dataIndex:'group_ids',responsive:['md'],render:(_,row)=>row.group_ids.length?<Space wrap size={[2,4]}>{result?.groups.filter(g=>row.group_ids.includes(g.id)).map(g=><Tag key={g.id} title={groupName(g)}>{g.name}{!g.enabled&&` · ${inactive}`}</Tag>)}</Space>:ungrouped},
                {title:directoryLabels.assignments,dataIndex:'assignments',responsive:['lg'],hideInTable:!org,render:(_,row)=>row.assignments?.length?row.assignments.map(a=><div key={`${a.department}:${a.position}`}><AssignmentLabel job={a} jobs={row.assignments!}/>{departmentPath(a.department)} · {org?.positions.find(p=>p.id===a.position)?.name}</div>):'—'},
                {title:moduleText.status,dataIndex:'status',responsive:['md'],render:(_,row)=>badge(row)},
                {title:lastLogin,dataIndex:'last_login',responsive:['xl'],hideInTable:!result?.items.some(row=>row.last_login!==undefined),render:(_,row)=>row.last_login?loginLine(row.last_login):'—'},
                {title:createdLabels[language],dataIndex:'created_at',responsive:['lg'],hideInTable:!result?.has_created_at,sorter:true,
                    sortOrder:query.sort==='-created_at'?'descend':query.sort==='created_at'?'ascend':null,render:(_,row)=>row.created_at||'—'},
                {title:rowText.actions,key:'actions',valueType:'option',width:80,render:(_,row)=><Button type="link" onClick={()=>setSelected(row.id)}>{rowText.edit}</Button>},
            ]}/>}
        <Drawer open={creating||selected!==undefined} title={creating?`${rowText.create} · ${directoryLabels.user}`:directoryLabels.user} onClose={()=>{if(!saving){setCreating(false);setSelected(undefined)}}} loading={loading} destroyOnHidden>
            {user&&<div className="account-header member-detail"><Avatar size={46} src={avatarUrl(user)} icon={<UserOutlined/>}/><div><strong>{user.name}</strong><small>ID {user.id}</small>{user.email&&<small><bdi>{user.email}</bdi></small>}{result?.has_created_at&&<small>{createdLabels[language]} · {user.created_at||'—'}</small>}</div></div>}
            {requiredLogins?.length===0?<Alert type="warning" title={hostRequired}/>:
            creating&&!initialRoles.length?<Alert type="info" title={`${rowText.create} · ${directoryLabels.role}`} description={<a href="roles">{sections.roles} → {directoryLabels.permissions} → {directoryLabels.access}</a>}/>:
            (creating||(result?.manage_accounts&&user?.can_suspend&&user.role_ids.length>0))&&<Form form={form} key={user?.id??'new'} layout="vertical" clearOnDestroy initialValues={{name:user?.name,username:user?.username??'',phone:user?.phone??''}} onFinish={saveAccount} disabled={saving}>
                <Form.Item name="name" label={directoryLabels.name} rules={[{required:true,whitespace:true}]}><Input maxLength={100}/></Form.Item>
                {requiredLogins&&<Alert type="info" title={loginHint+' · '+loginLabel(requiredLogins)}/>}
                {result?.member_fields.map(key=><Form.Item key={key} name={key} label={loginLabel([key])}
                    dependencies={requiredLogins?.filter(field=>field!==key)}
                    rules={[{required:!!user?.[key]||(requiredLogins?.length===1&&requiredLogins[0]===key),whitespace:true},
                        {validator:async()=>{
                            if(requiredLogins&&requiredLogins.length>1&&requiredLogins[0]===key&&!requiredLogins.some(field=>form.getFieldValue(field)?.trim())){
                                throw new Error(loginHint+' · '+loginLabel(requiredLogins))
                            }
                        }}]}>
                    <Input autoComplete="off" type={key==='phone'?'tel':'text'} maxLength={key==='phone'?16:64}/>
                </Form.Item>)}
                {creating&&<>
                    <Form.Item name="email" label={text.email} rules={[{required:true,type:'email'}]}><Input autoComplete="off" maxLength={255}/></Form.Item>
                    <Form.Item name="role_id" label={directoryLabels.role} rules={[{required:true}]}><Select options={initialRoles.map(r=>({value:r.id,label:r.name}))}/></Form.Item>
                    <Form.Item name="password" label={accountText.newPassword} extra={passwordHint(policy)} rules={[{required:true,min:policy.password_min}]}><Input.Password autoComplete="new-password"/></Form.Item>
                    <Form.Item name="password_confirmation" label={accountText.confirmPassword} rules={[{required:true}]}><Input.Password autoComplete="new-password"/></Form.Item>
                </>}
                <Form.Item><Button type="primary" htmlType="submit" loading={saving}>{rowText.save}</Button></Form.Item>
            </Form>}
            {user&&<>
            {user.can_suspend&&<div className="member-role">
                <span>{directoryLabels.access}</span>
                <Popconfirm title={user.suspended?resume:suspend} description={`${user.name} · ID ${user.id}`} okButtonProps={{danger:!user.suspended}} onConfirm={()=>toggleAccess(user)}>
                    <Button disabled={saving} danger={!user.suspended}>{user.suspended?resume:suspend}</Button>
                </Popconfirm>
            </div>}
            {user.last_login!==undefined&&<Collapse key={`logins-${user.id}`} destroyOnHidden className="member-login-history" items={[{key:'logins',label:ui.logins,children:<MemberLogins id={user.id} request={request}/>}]} />}
            {user.can_view_devices&&<Collapse key={`devices-${user.id}`} defaultActiveKey={focusDevices?['devices']:[]} destroyOnHidden className="member-devices" items={[{key:'devices',label:teamDevices,children:devices(user)}]}/>}
            {user.can_reset_password&&<Collapse key={`reset-${user.id}`} destroyOnHidden className="member-reset" items={[{key:'password',label:resetTitle,children:<ResetMemberPassword user={user} request={request} done={()=>{setSelected(undefined);reload()}}/>}]}/>}
            {org&&user.assignments&&<Collapse key={user.id} className="member-assignments" items={[{key:'jobs',label:`${directoryLabels.assignments} (${user.assignments.length})`,children:<AssignmentEditor user={user} directory={{...org,assignments:user.assignments}} saving={saving} save={saveAssignment}/>}]} />}
            {!!result?.groups.length&&<section className="member-groups">
                <h4>{groupLabel}</h4>
                {result.groups.map(g=>{
                    const assigned=user.group_ids.includes(g.id)
                    const action=assigned?leaveGroup:joinGroup
                    return <div className="member-role" key={g.id}>
                        <span>{groupName(g)}</span>
                        <Popconfirm title={`${action} · ${user.name} → ${g.name}`} description={groupNote} onConfirm={()=>membership(user.id,g.id,assigned)}>
                            <Button danger={assigned} disabled={saving||(!assigned&&!g.enabled)}>{action}</Button>
                        </Popconfirm>
                    </div>
                })}
            </section>}
            {!result?.roles.length&&<Empty/>}
            {result?.roles.map(role=>{
                const assigned=user.role_ids.includes(role.id)
                const action=assigned?directoryLabels.detach:directoryLabels.add
                return <div className="member-role" key={role.id}>
                    <span>{role.name}</span>
                    <Popconfirm title={`${action} · ${role.name}`} description={`${user.name} · ID ${user.id}`} okButtonProps={{danger:assigned}} onConfirm={()=>change(user.id,role.id,assigned)}>
                        <Button disabled={saving} type={assigned?'default':'primary'} danger={assigned}>{action}</Button>
                    </Popconfirm>
                </div>
            })}</>}
        </Drawer>
        </Card>
    </div>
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
