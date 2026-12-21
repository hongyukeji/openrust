import {dayBoundary} from './dates'
import {ExceptionPanel} from './exceptions'
import {RiskPanel} from './risks'
import {useAutosave} from './autosave'
import {DetailSections,FormBody,discardMessage,type Flow,type FormLayout,type FormSection} from './form-flow'
import { persistPages, restorePages } from './tab-state'
import { ImportHistory, Transfers, transferText } from './transfers'
import { SavedFilters, columnMatch, matchAll, matchAny } from './filters'
import {TwoFactor, type FactorRoutes} from './two-factor'
import { MenuEditor } from './menu-editor'
import { UserGroups } from './groups'
import { Dictionaries } from './dictionaries'
import { DataScopes } from './scopes'
import {pagePanels,resolveCatalog} from './catalog'
import { accountText, nav, panels, navigationFor, branches, branchKey, Preferences, useTableDensity, useAppearancePreference, usePreference, layoutOptions, type PreferencesState } from './navigation'
import { inspectors, Inspector } from './inspection'
import { CheckCircleOutlined, FullscreenOutlined, FullscreenExitOutlined, PushpinOutlined, MoreOutlined, DownOutlined, UserOutlined, SettingOutlined, LogoutOutlined, MenuFoldOutlined, MenuUnfoldOutlined, LockOutlined, PlusOutlined, DownloadOutlined, UploadOutlined, ReloadOutlined, DesktopOutlined } from '@ant-design/icons'
import { Mark, Icon, Toolbar, LanguageMenu, ui, eventTitle, type MenuItem, type Notice } from './workspace'
import { Overview } from './overview'
import { Relations, RelationFilter, attachment, type Relation, type Related } from './relations'
import { Children, ChildDetails, SortableRows, ChildRow, reorder, childPayload, isRequired, type Conditions, type ChildTable } from './children'
import { Editor, Preview } from './editor'
import React, { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { type ButtonProps, Checkbox, Skeleton, Avatar, Dropdown, Grid, Image, Segmented, Alert, App, Breadcrumb, Button, Card, ConfigProvider, Descriptions, Drawer, Form, Input, InputNumber, Layout, Menu, Popconfirm, Select, Space, Spin, Statistic, Switch, Table, Tabs, Tag, Timeline, Typography, theme } from 'antd'
import { failureText, loginLabel, notice, moduleText, directoryText as directoryLabels, sections, language, locale, rowText, sheetText, text } from './languages'
import { compositionLabel, passwordComposition, passwordHint, type PasswordPolicy } from './languages'
import { ModalForm, ProFormText, ProTable, type ActionType, type ProColumns } from '@ant-design/pro-components'
import { controlInput, fieldDefaults, fieldValue, optionLabel, inputType, requiredRule, type ValueField, type ListValue } from './field-value'
import { ResourceHeader, useColumnWidths } from './column-widths'
import './app.css'
import { Grants, MemberDirectory, Roles, type PermissionLabels } from './roles'
import { Organization } from './organization'
import { shortcuts } from './shortcuts'
import { taskFields } from './tasks'
import { SendMessage, Deliveries } from './deliveries'
import { MessageTemplates } from './message-templates'
import { Announcements } from './announcements'
import { TeamTasks } from './team-tasks'
import { listTitles, resourceTitle } from './languages'
import { treeText, editorText, trashText } from './languages'
import { EditOutlined } from '@ant-design/icons'
import { type FormInstance, Modal, Popover, TreeSelect, Watermark, type MenuProps } from 'antd'
import { HostComponent } from './host-component'

type Row = { id: number; $display?:Record<string,string> } & Record<string, string | number | boolean | null | ListValue>
type Field = ValueField & { dictionary?:string; only_when_required?:boolean; name: string; initial?:string; label: string; sortable: boolean; filterable: boolean; options?: [string,string][]; disabled_options?:string[];colors?:Record<string,string> }
type SlotName = 'header'|'toolbar'|'create'|'edit'|'detail'
const PendingForms=React.createContext(new Set<React.RefObject<boolean>>())
type Schema = {
    autosave?:string[]
    queued_import?:boolean
    import_history?:boolean
    queued_export?:boolean
    sections?:FormSection[]
    detail_sections?:FormSection[]
    create_layout?:FormLayout
    edit_layout?:FormLayout
    search_columns?:string[]
    range_filters?:string[]
    inline_edit?:string[]
    soft_deletes?:boolean
    bulk_delete?:boolean
    selects?: Relation[]
    children?: ChildTable[]
    slots?:Partial<Record<SlotName,PageBlock[]>>
    version_column?:string|null
    tree?:{parent:string;label:string}
    reorder?:boolean
    form?: {required?:string[];properties:Record<string,{maxLength?:number;'x-admin-required-if'?:Conditions;'x-related-ability'?:string}>}
    resource: string; fields: Field[]; actions: string[]; writable: string[]; grid: string[]; detail: string[]
    custom: { name: string; label: string; bulk?: boolean; queued?:boolean; on_edit?:boolean; confirmation?:string; icon?:string; state?:{field:string;values:string[]}; fields?:Field[]; form?:Schema['form'] }[]; searchable: boolean
}
type Result<T> = { data: T; matched_ids?:number[]; menu_depth?:number; related?:Related; blocks?:PageBlock[]; next_block_cursor?:string; history?:AuditEntry[]; message: string; meta?: { total: number }; errors?: Record<string, string[]> }
const root = document.getElementById('admin')!
const api = root.dataset.api!
function BrandMark(){
    const [failed,setFailed]=useState(false)
    return root.dataset.logo&&!failed?<img className="brand-image" alt="" style={{width:34,height:34,objectFit:'contain'}} src={root.dataset.logo} onError={()=>setFailed(true)}/>:<Mark/>
}
const tab = '@'+new URLSearchParams(location.search).get('tab')
const routeResource = root.dataset.resource!
// 编号页统一交给目录校验。未知编号也要保留，才能显示拒绝访问。
const initialResource = ((!routeResource&&tab.startsWith('@page-')) || panels[tab]===routeResource) ? tab : routeResource
type KeyRoutes={options:string;submit:string}
type HostMethods={api_tokens?:string;forgot_password?:string;two_factor?:FactorRoutes;passkey?:KeyRoutes;register?:KeyRoutes&{confirm:string};providers?:{name:string;url:string}[]}
type Session = { allowed: boolean; authenticated: boolean; csrf_token: string; login?: string; login_fields?: string[]; login_methods?:string[];login_captcha?:boolean;code_interval?:number;profile_available:boolean;password_update?:string; challenge?: string;host_methods?:HostMethods }
let csrf = ''

class RequestError extends Error {
    constructor(message: string, public fields?: Result<unknown>['errors'], public status?:number, public requestId?:string) { super(message) }
}

// 宿主密码确认要写入会话。先前的并发读取若在其后保存旧会话，会覆盖确认时间。
// 仅在宿主写入期间串行，普通列表、菜单和通知请求仍可并行。
const pendingRequests = new Set<Promise<unknown>>()
const requestListeners = new Set<() => void>()
function subscribeRequests(listener: () => void) {
    requestListeners.add(listener)
    return () => { requestListeners.delete(listener) }
}

function PageProgress({label}: {label:string}) {
    const busy = React.useSyncExternalStore(subscribeRequests, () => pendingRequests.size > 0)
    const [visible, setVisible] = useState(false)
    useEffect(() => {
        if (!busy) {
            setVisible(false)
            return
        }
        // 短请求不闪烁，并发请求全部结束后再收起。
        const timer = window.setTimeout(() => setVisible(true), 180)
        return () => window.clearTimeout(timer)
    }, [busy])
    return busy && visible ? <progress className="page-progress" aria-label={label}/> : null
}

let hostWrite: Promise<unknown> | undefined

async function request<T>(path: string, method = 'GET', body?: unknown): Promise<Result<T>> {
    const exclusive = path.startsWith('/') && method !== 'GET'
    const before = exclusive ? [...pendingRequests] : hostWrite ? [hostWrite] : []
    const token = csrf
    const send = async () => {
        if (before.length) await Promise.allSettled(before)
        if (token !== csrf) throw new RequestError(text.retry, undefined, 401)
        return sendRequest<T>(path, method, body)
    }
    const pending = send()
    pendingRequests.add(pending)
    if (pendingRequests.size === 1) requestListeners.forEach(notify => notify())
    if (exclusive) hostWrite = pending
    try {
        return await pending
    } finally {
        pendingRequests.delete(pending)
        if (!pendingRequests.size) requestListeners.forEach(notify => notify())
        if (hostWrite === pending) hostWrite = undefined
    }
}

async function sendRequest<T>(path: string, method: string, body?: unknown): Promise<Result<T>> {
    const url = new URL(path.startsWith('/') ? path : `${api}/${path}`, location.origin)
    if (url.origin !== location.origin) throw new Error(notice.origin)
    // 内置客户端沿用页面选定的语言，不转发其他参数，也不改动宿主请求。
    const { localeKey, locale } = root.dataset
    const localize = !path.startsWith('/') && localeKey && locale && !url.searchParams.has(localeKey)
    if (method === 'GET' && localize) {
        url.searchParams.set(localeKey, locale)
    }
    const response = await fetch(url, {
        method, credentials: 'same-origin',
        headers: {
            Accept: 'application/json',
            ...(body instanceof FormData ? {} : {'Content-Type': 'application/json'}),
            ...(method === 'GET' ? {} : { 'X-CSRF-TOKEN': csrf, 'X-OpenRust-Admin':'1' }),
            ...(method !== 'GET' && localize ? { 'Accept-Language': locale } : {}),
        },
        body: body instanceof FormData ? body : JSON.stringify(body),
    })
    if (response.status === 204) return { data: undefined as T, message: '' }
    if (response.status===401 && path!=='session' && path!=='login')window.dispatchEvent(new Event('admin-session-ended'))
    // 沿用框架请求编号。网关错误和调试响应可能包含内部信息，禁止将正文带入提示。
    const id = response.headers.get('x-request-id') ?? ''
    const requestId = /^[a-zA-Z0-9._:-]{1,128}$/.test(id) ? id : undefined
    const failure = () => new RequestError(failureText.failed, undefined, response.status, requestId)
    if (response.status >= 500) throw failure()
    let result:Result<T>
    try { result = await response.json() } catch { throw failure() }
    if (!response.ok) throw new RequestError(result?.message || failureText.failed, result?.errors, response.status, requestId)
    return result
}

const clearLocale=()=>request('session/locale','DELETE')

async function downloadSheet(path:string,name:string,body?:unknown){
    const response=await fetch(`${api}/${path}`,{
        method:'POST',headers:{Accept:'application/json','X-CSRF-TOKEN':csrf,...(body && !(body instanceof FormData)?{'Content-Type':'application/json'}:{})},
        body:body instanceof FormData?body:JSON.stringify(body),
    })
    if(response.status===401)window.dispatchEvent(new Event('admin-session-ended'))
    if(!response.ok)throw new Error((await response.json()).message)
    const link=document.createElement('a')
    link.href=URL.createObjectURL(await response.blob())
    link.download=`${name}.${response.headers.get("content-type")?.startsWith("text/csv")?"csv":"xlsx"}`
    link.click()
    setTimeout(()=>URL.revokeObjectURL(link.href),1000)
}

function formPayload(values:Record<string,unknown>,fields?:Field[],form?:Schema['form']) {
    const changes={...values}
    for(const f of fields??[]) {
        if(f.control==='password' && (changes[f.name]===''||changes[f.name]==null))delete changes[f.name]
        if(!f.only_when_required||!(f.name in changes))continue
        const conditions=form?.properties[f.name]?.['x-admin-required-if']
        if(conditions?.length&&!isRequired(conditions,values))changes[f.name]=null
    }
    return changes
}

// 输入法仍在选词时，不让回车提交表单或让 Esc 关闭编辑器。
function protectComposition(event: React.KeyboardEvent) {
    if (!event.nativeEvent.isComposing || !['Enter','Escape'].includes(event.key)) return
    event.stopPropagation()
    if (event.key === 'Enter') event.preventDefault()
}

function fieldInput(f: Field, form?:Schema['form'], step=false) {
    const property = form?.properties[f.name]
    const max = property?.maxLength
    const conditions = property?.['x-admin-required-if']
    const item = (linked:boolean) => <Form.Item key={f.name} hidden={f.only_when_required&&!linked} name={f.name} label={f.label}
        required={linked || form?.required?.includes(f.name)} rules={linked||(step&&form?.required?.includes(f.name))?[requiredRule(f)]:undefined} valuePropName={f.kind === 'boolean' ? 'checked' : 'value'}>
        {controlInput(f) ?? (
         f.kind === 'textarea' ? <Editor max={max}/> :
         f.kind === 'integer' ? <InputNumber precision={0}/> : f.kind === 'boolean' ? <Switch/> : <Input type={inputType(f)} count={max?{max,show:true,strategy:value=>Array.from(value).length}:undefined}/>)}
    </Form.Item>
    if(!conditions?.length)return item(false)
    return <Form.Item key={f.name} noStyle dependencies={conditions.map(([name])=>name)}>
        {({getFieldsValue})=>item(isRequired(conditions,getFieldsValue(true)))}
    </Form.Item>
}

// 单列列表使用已有的全局搜索，避免渲染两个相同的输入框。
function filterChoices(field:Field){
    const control=field.control
    if(!control||typeof control!=='object'||!('region' in control))return field.options
    const parents=new Set(control.region.map(([,parent])=>parent))
    return field.options?.filter(([key])=>!parents.has(key))
}

function individualKeys(schema:Schema) {
    if(schema.tree || !schema.search_columns || schema.search_columns.length<2)return []
    return schema.search_columns.map(name=>'match['+name+']')
}

function relationKeys(schema:Schema) {
    return (schema.selects??[]).filter(item=>item.filterable).map(item=>'related['+item.name+']')
}

function validTarget(value:string) {
    return /^[1-9][0-9]{0,15}$/.test(value)&&Number.isSafeInteger(Number(value))
}

// 只接受一个明确目标，避免把科学计数法、舍入后的大整数或重复参数当成记录编号。
function resourceTarget(query:URLSearchParams) {
    const edit=query.getAll('edit')
    const record=query.getAll('record')
    if(edit.length+record.length!==1)return {}
    if(edit.length && (edit[0]==='new'||validTarget(edit[0])))return {editor:edit[0]}
    if(record.length && validTarget(record[0]))return {record:Number(record[0])}
    return {}
}

function rangeKeys(schema:Schema) {
    return (schema.range_filters??[]).flatMap(name=>['min['+name+']','max['+name+']'])
}

// 不将数据库的 64 位主键转为 JS 浮点数。
function dateBound(grid:Field[],key:string) {
    return grid.some(f=>f.kind==='date' && key.slice(4,-1)===f.name)
}

function reversed(low:string,high:string,calendar:boolean) {
    return calendar ? low>high : BigInt(low)>BigInt(high)
}

function validBound(value:string,calendar:boolean) {
    if(calendar){
        if(!/^[0-9]{4}-[0-9]{2}-[0-9]{2}$/.test(value)||value.startsWith('0000'))return false
        const date=new Date(value+'T00:00:00Z')
        return Number.isFinite(date.getTime())&&date.toISOString().slice(0,10)===value
    }
    return /^(0|-?[1-9][0-9]{0,18})$/.test(value) &&
        BigInt(value)>=-9223372036854775808n && BigInt(value)<=9223372036854775807n
}

function listState(schema:Schema, grid:Field[]) {
    const query = new URLSearchParams(location.search)
    const positive = (key:string, fallback:number, max:number) => {
        const value = Number(query.get(key))
        return Number.isSafeInteger(value) && value > 0 && value <= max ? value : fallback
    }
    const filters:Record<string,string> = {}
    for (const field of grid) {
        const value = query.get(`filter[${field.name}]`)
        if (field.filterable && value && (!field.options || filterChoices(field)?.some(([key]) => key === value))) filters[field.name] = value
    }
    for(const key of individualKeys(schema)) {
        const value=query.get(key)?.trim()
        if(value && new TextEncoder().encode(value).length<=512)filters[key]=value
    }
    if(query.get('match_mode')==='any'&&individualKeys(schema).some(key=>filters[key]))filters['match-mode']='any'
    for(const key of relationKeys(schema)) {
        const value=query.get(key)
        if(value && validTarget(value))filters[key]=value
    }
    for(const key of rangeKeys(schema)) {
        const value=query.get(key)
        if(value && validBound(value,dateBound(grid,key)))filters[key]=value
    }
    const keyword = schema.searchable ? query.get('search') ?? '' : ''
    return {filters, keyword:new TextEncoder().encode(keyword).length <= 512 ? keyword : '',
        sort:query.get('sort'),page:positive('page',1,Number.MAX_SAFE_INTEGER),size:positive('per_page',20,100)}
}

type Branch = Row & { children?:Branch[] }
function treeRows(rows:Row[],tree:NonNullable<Schema['tree']>,term:string,query:URLSearchParams,matchedIds?:number[]){
    const matched=matchedIds && new Set(matchedIds)
    const filters=Array.from(query.entries()).filter(([key])=>key.startsWith('filter['))
    const nodes=new Map<number,Branch>(rows.map(row=>[row.id,{...row}]))
    const visible=new Set<number>()
    for(const row of rows){
        if(matched&&!matched.has(row.id))continue
        if(filters.some(([key,value])=>String(row[key.slice(7,-1)])!==value))continue
        if(term&&!String(row[tree.label]).toLowerCase().includes(term.toLowerCase()))continue
        let node=nodes.get(row.id)
        while(node&&!visible.has(node.id)){
            visible.add(node.id)
            node=nodes.get(Number(node[tree.parent]))
        }
    }
    const roots:Branch[]=[]
    for(const node of nodes.values())if(visible.has(node.id)){
        const parent=nodes.get(Number(node[tree.parent]))
        if(parent)(parent.children??=[]).push(node)
        else roots.push(node)
    }
    return roots
}

function applicable(action:Schema['custom'][number], row:Row) {
    const condition = action.state
    if(!condition)return true
    const value=row[condition.field]
    return typeof value==='string' && condition.values.includes(value)
}

function RowPreview({path,render}:{path:string;render:(row:Row,related?:Related)=>React.ReactNode}) {
    const [result,setResult]=useState<Result<Row>>()
    const [error,setError]=useState('')
    const [attempt,retry]=useState(0)
    useEffect(()=>{
        let active=true
        request<Row>(path).then(data=>{if(active)setResult(data)}).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[path,attempt])
    if(error)return <Alert type="error" title={error} action={<Button onClick={()=>{setError('');retry(n=>n+1)}}>{text.retry}</Button>}/>
    return result?<section className="row-preview">{render(result.data,result.related)}</section>:<Skeleton active paragraph={{rows:2}}/>
}

type BatchReceipt={id:string;status:'pending'|'failed'|'cancelled'|'completed'}
const batchLabels:Record<typeof language,[string,string,string,string,string]>={
    'zh-Hans':['后台执行','等待执行','执行失败','已取消','执行完成'],
    'zh-Hant':['背景執行','等待執行','執行失敗','已取消','執行完成'],
    en:['Run in background','Pending','Failed','Cancelled','Completed'],
    ja:['バックグラウンドで実行','待機中','失敗','キャンセル済み','完了'],
    ko:['백그라운드 실행','대기 중','실패','취소됨','완료'],
    fr:['Exécuter en arrière-plan','En attente','Échec','Annulé','Terminé'],
    de:['Im Hintergrund ausführen','Ausstehend','Fehlgeschlagen','Abgebrochen','Abgeschlossen'],
    es:['Ejecutar en segundo plano','Pendiente','Error','Cancelado','Completado'],
    pt:['Executar em segundo plano','Pendente','Falha','Cancelado','Concluído'],
    it:['Esegui in background','In attesa','Non riuscito','Annullato','Completato'],
    ru:['Выполнить в фоне','В ожидании','Ошибка','Отменено','Выполнено'],
    ar:['تشغيل في الخلفية','قيد الانتظار','فشل','ملغى','اكتمل'],
    hi:['पृष्ठभूमि में चलाएँ','लंबित','विफल','रद्द','पूर्ण'],
    id:['Jalankan di latar belakang','Menunggu','Gagal','Dibatalkan','Selesai'],
    vi:['Chạy nền','Đang chờ','Thất bại','Đã hủy','Hoàn tất'],
    th:['ทำงานเบื้องหลัง','รอดำเนินการ','ล้มเหลว','ยกเลิกแล้ว','เสร็จสิ้น'],
    tr:['Arka planda çalıştır','Bekliyor','Başarısız','İptal edildi','Tamamlandı'],
    nl:['Op de achtergrond uitvoeren','In afwachting','Mislukt','Geannuleerd','Voltooid'],
}
const [background,pendingBatch,failedBatch,cancelledBatch,completedBatch]=batchLabels[language]
const batchStatus={pending:pendingBatch,failed:failedBatch,cancelled:cancelledBatch,completed:completedBatch}

function ResourceTable({ schema,user,title,refreshSchema }: { schema: Schema;user:number;title:string;refreshSchema:()=>void }) {
    const resource = schema.resource
    const [density,setDensity]=useTableDensity(`${adminHome}.${user}`)
    const sizing=useColumnWidths([adminHome,user,resource].join('.'))
    const { message, modal } = App.useApp()
    const [selectedRows, setSelection] = useState<Row[]>([])
    const selection = selectedRows.map(row=>row.id)
    const selectionQuery = useRef('')
    const selectionLimit = 100
    const selectRows = (keys:React.Key[],rows:Row[])=>{
        if(keys.length>selectionLimit) {
            message.warning(rowText.bulk+' · '+keys.length+' / '+selectionLimit)
            return
        }
        // 只携带用户勾选时看到的版本。翻页重新拉取的行不能替用户更新版本号。
        setSelection(previous=>{
            const sources=new Map([...rows,...previous].map(row=>[row.id,row]))
            const version=schema.version_column
            return keys.flatMap(key=>{
                const row=sources.get(Number(key))
                if(!row)return []
                const selected:Row={id:row.id}
                if(version)selected[version]=row[version]
                for(const action of bulk)if(action.state)selected[action.state.field]=row[action.state.field]
                return [selected]
            })
        })
    }
    const versions = (rows:Row[]) => {
        const column = schema.version_column
        return column ? {versions:Object.fromEntries(rows.map(row=>[row.id,row[column]]))} : {}
    }
    const compactDetail = Grid.useBreakpoint().md === false
    const viewPrefix = React.useId()
    const detailTrigger = useRef<HTMLElement | undefined>(undefined)
    const trashAccess=schema.actions.includes('view_trashed')
    const trashed=new URLSearchParams(location.search).get('trash')==='1'
    const bulk = trashed?[]:schema.custom.filter(action => action.bulk)
    if (!trashed && schema.bulk_delete && schema.actions.includes('delete')) {
        bulk.push({name:'delete',label:schema.soft_deletes?trashText.discard:trashText.purge})
    }
    const [batch,setBatch]=useState<(BatchReceipt&{path:string})>()
    const [batchError,setBatchError]=useState('')
    const [checkBatch,checkAgain]=useState(0)
    useEffect(()=>{
        if(!batch||batch.status!=='pending')return
        let active=true
        let timer:number
        const poll=async()=>{
            try{
                const {data}=await request<BatchReceipt>(batch.path+'/'+batch.id)
                if(!active)return
                if(data.status==='pending')timer=window.setTimeout(poll,3000)
                else{
                    setBatch({...data,path:batch.path})
                    if(data.status==='completed')void table.current?.reload()
                }
            }catch(error){if(active)setBatchError((error as Error).message)}
        }
        timer=window.setTimeout(poll,500)
        return ()=>{active=false;clearTimeout(timer)}
    },[batch,checkBatch])
    const [command,setCommand]=useState<{action:Schema['custom'][number];path:string;rows:Row[];ids?:React.Key[]}>()
    // 弹层退出动画可能与下一行重叠。每次打开都绑定独立的表单实例。
    const [inline,setInline]=useState<{field:string; row:Row; editor:React.RefObject<FormInstance|null>}>()
    const [argumentsForm]=Form.useForm()
    const [form] = Form.useForm()
    const table = useRef<ActionType>(undefined)
    const importPicker = useRef<HTMLInputElement>(null)
    const [showImports,setShowImports]=useState(false)
    const [exportQuery,setExportQuery] = useState<string>()
    const [panel, setPanel] = useState<{ mode: 'view' | 'edit' | 'create'; row?: Row; parent?:number; related?:Related; blocks?:PageBlock[]; next_block_cursor?:string; history?:AuditEntry[] }>()
    const [siblings,setSiblings]=useState<Row[]>()
    function moveSibling(from:number,to:number) {
        setSiblings(rows=>{
            if(!rows||saving)return rows
            const next=rows.slice()
            next.splice(to,0,...next.splice(from,1))
            return next
        })
    }
    const [categories,setCategories]=useState<Row[]>([])
    const [expanded,setExpanded]=useState<React.Key[]>([])
    const tree=schema.tree
    const parentOptions=()=>{
        if(!tree)return []
        const excluded=new Set([panel?.row?.id])
        const queue=[panel?.row?.id]
        while(queue.length){
            const parent=queue.pop()
            if(parent)for(const row of categories)if(row[tree.parent]===parent&&!excluded.has(row.id)){excluded.add(row.id);queue.push(row.id)}
        }
        return [{id:0,value:0,title:treeText.rootCategory,pId:-1},...categories.filter(row=>!excluded.has(row.id)).map(row=>({id:row.id,pId:Number(row[tree.parent]),value:row.id,title:String(row[tree.label])}))]
    }
    const [saving, setSaving] = useState(false)
    const can = (name: string) => schema.actions.includes(name)&&(!trashed||['restore_deleted','force_delete'].includes(name))
    const field = (name: string) => schema.fields.find(f => f.name === name)!
    const grid = schema.grid.map(field)
    const [initial] = useState(() => listState(schema,grid))
    const sequence = useRef(0)
    const opening = useRef(0)
    const [loadingBlocks,setLoadingBlocks] = useState(false)
    const submitTo = useRef<'return'|'edit'|'create'>('return')
    const [formRevision,setFormRevision]=useState(0)
    const [maximized,setMaximized]=useState(false)
    const {keepEditing,addNext}=editorText
    function showRecord(id?:number) {
        const url=new URL(location.href)
        if(id)url.searchParams.set('record',String(id))
        else url.searchParams.delete('record')
        history.replaceState(history.state,'',url)
    }
    function listUrl() {
        const url=new URL(pageUrl(resource),location.origin)
        const {record}=resourceTarget(new URLSearchParams(location.search))
        if(trashed)url.searchParams.set('trash','1')
        if(record&&can('view'))url.searchParams.set('record',String(record))
        return url
    }
    function savedUrl(query:string) {
        const url=listUrl()
        url.searchParams.delete('record')
        const params=new URLSearchParams(query)
        if(!params.size)return
        // 只重放当前已授权的查询参数。本地偏好不能决定跳转地址或传入记录编号。
        for(const [key,value] of params) {
            if(!value || params.getAll(key).length!==1)return
            if(key==='search') {
                if(!schema.searchable || new TextEncoder().encode(value).length>512)return
            } else if(key==='match_mode') {
                if(value!=='any'||!individualKeys(schema).some(key=>params.has(key)))return
            } else if(individualKeys(schema).includes(key)) {
                if(!value.trim()||new TextEncoder().encode(value).length>512)return
            } else if(relationKeys(schema).includes(key)) {
                if(!validTarget(value))return
            } else if(rangeKeys(schema).includes(key)) {
                if(!validBound(value,dateBound(grid,key)))return
            } else if(key==='sort') {
                if(!grid.some(f=>f.sortable && (value===f.name || value==='-'+f.name)))return
            } else {
                const field=grid.find(f=>f.filterable && key==='filter['+f.name+']')
                if(!field || (field.options && !filterChoices(field)?.some(([v])=>v===value)))return
            }
            url.searchParams.set(key,value)
        }
        for(const name of schema.range_filters??[]) {
            const low=params.get('min['+name+']'), high=params.get('max['+name+']')
            if(low && high && reversed(low,high,field(name).kind==='date'))return
        }
        return url
    }
    const {editor,record} = resourceTarget(new URLSearchParams(location.search))
    const standalone = !tree && (editor === 'new' ? can('create') : !!editor && can('view') && can('update'))
    const dirty=useRef(false)
    const actionDirty=useRef(false)
    const [edited,setEdited]=useState(false)
    function markEdited(value:boolean){
        dirty.current=value
        setEdited(value)
    }
    const flow=useRef<Flow>(null)
    const pending=React.useContext(PendingForms)
    useEffect(()=>{
        pending.add(dirty)
        pending.add(actionDirty)
        return ()=>{pending.delete(dirty);pending.delete(actionDirty)}
    },[pending])
    useEffect(()=>{
        function warn(e:BeforeUnloadEvent){if(dirty.current||actionDirty.current){e.preventDefault();e.returnValue=true}}
        window.addEventListener('beforeunload',warn)
        return ()=>{sequence.current++;opening.current++;window.removeEventListener('beforeunload',warn)}
    },[])
    const draft=useAutosave({
        active:standalone&&!!panel,resource,user,fields:schema.autosave??[],id:panel?.row?.id,
        revision:Number(panel?.row?.[schema.version_column??'']??0),request,form,edited:()=>markEdited(true)
    })
    const [loadError,setLoadError] = useState('')
    function close() {
        if (!standalone) return setPanel(undefined)
        const url = new URL(location.href)
        url.searchParams.delete('edit')
        location.replace(url)
    }
    useEffect(() => {
        if(!standalone){
            if(record && can('view'))void open('view',{id:record})
            else {
                const url=new URL(location.href)
                if(url.searchParams.has('edit')||url.searchParams.has('record')){
                    url.searchParams.delete('edit')
                    url.searchParams.delete('record')
                    history.replaceState(history.state,'',url)
                }
            }
            return
        }
        if (editor === 'new') setPanel({mode:'create'})
        else request<Row>(`${resource}/${editor}`).then(({data,related}) => setPanel({mode:'edit',row:data,related})).catch(e => setLoadError(e.message))
    }, [])
    const display = (f: Field, row?: Row) => {
        const value = row?.[f.name]
        const label = row?.$display?.[f.name]
        if(value!=null&&typeof label==='string')
            return <Typography.Text copyable={f.copyable&&{text:String(value)}} style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere'}}>{label}</Typography.Text>
        if(tree&&f.name===tree.parent)return value?categories.find(c=>c.id===value)?.[tree.label]:treeText.rootCategory
        if (value == null) return '—'
        if (Array.isArray(value)) return fieldValue(f,value)
        if (typeof value === 'boolean') return fieldValue(f, value ? rowText.yes : rowText.no)
        if (f.kind === 'textarea') return fieldValue(f,value,<Preview value={String(value)}/>)
        const option = f.options?.find(([key]) => key === value)
        return option ? fieldValue(f,option[1],<Tag color={f.colors?.[option[0]]||(f.options?.indexOf(option) ? 'success' : 'processing')}>{optionLabel(f,option[0],option[1])}</Tag>) : fieldValue(f,value)
    }
    async function open(mode: 'view' | 'edit' | 'create', item?: Row, trigger?: HTMLElement) {
        const serial=++opening.current
        if (!tree && mode !== 'view' && (schema.writable.some(name => field(name).kind === 'textarea') || matchMedia('(max-width: 767px)').matches)) {
            const url = new URL(location.href)
            url.searchParams.delete('record')
            url.searchParams.set('edit',item ? String(item.id) : 'new')
            location.assign(url)
            return
        }
        try {
            const result = item && await request<Row>(`${resource}/${item.id}${mode==='view'?'?blocks=1':''}`)
            if(serial!==opening.current)return
            detailTrigger.current = trigger
            showRecord(mode==='view'?item?.id:undefined)
            setFormRevision(v=>v+1)
            setPanel({mode,row:result?.data,related:result?.related,blocks:result?.blocks,next_block_cursor:result?.next_block_cursor,history:result?.history})
        } catch (error) {
            if(serial!==opening.current)return
            showRecord()
            message.error((error as Error).message)
        }
    }
    async function moreBlocks(){
        if(loadingBlocks||!panel?.row||!panel.next_block_cursor)return
        const serial=opening.current
        const cursor=encodeURIComponent(panel.next_block_cursor)
        setLoadingBlocks(true)
        try{
            const result=await request<Row>(`${resource}/${panel.row.id}?blocks=1&block_cursor=${cursor}`)
            if(serial!==opening.current)return
            // 记录已被他人改写时重新读取首屏，不拼接不同版本的数据。
            const version=schema.version_column
            if(version&&result.data[version]!==panel.row[version]){
                await open('view',panel.row,detailTrigger.current)
                return
            }
            setPanel(current=>current===panel?{...current,blocks:[...current.blocks??[],...result.blocks??[]],next_block_cursor:result.next_block_cursor}:current)
        }catch(error){
            if(serial!==opening.current)return
            if(error instanceof RequestError&&(error.status===403||error.status===404)){
                showRecord()
                setPanel(undefined)
            }
            message.error((error as Error).message)
        }finally{setLoadingBlocks(false)}
    }
    async function mutate(path: string, method: string, values?: unknown, next:'return'|'create'|'edit'|'inline'='return') {
        if(saving)return
        setSaving(true)
        try {
            if(path.endsWith('/batches')&&method==='POST'){
                const {data}=await request<BatchReceipt>(path, method, values)
                actionDirty.current=false
                setCommand(undefined)
                setSelection([])
                setBatchError('')
                setBatch({...data,path})
                if(data.status==='completed')void table.current?.reload()
                return
            }
            const saved=await request<{id?:number;redirect_resource?:string}>(path, method, values)
            actionDirty.current=false
            markEdited(false)
            if(standalone&&!command)await draft.clear()
            const destination=saved.data?.redirect_resource
            if(destination&&/^[a-zA-Z0-9_-]+$/.test(destination)){
                location.assign(pageUrl(destination))
                return
            }
            const target=next==='create'?'new':next==='edit'?saved.data?.id:undefined
            if (standalone) {
                if (!target)return close()
                const url=new URL(location.href)
                url.searchParams.set('edit',String(target))
                location.replace(url)
                return
            }
            setSelection([])
            setInline(undefined)
            setCommand(undefined)
            setSiblings(undefined)
            if(panel?.mode==='view')showRecord()
            setPanel(undefined)
            await table.current?.reload()
            message.success(rowText.success)
            if(target==='new'){
                setFormRevision(v=>v+1)
                setPanel({mode:'create',parent:panel?.parent})
            }else if(target)await open('edit',{id:target})
        } catch (error) {
            if(standalone&&!command&&error instanceof RequestError&&error.status===409)draft.save(true)
            if (error instanceof RequestError && error.fields && (panel || command || next==='inline')) {
                const active = next==='inline'?inline?.editor.current:command ? argumentsForm : form
                const issues=Object.entries(error.fields).map(([key, errors]) => ({
                    name:key.split('.').map(part=>/^\d+$/.test(part)?Number(part):part),errors,
                }))
                if (!command && next!=='inline') flow.current?.reveal(issues[0]?.name[0])
                active?.setFields(issues)
                const first=issues[0]?.name
                if (first && active?.getFieldInstance(first)) requestAnimationFrame(()=>active.scrollToField(first,{block:'center',focus:true}))
                else message.error(issues[0]?.errors[0]??error.message)
            } else message.error((error as Error).message)
        } finally { setSaving(false) }
    }
    async function previewSheet(file:File) {
        if (file.size > 2 * 1024 * 1024) {message.error(sheetText.size); return}
        const data = new FormData()
        data.append('file',file)
        setSaving(true)
        try {
            const result = await request<{total:number,failures:{row:number,fields:string[]}[]}>(`${resource}/import/preview`,'POST',data)
            const {total,failures}=result.data
            const title=<>{ui.preview} · <bdi>{file.name}</bdi> ({total})</>
            if(failures.length) {
                modal.error({title,content:<><ol style={{maxHeight:'40vh',overflow:'auto'}}>
                    {failures.map(({row,fields})=><li value={row} key={row}>{fields.join(', ')||'—'}</li>)}
                </ol>
                <Space wrap>{(['xlsx','csv'] as const).map(format=><Button key={format} onClick={()=>downloadSheet(
                    `${resource}/import/failures?format=${format}`,`${resource}-failures`,data
                ).catch(error=>message.error(error.message))}>{sheetText.failures} {format.toUpperCase()}</Button>)}</Space></>})
                return
            }
            let queued=false
            modal.confirm({title,content:<>
                <p>{sheetText.rows} {rowText.rollback}</p>
                {schema.queued_import&&<Checkbox onChange={e=>{queued=e.target.checked}}>{background}</Checkbox>}
            </>,okText:sheetText.formats,onOk:async()=>{
                if(!queued)return mutate(`${resource}/import`,'POST',data)
                try {
                    await request(`${resource}/import/queue`,'POST',data)
                    setShowImports(true)
                } catch(error) {message.error((error as Error).message)}
            }})
        } catch(error) {message.error((error as Error).message)}
        finally {setSaving(false)}
    }
    async function exportSheet(format: "xlsx"|"csv",queued=false) {
        if (exportQuery === undefined) return
        setSaving(true)
        try {
            const query=new URLSearchParams(exportQuery)
            query.set('format',format)
            if(queued){
                await request(`${resource}/export/queue?${query}`,'POST')
                message.success(transferText.submitted)
            }else await downloadSheet(`${resource}/export?${query}`,resource)
        } catch (error) { message.error((error as Error).message) }
        finally { setSaving(false) }
    }
    const slot = (name:SlotName)=>{
        const blocks = schema.slots?.[name]
        return blocks?.length ? <section key={name} data-slot={name} className="resource-slot">
            <WidgetBoundary label={title}><PageContent blocks={blocks}/></WidgetBoundary>
        </section> : null
    }
    const defaults=fieldDefaults(schema.writable.map(field))
    if(tree)defaults[tree.parent]=panel?.parent??0
    const mediaPolicy=useUploadPolicy(!!panel&&panel.mode!=='view'&&!!schema.selects?.some(f=>f.upload))
    async function attach(file:File) {
        const data=new FormData()
        data.append('file',file)
        setSaving(true)
        try{return (await request<{id:number}>('media','POST',data)).data.id}
        finally{setSaving(false)}
    }
    function details(row?:Row,related?:Related) {
        const sections=schema.detail_sections??[]
        const grouped=new Set(sections.flatMap(section=>section.fields))
        const controls=new Map<string,React.ReactNode>()
        const fields=schema.detail.map(field).map(f=>({key:f.name,label:f.label,children:display(f,row)}))
        for(const item of fields)if(grouped.has(item.key))
            controls.set(item.key,<Descriptions column={1} items={[item]}/>)
        const remaining=fields.filter(item=>!grouped.has(item.key))
        if(remaining.length)controls.set('remaining-fields',<Descriptions key="remaining-fields" column={1} items={remaining}/>)
        for(const f of schema.selects??[])if(related?.[f.name])
            controls.set(f.name,<Relations media={{base:api}} key={f.name} fields={[f]} related={related} resource={resource} request={request} mode="view"/>)
        for(const table of schema.children??[])
            controls.set(table.name,<ChildDetails key={table.name} table={table} data={row?.[table.name]}/>)
        return <DetailSections sections={sections} controls={controls}/>
    }
    const layout=panel?.mode==='create'?schema.create_layout:schema.edit_layout
    function inputsFor(current:NonNullable<typeof panel>) {
        const controls = new Map<string,React.ReactNode>()
        for(const f of schema.writable.map(field)) {
            if(f.control==='hidden')continue
            controls.set(f.name,tree&&f.name===tree.parent?<Form.Item key={f.name} name={f.name} label={f.label} rules={[{required:true}]}>
                <TreeSelect treeDataSimpleMode treeDefaultExpandAll showSearch treeNodeFilterProp="title" treeData={parentOptions()}/>
            </Form.Item>:fieldInput(f,schema.form,layout==='steps'))
        }
        for(const item of schema.selects??[]) {
            if(current.mode!=='create'&&!current.related?.[item.name])continue
            if(current.mode==='create'&&!item.writable)continue
            controls.set(item.name,<Relations media={{base:api,policy:mediaPolicy.forType,upload:attach}} key={item.name} fields={[item]} related={current.related} resource={resource} request={request} mode={current.mode}/>)
        }
        for(const table of schema.children??[]) {
            if(!table.writable && current.mode==='create')continue
            controls.set(table.name,table.writable?<Children key={table.name} table={table}/>:
                <ChildDetails key={table.name} table={table} data={current.row?.[table.name]}/>)
        }
        return controls
    }
    const recordActions = (row:Row,editing=false) => schema.custom.filter(a=>(!editing||a.on_edit)&&applicable(a,row)).map(a => a.fields?.length
            ? <Button icon={a.icon&&<span aria-hidden="true"><Icon name={a.icon}/></span>} disabled={saving||(editing&&edited)} type="link" key={a.name} onClick={()=>setCommand({action:a,rows:[row],path:`${resource}/${row.id}/actions/${a.name}`})}>{a.label}</Button>
            : <Popconfirm key={a.name} disabled={saving||(editing&&edited)} description={a.confirmation} title={`${rowText.confirm} · ${a.label}`} onConfirm={() => mutate(`${resource}/${row.id}/actions/${a.name}`, 'POST',schema.version_column?versions([row]):undefined)}>
            <Button icon={a.icon&&<span aria-hidden="true"><Icon name={a.icon}/></span>} disabled={saving||(editing&&edited)} type="link">{a.label}</Button>
        </Popconfirm>)
    function closeAction(){
        if(saving)return
        const discard=()=>{actionDirty.current=false;setCommand(undefined)}
        if(actionDirty.current)modal.confirm({title:discardMessage,onOk:discard})
        else discard()
    }
    const actionDrawer=<Drawer open={!!command} destroyOnHidden title={command?.action.label} onClose={closeAction}>
            {command&&<Form form={argumentsForm} layout="vertical" clearOnDestroy disabled={saving} onValuesChange={()=>{actionDirty.current=true}}
                initialValues={fieldDefaults(command.action.fields??[])} onKeyDownCapture={protectComposition}
                onFinish={values=>mutate(command.path,'POST',{...formPayload(values,command.action.fields,command.action.form),...(command.ids?{ids:command.ids}:{}),...versions(command.rows)})}>
                {command.action.confirmation&&<Alert type="warning" showIcon title={command.action.confirmation}/>}
                {command.ids&&<Alert type="info" title={rowText.rollback} description={command.ids.length}/>}
                {command.action.fields?.map(f=>{
                    const lookup=command.action.form?.properties[f.name]?.['x-related-ability']&&schema.selects?.find(s=>s.name===f.name&&s.writable)
                    return lookup?<Relations key={f.name} fields={[{...lookup,label:f.label}]} resource={resource} request={request} mode="create"/>:
                        fieldInput(f,command.action.form)
                })}
                <Button type="primary" htmlType="submit" loading={saving}>{rowText.confirm}</Button>
            </Form>}
        </Drawer>
    // 复用当前账号已有的详情投影。只读值没有表单名称，避免回传作者、状态或版本列。
    const readOnly=panel?.mode==='edit'&&panel.row?schema.detail
        .filter(name=>!schema.writable.includes(name)&&Object.hasOwn(panel.row!,name))
        .map(field).map(f=>({key:f.name,label:f.label,children:display(f,panel.row)})):[]
    const inputs=panel && panel.mode!=='view' && inputsFor(panel)
    const fields = panel && inputs && <Form key={formRevision} disabled={saving} onKeyDownCapture={protectComposition} onSubmitCapture={event=>{
        if(flow.current?.advance()){event.preventDefault();event.stopPropagation()}
    }} onFinishFailed={({errorFields})=>{
        submitTo.current='return'
        flow.current?.reveal(errorFields[0]?.name[0])
        if(errorFields.length)requestAnimationFrame(()=>form.scrollToField(errorFields[0].name,{block:'center',focus:true}))
    }} onValuesChange={changed=>{
        markEdited(true)
        draft.save(false,changed)
        for(const item of schema.selects??[])if(item.writable&&item.depends_on&&Object.hasOwn(changed,item.depends_on)){
            form.setFieldValue(item.name,null)
        }
    }} form={form} layout="vertical" clearOnDestroy initialValues={panel.row??defaults}
        onFinish={values => {
            if(saving)return
            const next=submitTo.current
            submitTo.current='return'
            const changes=formPayload(values,schema.fields,schema.form)
            for (const table of schema.children??[]) {
                const rows=changes[table.name]
                if(!table.writable || rows===undefined)delete changes[table.name]
                else if(Array.isArray(rows))changes[table.name]=childPayload(table,rows)
            }
            for(const f of schema.fields)if(panel.row&&changes[f.name]===panel.row[f.name]&&f.disabled_options?.includes(String(changes[f.name])))delete changes[f.name]
            return mutate(panel.row ? `${resource}/${panel.row.id}` : resource, panel.row ? 'PATCH' : 'POST', panel.row ? {...changes,...versions([panel.row])} : changes,next)
        }}>
        {draft.notice}
        {!!readOnly.length&&<Descriptions className="resource-readonly" size="small" bordered
            style={{marginBottom:16,overflowWrap:'anywhere'}} column={{xs:1,sm:2,lg:3}} items={readOnly}/>}
        {panel.mode==='create'&&schema.writable.map(field).filter(f=>f.control==='hidden').map(f=>
            <Form.Item hidden key={f.name} name={f.name}><Input type="hidden"/></Form.Item>)}
        <FormBody ref={flow} layout={layout} sections={schema.sections} controls={inputs}
            standalone={standalone} busy={saving}
            exit={standalone&&<Button disabled={saving} onClick={close}>{rowText.records}</Button>}
            submit={<>
                <Button type="primary" loading={saving} aria-label={rowText.save} aria-busy={saving} htmlType="submit">{rowText.save}</Button>
                {(can('create')||(can('update')&&can('view')))&&<Dropdown disabled={saving} trigger={['click']} menu={{
                    items:[...(can('update')&&can('view')?[{key:'edit',label:keepEditing}]:[]),...(can('create')?[{key:'create',label:addNext}]:[])],
                    onClick:({key})=>{submitTo.current=key==='edit'?'edit':'create';form.submit()}
                }}>
                    <Button aria-label={rowText.actions} icon={<DownOutlined/>}/>
                </Dropdown>}
                {panel.mode==='edit'&&panel.row&&recordActions(panel.row,true)}
            </>}>
            {slot(panel.mode==='create'?'create':'edit')}
        </FormBody>
    </Form>
    if (standalone) return <><Card className={maximized?'editor-maximized':undefined} title={editor === 'new' ? rowText.create : rowText.edit}
        extra={<Button type="text" aria-label={shortcuts.fullscreen} title={shortcuts.fullscreen} aria-pressed={maximized}
            icon={maximized?<FullscreenExitOutlined/>:<FullscreenOutlined/>} onClick={()=>setMaximized(value=>!value)}/>}>
        {loadError ? <Alert type="error" title={loadError} action={<Button onClick={close}>{rowText.records}</Button>}/> : fields ?? <Spin/>}
    </Card>{actionDrawer}</>
    const switchList=()=>{
        const url=new URL(location.href)
        for(const key of ['page','record','edit','trash'])url.searchParams.delete(key)
        if(!trashed)url.searchParams.set('trash','1')
        location.assign(url)
    }
    if(trashed&&!trashAccess)return <Alert type="error" title={text.denied} action={<Button onClick={switchList}>{rowText.records}</Button>}/>
    function cell(f:Field,row:Row) {
        const value=display(f,row)
        if(!can('update')||!can('view')||!schema.version_column||!schema.inline_edit?.includes(f.name))return value
        const active=inline?.field===f.name&&inline.row.id===row.id?inline.row:undefined
        const label=rowText.edit+' · '+f.label
        // 只对显式开启行内编辑的非空复选框提供开关。服务端确认后从列表重读值。
        const checked=row[f.name]
        if(f.control==='checkbox'&&typeof checked==='boolean'){
            return <Switch aria-label={label+' · #'+row.id} checked={checked} disabled={saving}
                onChange={next=>mutate(resource+'/'+row.id,'PATCH',{[f.name]:next,...versions([row])},'inline')}/>
        }
        function toggle(open:boolean){
            if(!saving)setInline(previous=>open?{field:f.name,row,editor:React.createRef<FormInstance>()}:previous?.field===f.name&&previous.row.id===row.id?undefined:previous)
        }
        const editor=active&&<Form ref={inline?.editor} name={`inline_${active.id}_${f.name}`} className="inline-editor" layout="vertical" clearOnDestroy onKeyDownCapture={protectComposition}
            initialValues={{[f.name]:active[f.name]}} disabled={saving}
            onDoubleClick={e=>e.stopPropagation()}
            onKeyDown={e=>{if(e.key==='Escape'&&!saving){e.stopPropagation();setInline(undefined)}}}
            onFinish={input=>mutate(resource+'/'+active.id,'PATCH',{[f.name]:input[f.name],...versions([active])},'inline')}>
            {fieldInput(f,schema.form)}
            <Button type="primary" htmlType="submit" aria-label={rowText.save} aria-busy={saving} loading={saving}>{rowText.save}</Button>
        </Form>
        const trigger=<Button type="text" size="small" icon={<EditOutlined/>} aria-label={label} title={label} disabled={saving} onClick={compactDetail?()=>toggle(true):undefined}/>
        // 窄屏底部的行没有足够的弹出空间，用居中对话框保证输入和保存都可见。
        return <div className="inline-field">
            <span>{value}</span>
            {compactDetail?<>{trigger}
                {active&&<Modal title={label} open centered footer={null} onCancel={()=>toggle(false)} keyboard={!saving} closable={!saving}>
                    {editor}
                </Modal>}
            </>:<Popover trigger="click" title={label} destroyOnHidden open={!!active} fresh onOpenChange={toggle} content={editor}>
                {trigger}
            </Popover>}
        </div>
    }
    const columns: ProColumns<Row>[] = grid.map(f => ({
        title: f.label, dataIndex: f.name, ...sizing(f.name,f.label), sorter: !tree&&f.sortable, search: f.filterable, ellipsis: !tree, hideInTable:tree&&f.name===tree.parent,
        defaultSortOrder: f.sortable && initial.sort === f.name ? 'ascend' : f.sortable && initial.sort === `-${f.name}` ? 'descend' : undefined,
        ...(f.options && {valueType:'select' as const,fieldProps:{options:filterChoices(f)?.map(([value,label]) => ({value,label}))}}),
        render: (_, row) => cell(f, row),
    }))
    for(const item of schema.selects??[])if(item.thumbnail) {
        columns.push({title:item.label,dataIndex:item.name,width:104,search:false,
            render:(_,row)=>{
                const id=row[item.name]
                return typeof id==='number'?<span onDoubleClick={e=>e.stopPropagation()}>
                    {attachment(api,item,{id,label:item.label})}
                </span>:'—'
            }})
    }
    const searchLabel=schema.search_columns?.map(key=>field(key).label).join(' / ') || rowText.records
    if(schema.searchable)columns.unshift({title:searchLabel,dataIndex:'searchTerm',hideInTable:true,fieldProps:{allowClear:true}})
    for(const key of individualKeys(schema)){
        columns.push({title:field(key.slice(6,-1)).label,dataIndex:key,hideInTable:true,fieldProps:{allowClear:true},
            formItemProps:{rules:[{validator:async(_,value)=>{
                if(value&&new TextEncoder().encode(value.trim()).length>512)throw new Error('> 512 B')
            }}]}})
    }
    if(individualKeys(schema).length)columns.push({
        title:columnMatch,dataIndex:'match-mode',hideInTable:true,valueType:'select',
        fieldProps:{placeholder:matchAll,allowClear:true,options:[{label:matchAll,value:'all'},{label:matchAny,value:'any'}]},
    })
    for(const item of schema.selects??[])if(item.filterable) {
        columns.push({title:item.label,dataIndex:'related['+item.name+']',hideInTable:true,
            formItemRender:()=> <RelationFilter field={item} resource={resource} request={request}/>})
    }
    for(const name of schema.range_filters??[]) {
        const label=field(name).label
        const calendar=field(name).kind==='date'
        const min='min['+name+']', max='max['+name+']'
        for(const key of [min,max])columns.push({
            title:label+(key===min?' ≥':' ≤'),dataIndex:key,hideInTable:true,
            fieldProps:calendar?{type:'date',allowClear:true}:{allowClear:true,maxLength:20},
            formItemProps:{dependencies:[key===max?min:max],rules:[({getFieldValue})=>({
                async validator(_, value) {
                    if(!value)return
                    if(!validBound(value,calendar))throw new Error(label+' · '+(calendar?'YYYY-MM-DD':'−9223372036854775808 … 9223372036854775807'))
                    const low=getFieldValue(min), high=getFieldValue(max)
                    if(low && high && validBound(low,calendar)&&validBound(high,calendar)&&reversed(low,high,calendar))
                        throw new Error(label+' · '+low+' > '+high)
                }
            })]}
        })
    }
    const viewRecord = (row: Row) => <Button type="link" id={viewPrefix+'-'+row.id} title={rowText.view+' #'+row.id}
        onClick={event => open('view', row, event.currentTarget)}>{rowText.view}</Button>
    if (compactDetail && can('view')) {
        columns.unshift({
            key: 'record-view', title: rowText.view, search: false, hideInSetting: true,
            render: (_, row) => viewRecord(row),
        })
    }
    const detailActions = panel?.mode==='view'&&panel.row ? recordActions(panel.row) : []
    columns.push({ title: rowText.actions, valueType: 'option', fixed: tree||compactDetail?undefined:'end', render: (_, row) => trashed?<Space wrap className="record-actions" size={[6,0]}>
        {can('restore_deleted')&&<Button type="link" disabled={saving} onClick={()=>mutate(resource+'/'+row.id+'/restore','POST',versions([row]))}>{trashText.restore}</Button>}
        {can('force_delete')&&<Popconfirm title={trashText.purge+' · #'+row.id} description={trashText.warning}
            okText={trashText.purge} okButtonProps={{danger:true}} onConfirm={()=>mutate(resource+'/'+row.id+'/force','DELETE',versions([row]))}>
            <Button type="link" danger disabled={saving}>{trashText.purge}</Button>
        </Popconfirm>}
    </Space>:<Space wrap className="record-actions" size={[6,0]}>
        {tree&&schema.reorder&&can('update')&&<Button type="link" disabled={saving} onClick={()=>{
            const items=categories.filter(item=>item[tree.parent]===row[tree.parent])
            if(items.length>100){message.error(reorder+' · '+items.length+' / 100');return}
            setSiblings(items)
        }}>{reorder}</Button>}
        {tree&&can('create')&&<Button type="link" onClick={()=>setPanel({mode:'create',parent:row.id})}>{treeText.addChild}</Button>}
        {!compactDetail && can('view') && viewRecord(row)}
        {can('update') && can('view') && <Button type="link" onClick={() => open('edit', row)}>{rowText.edit}</Button>}
        {recordActions(row)}
        {can('delete') && <Popconfirm title={schema.soft_deletes?trashText.discard+' · #'+row.id:rowText.deletePrompt} onConfirm={() => mutate(`${resource}/${row.id}`, 'DELETE',schema.version_column?versions([row]):undefined)}>
            <Button type="link" danger>{schema.soft_deletes?trashText.discard:rowText.remove}</Button>
        </Popconfirm>}
    </Space> })
    return <>
        {!trashed&&slot('header')}
        {schema.import_history&&showImports&&<ImportHistory key={resource} resource={resource} request={request}
            canRetry={!!schema.queued_import} status={batchStatus}
            close={()=>{setShowImports(false);void table.current?.reload()}}/>}
        {batch&&<Alert className="batch-receipt" showIcon type={batchError?'warning':batch.status==='pending'?'info':batch.status==='completed'?'success':'error'}
            title={batchError||batchStatus[batch.status]} description={<code>{batch.id}</code>}
            closable={batch.status!=='pending'||!!batchError} onClose={()=>setBatch(undefined)}
            action={batchError&&<Button onClick={()=>{setBatchError('');checkAgain(n=>n+1)}}>{text.retry}</Button>}/>}
        <ProTable<Row> size={density} onSizeChange={setDensity} headerTitle={trashed?trashText.trash:undefined} className="resource-grid" aria-label={title} rowKey="id" actionRef={table} columns={columns} scroll={{ x: 'max-content' }}
            components={{header:{cell:ResourceHeader}}}
            rowSelection={bulk.length ? {selectedRowKeys:selection,preserveSelectedRowKeys:true,onChange:selectRows,
                getCheckboxProps:row=>({disabled:saving||(!selection.includes(row.id)&&!bulk.some(a=>applicable(a,row)))||(selection.length>=selectionLimit&&!selection.includes(row.id))})} : false}
            onChange={(...change)=>{if(change[3].action!=='paginate')setSelection([])}}
            onRow={row=>({onDoubleClick: event => {
                const target = event.target
                if (!can('view') || !(target instanceof Element) || !event.currentTarget.contains(target)) return
                if (target.closest('button,input,a,label,textarea,select,[role=button],[role=switch],[contenteditable=true]')) return
                void open('view', row)
            }})}
            columnsState={{persistenceKey:`admin.columns.${adminHome}.${user}.${resource}`,persistenceType:"localStorage"}}
            pagination={tree?false:{defaultCurrent:initial.page,defaultPageSize:initial.size,showSizeChanger:true}}
            expandable={tree?{expandedRowKeys:expanded,onExpandedRowsChange:keys=>setExpanded([...keys])}:can('view')?{
                expandedRowKeys:expanded,
                onExpand:(open,row)=>setExpanded(open?[row.id]:[]),
                expandedRowRender:row=>expanded.includes(row.id)?<RowPreview key={row.id} path={resource+'/'+row.id} render={details}/>:null,
            }:undefined}
            search={schema.searchable||relationKeys(schema).length>0||!!schema.range_filters?.length||grid.some(f=>f.filterable)?{
                labelWidth:'auto',defaultCollapsed:false,
                // 使用当前语言的按钮文字。加载图标离场时可能仍留在无障碍树中。
                optionRender:(_,__,buttons)=>buttons.map(button=>
                    React.isValidElement<ButtonProps>(button)&&typeof button.props.children==='string'
                        ?React.cloneElement(button,{'aria-label':button.props.children,'aria-busy':!!button.props.loading})
                        :button),
            }:false}
            form={{ignoreRules:false,initialValues:{...initial.filters,searchTerm:initial.keyword}}}
            onReset={()=>{if(initial.keyword||Object.keys(initial.filters).length)location.replace(trashed?listUrl():pageUrl(resource))}}
            options={{fullScreen:true,density:true,setting:true,reload:()=>{
                // 字典标签和禁用状态来自字段定义，单独重读列表无法更新它们。
                if(schema.fields.some(f=>f.dictionary))refreshSchema()
                void table.current?.reload()
            }}}
            toolBarRender={()=>[
                !trashed&&slot('toolbar'),
                (schema.searchable||!!schema.range_filters?.length||grid.some(f=>f.filterable||f.sortable))&&
                    <SavedFilters key="filters" scope={[adminHome,user,resource,trashed].join('.')} query={exportQuery} destination={savedUrl}/>,
                trashAccess&&<Button key="trash" disabled={saving} onClick={switchList}>{trashed?rowText.records:trashText.trash}</Button>,
                can('create') && <Button icon={<PlusOutlined aria-hidden/>} key="create" type="primary" onClick={()=>open('create')}>{rowText.create}</Button>,
                bulk.length>0&&<Dropdown key="batch" disabled={saving||!selection.length} trigger={['click']} menu={{items:bulk.flatMap(a=>a.queued?[a,{...a,name:a.name+'/batches',label:background+' · '+a.label}]:[a]).map(action=>({
                    key:action.name,label:action.label,danger:action.name==='delete',icon:action.icon&&<span aria-hidden="true"><Icon name={action.icon}/></span>,disabled:(batch?.status==='pending'&&action.name.endsWith('/batches'))||!selectedRows.every(row=>applicable(action,row)),onClick:()=>action.fields?.length
                        ?setCommand({action,path:`${resource}/bulk/${action.name}`,ids:selection,rows:selectedRows})
                        :modal.confirm({title:`${rowText.confirm} · ${action.label} (${selection.length})`,
                    okButtonProps:{danger:action.name==='delete'},autoFocusButton:action.name==='delete'?'cancel':'ok',
                    content:<>{action.confirmation&&<p>{action.confirmation}</p>}{rowText.rollback}</>,onOk:()=>mutate(`${resource}/bulk/${action.name}`,'POST',{ids:selection,...versions(selectedRows)})}),
                }))}}><Button>{rowText.bulk}{selection.length>0&&(' · '+selection.length+' / '+selectionLimit)}<DownOutlined aria-hidden/></Button></Dropdown>,
                can('export') && <Space.Compact key="export">
                    <Button icon={<DownloadOutlined aria-hidden/>} disabled={saving || exportQuery === undefined} onClick={()=>exportSheet('xlsx')}>{sheetText.download}</Button>
                    <Button aria-label={sheetText.csv} title={sheetText.csv} disabled={saving || exportQuery === undefined} onClick={()=>exportSheet('csv')}>CSV</Button>
                </Space.Compact>,
                !trashed&&schema.queued_export&&<Space.Compact key="background">
                    {(['xlsx','csv'] as const).map(fmt=><Button key={fmt} disabled={saving||exportQuery===undefined} onClick={()=>exportSheet(fmt,true)}>{transferText.queue} {fmt.toUpperCase()}</Button>)}
                </Space.Compact>,
                !trashed&&schema.import_history&&<Button key="imports" onClick={()=>setShowImports(true)}>{transferText.history}</Button>,
                can('import') && <input hidden key="sheet" ref={importPicker} type="file" accept=".xlsx,.csv" onChange={e => {
                    const file = e.target.files?.[0]
                    e.target.value = ''
                    if(file)void previewSheet(file)
                }}/>,
                can('import') && <Button icon={<UploadOutlined aria-hidden/>} key="import" disabled={saving} onClick={() => modal.info({title:sheetText.formats,
                    content:<>XLSX / CSV (UTF-8)<br/>{sheetText.headers}<div dir="ltr">{schema.writable.join(', ')}</div>{sheetText.size}
                        <div><Space wrap>{(['xlsx','csv'] as const).map(format=><Button key={format} onClick={()=>downloadSheet(
                            `${resource}/import/template?format=${format}`,`${resource}-template`
                        ).catch(error=>message.error(error.message))}>{sheetText.template} {format.toUpperCase()}</Button>)}</Space></div></>,
                    okText:sheetText.choose,onOk:() => importPicker.current?.click()})}>{sheetText.formats}</Button>,
            ]}
            request={async ({ current, pageSize, searchTerm, ...filters }, sort) => {
                const serial = ++sequence.current
                if(!tree)setExpanded(current=>current.length?[]:current)
                const query = new URLSearchParams({ page: String(current ?? 1), per_page: String(pageSize ?? 20) })
                if (searchTerm) query.set('search', String(searchTerm))
                for(const key of individualKeys(schema)) {
                    const term=String(filters[key]??'').trim()
                    if(term)query.set(key,term)
                }
                if(filters['match-mode']==='any'&&individualKeys(schema).some(key=>query.has(key)))query.set('match_mode','any')
                for(const key of relationKeys(schema))if(filters[key])query.set(key,String(filters[key]))
                for(const key of rangeKeys(schema))if(filters[key])query.set(key,String(filters[key]))
                for (const f of grid) if (f.filterable && filters[f.name] != null && filters[f.name] !== '') query.set(`filter[${f.name}]`, String(filters[f.name]))
                for (const [key, order] of Object.entries(sort)) if (order) query.set('sort', (order === 'descend' ? '-' : '') + key)
                const subset = new URLSearchParams(query)
                subset.delete('page')
                subset.delete('per_page')
                subset.sort()
                if(selectionQuery.current!==subset.toString()){
                    selectionQuery.current=subset.toString()
                    setSelection([])
                }
                setExportQuery(undefined)
                if(tree){
                    const params=new URLSearchParams({tree:'1'})
                    for(const key of relationKeys(schema))if(filters[key])params.set(key,String(filters[key]))
                    const {data,matched_ids}=await request<Row[]>(`${resource}?${params}`)
                    if(serial===sequence.current){
                        setExportQuery(subset.toString())
                        setCategories(data)
                        setExpanded(data.map(row=>row.id))
                        const url=listUrl()
                        query.forEach((value,key)=>{if(key!=='page'&&key!=='per_page')url.searchParams.set(key,value)})
                        history.replaceState({...history.state,adminGrid:resource},'',url)
                    }
                    return {data:treeRows(data,tree,String(searchTerm??'').trim(),query,matched_ids),success:true}
                }
                const result = await request<Row[]>(resource+(trashed?'/trash':'')+'?'+query)
                if (serial === sequence.current) {
                    if(!result.data.length && result.meta && table.current?.setPageInfo) {
                        const last=Math.max(1,Math.ceil(result.meta.total/(pageSize??20)))
                        if((current??1)>last) {
                            table.current.setPageInfo({current:last,total:result.meta.total})
                            return {data:[],success:false}
                        }
                    }
                    const url = listUrl()
                    query.forEach((value,key) => url.searchParams.set(key,value))
                    history.replaceState({...history.state,adminGrid:resource},'',url)
                    query.delete('page')
                    query.delete('per_page')
                    setExportQuery(query.toString())
                }
                return { data: result.data, total: result.meta?.total, success: true }
            }} onRequestError={error => message.error(error.message)} />
        {actionDrawer}
        {tree&&siblings&&<Modal open destroyOnHidden title={reorder} confirmLoading={saving}
            onCancel={()=>{if(!saving)setSiblings(undefined)}} okButtonProps={{disabled:siblings.length<2}}
            onOk={()=>mutate(resource+'/reorder','POST',{parent:siblings[0][tree.parent],ids:siblings.map(row=>row.id),...versions(siblings)})}>
            <div style={{maxHeight:'60vh',overflow:'auto'}} data-sort="siblings">
                <SortableRows rows={siblings.map(row=>({key:row.id}))} move={moveSibling} busy={saving}>
                    {siblings.map((row,index)=><ChildRow key={row.id} label={String(row[tree.label])} id={row.id}
                        count={siblings.length} index={index} busy={saving} move={moveSibling}/>)}
                </SortableRows>
            </div>
        </Modal>}
        <Drawer open={!!panel} size={schema.children?.length?'large':undefined} destroyOnHidden onClose={() => {
            if(saving)return
            const discard=()=>{opening.current++;markEdited(false);showRecord();setPanel(undefined)}
            if(dirty.current)modal.confirm({title:discardMessage,onOk:discard})
            else discard()
        }}
            afterOpenChange={visible => {
                if (visible) return
                const trigger = detailTrigger.current
                detailTrigger.current = undefined
                // 跨断点后原按钮已经卸载，抽屉默认的焦点恢复找不到新位置。
                if (trigger && !trigger.isConnected) document.getElementById(trigger.id)?.focus()
            }}
            footer={detailActions.length ? <Space wrap>{detailActions}</Space> : null}
            title={panel && rowText[panel.mode]}>
            {panel?.mode === 'view' ? <>{details(panel.row,panel.related)}{slot('detail')}
                {!!panel.blocks?.length&&<section data-slot="record" className="resource-slot">
                    <WidgetBoundary label={title}><PageContent blocks={panel.blocks}/></WidgetBoundary>
                    {panel.next_block_cursor&&<Button aria-label={editorText.loadMore} loading={loadingBlocks} onClick={moreBlocks}>{editorText.loadMore}</Button>}
                </section>}
                {!!panel.history?.length&&<section data-slot="history" className="resource-slot" aria-label={sections.audit}>
                    <Typography.Title level={5}>{sections.audit}</Typography.Title>
                    <Timeline items={panel.history.map(row=>({key:row.id,content:
                        <div style={{overflowWrap:'anywhere'}}>
                            <strong>{eventTitle(row.event.split('.').at(-1)!,[])} {row.action}</strong> <Tag>{row.status}</Tag>
                            <div>{new Date(row.created_at).toLocaleString(language)} · {moduleText.actor} {row.actor??moduleText.anonymous}</div>
                        </div>}))}/>
                </section>}</> :
                fields}
        </Drawer>
    </>
}

function SignOut() {
    const { message } = App.useApp()
    return <Button onClick={async () => {
        try { await request('logout', 'POST', {}); location.reload() }
        catch (error) { message.error((error as Error).message) }
    }}>{text.signOut}</Button>
}

type Account = { id: number; avatar_id?:number; name: string; email: string; roles: string[]; editable: boolean; username?:string|null; phone?:string|null; email_verified?:boolean; profile_url?:string; verification_url?:string }
const avatarUrl=(user?:{id:number;avatar_id?:number})=>user?.avatar_id?`${api}/avatars/${user.id}/${user.avatar_id}`:undefined
const [avatarTitle,avatarRemove,avatarNote,avatarConflict]=language==='zh-Hans'?
    ['更换头像','移除头像','请选择自己上传的图片。头像仅供本人和后台用户管理员查看。','头像已更改，请重新选择。']:language==='zh-Hant'?
    ['更換頭像','移除頭像','請選擇自己上傳的圖片。頭像僅供本人與後台使用者管理員檢視。','頭像已變更，請重新選擇。']:
    ['Change avatar','Remove avatar','Choose your own image. Only you and user managers can view this avatar.','The avatar changed. Please select again.']

function AvatarEditor({account,abilities,refresh}:{account:Account;abilities:string[];refresh:()=>void}){
    const {message}=App.useApp()
    const [selected,select]=useState<number>()
    const [busy,setBusy]=useState(false)
    const [crop,setCrop]=useState(false)
    const policy=useUploadPolicy(!!selected&&abilities.includes('admin.media.upload'),true)
    async function save(media_id:number|null){
        if(busy)return
        setBusy(true)
        try{
            await request('me/avatar','PUT',{original:account.avatar_id??null,media_id})
            message.success(rowText.success);select(undefined);refresh()
        }catch(e){
            if(e instanceof RequestError&&e.status===409){message.warning(avatarConflict);select(undefined);refresh()}
            else message.error((e as Error).message)
        }finally{setBusy(false)}
    }
    return <div className="avatar-editor" style={{marginBottom:16}}>
        <Space wrap>
            {abilities.includes('admin.media.view')&&<PublicImage avatar={account.id} editable={!busy} abilities={abilities} onChange={v=>select(Number(v.slice(6)))}/>}
            {account.avatar_id&&<Popconfirm title={avatarRemove} onConfirm={()=>save(null)}><Button disabled={busy}>{avatarRemove}</Button></Popconfirm>}
        </Space>
        {selected&&<div style={{marginTop:12}}><Space wrap>
            <Avatar size={72} src={`${api}/media/${selected}/thumbnail`}/>
            {abilities.includes('admin.media.upload')&&policy.accept?.includes('.png')&&<Button disabled={busy} onClick={()=>setCrop(true)}>{cropLabel}</Button>}
            <Button type="primary" loading={busy} onClick={()=>save(selected)}>{rowText.save}</Button>
        </Space></div>}
        {selected&&crop&&<MediaCrop file={{id:selected,name:avatarTitle}} close={id=>{setCrop(false);if(id)select(id)}}/>}
    </div>
}

function Profile({refresh,metadata}:{refresh:()=>void;metadata:PermissionLabels}) {
    const { message } = App.useApp()
    const [account, setAccount] = useState<Account>()
    const [abilities, setAbilities] = useState<string[]>([])
    const [busy, setBusy] = useState(false)
    const [form] = Form.useForm()
    async function open() {
        setBusy(true)
        try {
            const [profile, me] = await Promise.all([request<Account>('me/profile'), request<{abilities:string[]}>('me')])
            setAbilities(me.data.abilities)
            setAccount(profile.data)
        } catch (e) { message.error((e as Error).message) }
        finally { setBusy(false) }
    }
    async function save({name}: {name: string}) {
        setBusy(true)
        try {
            await request('me/profile', 'PATCH', {name})
            await open()
            refresh()
            message.success(rowText.success)
        } catch (e) {
            if (e instanceof RequestError && e.fields?.name) form.setFields([{name:'name', errors:e.fields.name}])
            else message.error((e as Error).message)
        } finally { setBusy(false) }
    }
    useEffect(()=>{open()},[])
    const content=account ? <>

                <div className="account-header"><Avatar size={52} src={avatarUrl(account)}>{account.name[0]}</Avatar><div><strong>{account.name}</strong><small>{account.email}</small></div></div>
                {account.editable&&<AvatarEditor account={account} abilities={abilities} refresh={()=>{void open();refresh()}}/>}
                <Descriptions column={1} items={[
                    {key:'id' , label:'ID', children:account.id},
                    {key:'email', label:text.email, children:<Space wrap>{account.email}
                        {account.email_verified&&<CheckCircleOutlined aria-label={text.verify}/>}
                        {account.verification_url&&<a href={account.verification_url}>{text.verify}</a>}
                    </Space>},
                    ...(['username','phone'] as const).filter(key=>key in account).map(key=>({key,label:loginLabel([key]),children:account[key]||'—'})),
                    {key:'roles', label:directoryLabels.role, children:new Intl.ListFormat(language).format(account.roles) || '—'},
                    {key:'abilities', label:directoryLabels.permissions, children:<Grants keys={abilities} metadata={metadata}/>},
                ]}/>
                {account.editable ? <Form form={form} layout="vertical" clearOnDestroy initialValues={{name:account.name}} onFinish={save}>
                    <Form.Item label={directoryLabels.name} name="name" rules={[{required:true,whitespace:true}]}><Input maxLength={100}/></Form.Item>
                    <Button type="primary" htmlType="submit" loading={busy}>{rowText.save}</Button>
                </Form> : <Alert type="info" title={account.name} description={account.profile_url?<a href={account.profile_url}>{notice.profileSettings}</a>:notice.profileSettings}/>}
            </> : null
    return <Card loading={busy&&!account} title={accountText.personalInfo}>{content??<Button onClick={open}>{text.retry}</Button>}</Card>
}

const logoutOthers:Record<typeof language,string>={
    'zh-Hans':'退出其他设备','zh-Hant':'登出其他裝置',en:'Sign out other devices',ja:'他の端末からログアウト',ko:'다른 기기에서 로그아웃',
    fr:'Déconnecter les autres appareils',de:'Andere Geräte abmelden',es:'Cerrar sesión en otros dispositivos',pt:'Sair de outros dispositivos',
    it:'Disconnetti gli altri dispositivi',ru:'Выйти на других устройствах',ar:'تسجيل الخروج من الأجهزة الأخرى',hi:'अन्य डिवाइस से साइन आउट करें',
    id:'Keluar dari perangkat lain',vi:'Đăng xuất khỏi thiết bị khác',th:'ออกจากระบบในอุปกรณ์อื่น',tr:'Diğer cihazlardan çıkış yap',nl:'Andere apparaten afmelden',
}

type DeviceMember={id:number;name:string}
const [revokeOne,revokeListed,teamLimit,teamEmpty,teamConfirm,changedDevices]=language==='zh-Hans'?
    ['强退此设备','批量强退','仅数据库会话支持查看成员设备。','没有有效登录设备','请输入你自己的密码。操作会结束所选设备上的网站会话。','部分设备状态已变化，请核对列表。']:language==='zh-Hant'?
    ['強制登出此裝置','批次強制登出','僅資料庫工作階段支援檢視成員裝置。','沒有有效登入裝置','請輸入你自己的密碼。操作會結束所選裝置上的網站工作階段。','部分裝置狀態已變更，請核對清單。']:
    ['Revoke this session','Revoke listed sessions','Member devices require database sessions.','No active sessions','Enter your own password. This ends the website sessions on the selected devices.','Some sessions changed. Review the updated list.']
const devicePath=(member?:DeviceMember)=>member?`roles/members/${member.id}/devices`:'me/devices'
function OtherSessions({refresh,device,member,devices}:{refresh?:()=>void;device?:string;member?:DeviceMember;devices?:string[]}){
    const {message}=App.useApp()
    const title=member?(device?revokeOne:`${revokeListed} (${devices?.length})`):device?(language==='zh-Hans'?'退出此设备':language==='zh-Hant'?'登出此裝置':'Sign out this device'):logoutOthers[language]
    return <ModalForm<{current_password:string}> title={member?`${title} · ${member.name} #${member.id}`:title} width={440}
        trigger={<Button icon={<LogoutOutlined/>}>{title}</Button>}
        modalProps={{destroyOnHidden:true,okText:title}}
        onFinish={async values=>{
            try{
                if(member){
                    const {data}=await request<{revoked:number;changed:number}>(devicePath(member),'DELETE',{...values,devices:device?[device]:devices})
                    refresh?.()
                    if(data.changed)message.warning(changedDevices)
                    else message.success(`${rowText.success} (${data.revoked})`)
                    return true
                }else if(device)await request('me/devices','DELETE',{...values,device})
                else await request('me/other-sessions','DELETE',values)
                refresh?.()
                message.success(rowText.success)
                return true
            }catch(e){
                if((member||device)&&e instanceof RequestError&&e.status===404){
                    message.warning(language==='zh-Hans'?'设备状态已变化，请重新核对。':language==='zh-Hant'?'裝置狀態已變更，請重新確認。':'The device changed. Review the updated list.')
                    refresh?.();return true
                }
                message.error((e as Error).message);return false
            }
        }}>
        {member&&<Alert showIcon type="warning" title={teamConfirm} style={{marginBottom:16}}/>}
        <ProFormText.Password name="current_password" label={accountText.currentPassword}
            fieldProps={{autoComplete:'current-password'}} rules={[{required:true}]}/>
    </ModalForm>
}

type Devices={listed:boolean;items:{current:boolean;agent:string|null;ip:string|null;last_activity:number|null;device?:string}[]}
function DeviceList({member}:{member?:DeviceMember}){
    const [data,setData]=useState<Devices>()
    const [error,setError]=useState('')
    const [version,setVersion]=useState(0)
    const refresh=()=>setVersion(v=>v+1)
    const [current,last,limited]=language==='zh-Hans'?['当前设备','最近活动','当前会话驱动仅能显示本机，仍可退出其他设备。']:language==='zh-Hant'?['目前裝置','最近活動','目前工作階段驅動程式僅能顯示本機，仍可登出其他裝置。']:['This device','Last active','This session driver only lists this device. You can still sign out other devices.']
    useEffect(()=>{
        let active=true
        setError('');setData(undefined)
        request<Devices>(devicePath(member)).then(r=>{if(active)setData(r.data)}).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[version,member?.id])
    const [minutes,setMinutes]=useState(0)
    const [activeLabel,allTime,minutesLabel,tooMany]=language==='zh-Hans'?
        ['最近活跃','所有有效会话','分钟内','每次最多处理前 100 台可撤销设备。请刷新后继续。']:language==='zh-Hant'?
        ['最近活動','所有有效工作階段','分鐘內','每次最多處理前 100 台可撤銷裝置。請重新整理後繼續。']:
        ['Recent activity','All active sessions','min','Only the first 100 eligible sessions can be revoked at once. Refresh to continue.']
    const cutoff=Math.floor(Date.now()/1000)-minutes*60
    const items=(data?.items??[]).filter(item=>!member||!minutes||(item.last_activity??0)>=cutoff)
    const eligible=items.flatMap(i=>i.device?[i.device]:[])
    const handles=eligible.slice(0,100)
    return <div className={member?'team-devices':'my-devices'}>
        <Space wrap style={{marginBottom:16}}><Button loading={!data&&!error} onClick={refresh}>{text.refresh}</Button>
            {member&&data?.listed&&<Select aria-label={activeLabel} value={minutes} onChange={setMinutes} style={{width:180}}
                options={[0,5,15,60].map(value=>({value,label:value?value+' '+minutesLabel:allTime}))}/>}
            {member?handles.length>1&&<OtherSessions member={member} devices={handles} refresh={refresh}/>:<OtherSessions refresh={refresh}/>}
        </Space>
        {error&&<Alert type="error" title={error}/>}
        {data&&!data.listed&&<Alert type="info" showIcon title={member?teamLimit:limited}/>}
        {member&&eligible.length>handles.length&&<Alert type="warning" title={tooMany}/>}
        {member&&data?.listed&&!items.length&&<Alert type="info" title={teamEmpty}/>}
        {items.map((item,index)=><Card key={item.device??index} size="small" style={{marginTop:12,overflowWrap:'anywhere'}}>
            <Space wrap>{item.current?<Tag color="green">{current}</Tag>:<span>{last}: {item.last_activity?new Date(item.last_activity*1000).toLocaleString(language):'—'}</span>}<bdi>{item.ip??'—'}</bdi></Space>
            <div><bdi>{item.agent??'—'}</bdi></div>
            {!item.current&&item.device&&<OtherSessions member={member} device={item.device} refresh={refresh}/>}
        </Card>)}
    </div>
}

const [keyLogin,keyRegister,keyName,keyError]=language==='zh-Hans'?['使用通行密钥登录','添加通行密钥','通行密钥名称','通行密钥操作未完成，请重试。']:language==='zh-Hant'?['使用通行密鑰登入','新增通行密鑰','通行密鑰名稱','通行密鑰操作未完成，請重試。']:['Sign in with a passkey','Add a passkey','Passkey name','Passkey operation did not finish. Try again.']
async function passkeys(){
    const {Passkeys}=await import('../../../../vendor/openrust-fortify/stubs/starter/passkeys.js')
    Passkeys.configure({fetch:{headers:{'X-CSRF-TOKEN':csrf,'X-OpenRust-Admin':'1'}}})
    return Passkeys
}
function RegisterPasskey({routes}:{routes:KeyRoutes&{confirm:string}}){
    const [form]=Form.useForm()
    const [busy,setBusy]=useState(false)
    const [error,setError]=useState('')
    const {message}=App.useApp()
    async function register({password,name}:{password:string;name:string}){
        setBusy(true);setError('')
        try{
            await request(routes.confirm,'POST',{password})
            const key=await (await passkeys()).register({name:name.trim(),routes})
            message.success(`${rowText.success} · ${key.name}`);form.resetFields()
        }catch(e){setError(e instanceof RequestError?e.message:keyError)}finally{form.resetFields(['password']);setBusy(false)}
    }
    return <Form className="register-passkey" form={form} layout="vertical" style={{maxWidth:480,marginTop:28}} onFinish={register} disabled={busy}>
        <Typography.Title level={5}>{keyRegister}</Typography.Title>
        {error&&<Alert type="error" title={error}/>}
        <Form.Item label={keyName} name="name" rules={[{required:true,whitespace:true}]}><Input maxLength={80}/></Form.Item>
        <Form.Item label={accountText.currentPassword} name="password" rules={[{required:true}]}><Input.Password autoComplete="current-password"/></Form.Item>
        <Button htmlType="submit" loading={busy}>{keyRegister}</Button>
    </Form>
}
function ChangePassword({path,policy,register}:{path:string;policy:PasswordPolicy;register?:HostMethods['register']}) {
    const [form]=Form.useForm()
    const [busy,setBusy]=useState(false)
    const [error,setError]=useState('')
    const {message}=App.useApp()
    const direct=path==='me/password'
    async function submit(values:Record<string,string>){
        setBusy(true);setError('')
        try{
            await request(path,'PUT',values)
            form.resetFields()
            if(direct){
                await message.success(`${rowText.success} · ${text.signIn}`,1)
                location.replace(pageUrl(''))
            }else message.success(rowText.success)
        }catch(e){
            if(e instanceof RequestError&&e.fields)form.setFields(Object.entries(e.fields).map(([name,errors])=>({name,errors})))
            else setError((e as Error).message)
        }finally{setBusy(false)}
    }
    return <Card title={accountText.changePassword}>
        <Form form={form} layout="vertical" style={{maxWidth:480}} onFinish={submit} disabled={busy}>
            {error&&<Alert type="error" title={error} style={{marginBottom:16}}/>}
            <Form.Item name="current_password" label={accountText.currentPassword} rules={[{required:true}]}>
                <Input.Password autoComplete="current-password"/>
            </Form.Item>
            <Form.Item name="password" label={accountText.newPassword} rules={[{required:true},...(direct?[{min:policy.password_min}]:[])]}
                extra={direct?`${passwordHint(policy)} · ${language==='zh-Hans'?'保存后请重新登录。':language==='zh-Hant'?'儲存後請重新登入。':'Sign in again after saving.'}`:undefined}>
                <Input.Password autoComplete="new-password"/>
            </Form.Item>
            <Form.Item name="password_confirmation" label={accountText.confirmPassword} rules={[{required:true}]}>
                <Input.Password autoComplete="new-password"/>
            </Form.Item>
            <Button type="primary" htmlType="submit" loading={busy}>{rowText.save}</Button>
        </Form>
        {direct&&<div style={{marginTop:24}}><OtherSessions/></div>}
        {register&&window.isSecureContext&&!!window.PublicKeyCredential&&<RegisterPasskey routes={register}/>}
    </Card>
}

function AccountMenu({user,passwordPath,items,showProfile}:{showProfile:boolean;user?:Account;passwordPath?:string;items:MenuItem[]}) {
    const {message}=App.useApp()
    return <Dropdown classNames={{root:'account-menu'}} trigger={['click']} menu={{items:[
        showProfile?{key:'profile',icon:<UserOutlined/>,label:<a href={pageUrl('@profile')}>{accountText.personalInfo}</a>}:null,
        passwordPath?{key:'password',icon:<LockOutlined/>,label:<a href={pageUrl('@password')}>{accountText.changePassword}</a>}:null,
        ...items.map(item=>({key:`personal:${item.resource}`,icon:item.resource==='@devices'?<DesktopOutlined/>:<Icon name={item.options?.icon??item.resource}/>,label:<a href={item.href??pageUrl(item.resource)} target={item.href?"_blank":undefined} rel={item.href?"noopener noreferrer":undefined}>{item.label}</a>})),
        {key:'preferences',icon:<SettingOutlined/>,label:<a href={pageUrl('@preferences')}>{nav.preferences}</a>},
        {type:'divider'},
        {key:'logout',icon:<LogoutOutlined/>,label:text.signOut,danger:true,onClick:async()=>{
            try {await request('logout','POST',{}); location.reload()} catch(e){message.error((e as Error).message)}
        }},
    ]}}><Button className="personal" type="text" aria-label={text.profile}>
        <Avatar size={30} src={avatarUrl(user)}>{user?.name.slice(0,1)??<UserOutlined/>}</Avatar><span className="personal-name" title={user?.name}>{user?.name??text.profile}</span><DownOutlined/>
    </Button></Dropdown>
}

const [passwordMethod,smsMethod,emailMethod,sendCode,codeHint,codePrompt]=language==='zh-Hans'?
    ['密码登录','短信登录','邮件登录','获取验证码','如账号符合条件，验证码将发送至绑定的联系方式。','请输入六位验证码']:language==='zh-Hant'?
    ['密碼登入','簡訊登入','郵件登入','取得驗證碼','若帳號符合條件，驗證碼將傳送至綁定的聯絡方式。','請輸入六位驗證碼']:
    ['Password','SMS code','Email code','Send code','If your account is eligible, a code will be sent to your registered address.','Enter the six-digit code']
const methodNames:Record<string,string>={password:passwordMethod,sms_code:smsMethod,email_code:emailMethod}
const [imageCode,imageHint,newImage,listenCode]=language==='zh-Hans'?
    ['图形验证码','请输入图片或语音中的五位数字','换一张','播放语音']:language==='zh-Hant'?
    ['圖形驗證碼','請輸入圖片或語音中的五位數字','換一張','播放語音']:
    ['Image code','Enter the five digits shown or spoken','New image','Play audio']
type CaptchaPrompt={id:string;image:string;audio:string}
function CaptchaField({disabled}:{disabled:boolean}){
    const form=Form.useFormInstance()
    const [round,renew]=useState(0)
    const [prompt,setPrompt]=useState<CaptchaPrompt>()
    const [failure,setFailure]=useState('')
    const audio=React.useRef<HTMLAudioElement>(null)
    useEffect(()=>{
        let active=true
        setPrompt(undefined);setFailure('')
        form.setFieldValue('captcha','')
        form.setFieldValue('captcha_id','')
        request<CaptchaPrompt>('login/captcha','POST',{}).then(({data})=>{
            if(!active)return
            form.setFieldValue('captcha_id',data.id)
            setPrompt(data)
        }).catch((e:Error)=>{if(active)setFailure(e.message)})
        return ()=>{active=false}
    },[form,round])
    return <div className="login-captcha">
        <Form.Item name="captcha_id" hidden preserve={false}><Input/></Form.Item>
        {failure&&<Alert type="error" title={failure}/>}
        {prompt&&<>
            <img width="196" height="68" alt={imageCode} src={prompt.image}/>
            <audio ref={audio} src={prompt.audio} preload="none"/>
        </>}
        <Space>
            <Button type="link" disabled={disabled||(!prompt&&!failure)} onClick={()=>renew(r=>r+1)}>{newImage}</Button>
            <Button type="link" disabled={!prompt} onClick={()=>audio.current?.play().catch(()=>setFailure(text.retry))}>{listenCode}</Button>
        </Space>
        <Form.Item name="captcha" preserve={false} label={imageCode} rules={[{required:true,pattern:/^[0-9]{5}$/,message:imageHint}]}>
            <Input autoComplete="off" inputMode="numeric" maxLength={5} placeholder={imageHint} disabled={!prompt||disabled}/>
        </Form.Item>
    </div>
}

function CodeFields({method,interval,captcha}:{method:string;interval:number;captcha:boolean}){
    const [round,renew]=useState(0)
    const [issued,setIssued]=useState(false)
    const form=Form.useFormInstance()
    const [wait,setWait]=useState(0)
    const [sending,setSending]=useState(false)
    const [error,setError]=useState('')
    useEffect(()=>{if(!wait)return;const timer=setTimeout(()=>setWait(wait-1),1000);return ()=>clearTimeout(timer)},[wait])
    async function send(){
        if(wait||sending)return
        setSending(true);setError('')
        try{
            if(captcha&&issued){setIssued(false);return}
            const input=await form.validateFields(captcha?['login','captcha_id','captcha']:['login'])
            try{await request('login/code','POST',{method,...input});setIssued(true);setWait(interval)}
            finally{renew(r=>r+1)}
        }catch(e){if(e instanceof Error)setError(e.message)}finally{setSending(false)}
    }
    const phone=method==='sms_code'
    return <>
        <Form.Item name="login" label={loginLabel([phone?'phone':'email'])} rules={[{required:true,type:phone?'string':'email',pattern:phone?/^\+[1-9]\d{6,14}$/:undefined}]}>
            <Input dir="auto" autoComplete={phone?'tel':'email'} inputMode={phone?'tel':'email'} placeholder={phone?'+8613800000000':undefined}/>
        </Form.Item>
        {captcha&&!issued&&<CaptchaField key={round} disabled={sending}/>}
        <Form.Item label={text.code} extra={error|| (wait?codeHint:undefined)} validateStatus={error?'error':undefined}>
            <Space.Compact block><Form.Item name="code" noStyle rules={[{required:true,pattern:/^\d{6}$/,message:codePrompt}]}><Input inputMode="numeric" autoComplete="one-time-code" maxLength={6}/></Form.Item>
            <Button loading={sending} disabled={!!wait} onClick={send}>{wait?`${wait}s`:sendCode}</Button></Space.Compact>
        </Form.Item>
    </>
}

function Admin({prefs}:{prefs:PreferencesState}) {
    const [session, setSession] = useState<Session>()
    const [attempt,retryCaptcha]=useState(0)
    const [challenge, setChallenge] = useState(false)
    const [choice,choose]=useState('password')
    const [recovery, setRecovery] = useState(false)
    const [busy, setBusy] = useState(false)
    const [error, setError] = useState('')
    async function refresh() {
        const { data } = await request<Session>('session')
        csrf = data.csrf_token
        setSession(data)
    }
    useEffect(() => { refresh().catch(e => setError(e.message)) }, [])
    useEffect(()=>{
        if(!session?.allowed)return
        const ended=()=>{
            setSession(undefined)
            setError(language==='zh-Hans'?'会话已结束，请重新登录。':language==='zh-Hant'?'工作階段已結束，請重新登入。':'Your session ended. Sign in again.')
            refresh().catch(e=>setError(e.message))
        }
        window.addEventListener('admin-session-ended',ended,{once:true})
        return ()=>window.removeEventListener('admin-session-ended',ended)
    },[session?.allowed])
    if (session?.allowed) return <Dashboard prefs={prefs} profileAvailable={session.profile_available} apiTokens={session.host_methods?.api_tokens} factors={session.host_methods?.two_factor} register={session.host_methods?.register} passwordPath={session.password_update} refreshSession={refresh}/>
    const keyRoutes=session?.host_methods?.passkey
    async function verifyKey(){
        if(!keyRoutes||busy)return
        setBusy(true);setError('')
        try{await (await passkeys()).verify({routes:keyRoutes});await refresh()}
        catch{setError(keyError)}finally{setBusy(false)}
    }
    const providerButtons=session?.host_methods?.providers?.map(p=>
        <Button block style={{marginTop:12}} key={p.url} href={p.url} disabled={busy}>{text.signIn} · {p.name}</Button>)
    const identifiers = session?.login_fields ?? ['email']
    const methods=session?.login?['password']:session?.login_methods??['password']
    const method=methods.includes(choice)?choice:methods[0]
    const field = identifiers.length === 1 ? identifiers[0] : 'login'
    async function login(values: Record<string, string>) {
        setBusy(true)
        setError('')
        try {
            const path = challenge ? session?.challenge : session?.login ?? 'login'
            if (!path) throw new Error(notice.factor)
            const result = await request<{ two_factor?: boolean }>(path, 'POST', challenge||method==='password'?values:{login:values.login,code:values.code,method})
            setChallenge(!!result.data?.two_factor)
        } catch (e) {
            if(session?.login_captcha)retryCaptcha(n=>n+1)
            const error = e as RequestError
            setError(Object.values(error.fields ?? {}).flat()[0] ?? error.message)
        }
        finally {
            try { await refresh() } catch (e) { setError((e as Error).message) }
            setBusy(false)
        }
    }
    if(!session)return error ? <Alert type="error" title={error} action={<Button onClick={()=>location.reload()}>{text.retry}</Button>}/> : <Spin fullscreen delay={250}/>
    return <main className="login">
        <div className="login-art" style={root.dataset.background?{backgroundImage:`linear-gradient(#07182b66,#07182b88),url(${JSON.stringify(root.dataset.background)})`,backgroundPosition:'center',backgroundSize:'cover'}:undefined}><div className="login-brand"><BrandMark/> {document.title}</div>
            {!root.dataset.background&&<svg viewBox="0 0 540 440" aria-hidden="true"><defs>
                <linearGradient id="pane" x1="0" x2="1" y1="0" y2="1"><stop stopColor="#58ffe2" stopOpacity=".72"/><stop offset="1" stopColor="#0f6d78" stopOpacity=".16"/></linearGradient>
                <g id="surface"><path d="M65 180 268 70 475 180 269 294Z" stroke="#91fff2" strokeWidth="1.5" fill="url(#pane)"/><path d="M65 180v14l204 114 206-114v-14L269 294Z" fill="#1eb9a8" opacity=".45"/></g></defs>
                <g fill="none" stroke="#59dfc7" strokeOpacity=".4" strokeDasharray="4 6"><path d="M65 180V304M268 70v128M475 180V304M269 294v124"/></g>
                <use href="#surface" y="110" opacity=".4"/><use href="#surface" y="55" opacity=".65"/><use href="#surface"/>
                <g transform="matrix(2.4 1.3 -2.4 1.3 268 127)"><Mark/></g>
            </svg>}<div className="login-wordmark">OpenRust <b>Admin</b></div>
        </div>
        <div className="login-main"><div className="login-tools"><LanguageMenu clearLocale={clearLocale}/></div><section>
            <div className="login-symbol"><BrandMark/>{document.title}</div>
        <Typography.Title level={2}>{challenge?text.verify:ui.welcome}</Typography.Title>
        {error && <Alert type="error" title={error}/>}
        {session.authenticated ?
            <Space orientation="vertical">
                <Alert type="warning" title={text.denied}/>
                <Space>
                    <Button href={new URL('.',location.origin+adminHome).href}>{language==='zh-Hans'?'返回网站首页':language==='zh-Hant'?'返回網站首頁':'Back to website'}</Button>
                    <SignOut/>
                </Space>
            </Space> : !methods.length ? (providerButtons?.length ? providerButtons : <Alert type="error" title={noLoginMethod}/>) :
            <Form key={challenge ? (recovery ? 'recovery' : 'code') : method} size="large" requiredMark={false} layout="vertical" onFinish={login}>
                {!challenge&&methods.length>1&&<Tabs className="sign-in-methods" activeKey={method} onChange={key=>{choose(key);setError('')}} items={methods.map(key=>({key,label:methodNames[key],disabled:busy}))}/>}
                {challenge ? <>
                    {recovery ? <Form.Item label={text.recovery} name="recovery_code" rules={[{required:true}]}><Input.Password autoComplete="off"/></Form.Item> :
                        <Form.Item label={text.code} name="code" rules={[{ required: true }]}><Input inputMode="numeric" autoComplete="one-time-code"/></Form.Item>}
                    <Button type="link" disabled={busy} onClick={() => { setRecovery(!recovery); setError('') }}>
                        {recovery ? text.code : text.recovery}
                    </Button>
                </> : method!=='password'?<CodeFields method={method} interval={session.code_interval??60} captcha={!!session.login_captcha}/> : <>
                    <Form.Item name={field} label={loginLabel(identifiers)} rules={[{ required: true, whitespace: true, type: field === 'email' ? 'email' : 'string' }]}>
                        <Input prefix={<UserOutlined/>} dir="auto" autoCapitalize="none" spellCheck={false} autoComplete="username"/>
                    </Form.Item>
                    <Form.Item name="password" label={text.password} rules={[{ required: true }]}><Input.Password prefix={<LockOutlined/>} autoComplete="current-password"/></Form.Item>
                    {session.login_captcha&&<CaptchaField key={attempt} disabled={busy}/>}
                </>}
                <Button block loading={busy} type="primary" htmlType="submit">{challenge ? text.verify : text.signIn}</Button>
                {!challenge&&keyRoutes&&window.isSecureContext&&!!window.PublicKeyCredential&&<Button block className="passkey-login" disabled={busy} style={{marginTop:12}} onClick={verifyKey}>{keyLogin}</Button>}
                {!challenge&&method==='password'&&session.host_methods?.forgot_password&&
                    <Button block type="link" disabled={busy} href={session.host_methods.forgot_password}>
                        {language==='zh-Hans'?'忘记密码？':language==='zh-Hant'?'忘記密碼？':'Forgot password?'}
                    </Button>}
                {!challenge&&providerButtons}
            </Form>}
    </section></div></main>
}

const currentPath = location.pathname.replace(/\/+$/u, '')
const adminHome = root.dataset.resource ? currentPath.slice(0, currentPath.lastIndexOf('/')) : currentPath
const homeTab = '@home'
const localeQuery = root.dataset.localeKey && root.dataset.locale
    ? '?' + new URLSearchParams([[root.dataset.localeKey,root.dataset.locale]]) : ''
function pageUrl(key:string):string {
    const path=panels[key]??pagePanels[key]??key
    const query=new URLSearchParams(localeQuery)
    if(key.startsWith('@'))query.set('tab',key.slice(1))
    return adminHome+(path?`/${encodeURIComponent(path)}`:'')+(query.size?'?'+query:'')
}

function PageTabs({ menus, user, resource, navigate, refresh, forget }: { menus: MenuItem[]; user: number; resource:string; navigate:(key:string)=>void; refresh:()=>void; forget:(key:string)=>void }) {
    const storage = `openrust.admin.tabs.${adminHome}.${user}`
    const [keys, setKeys] = useState<string[]>(() => {
        try {
            const saved: unknown = JSON.parse(sessionStorage.getItem(storage) ?? '[]')
            if (Array.isArray(saved)) return saved.filter(k => typeof k === 'string')
        } catch { /* 隐私模式下仍能访问当前页面。 */ }
        return []
    })
    const [savedPins,setSavedPins]=usePreference(`pins.${adminHome}.${user}`,'')
    const labels = new Map(menus.map(item => [item.resource, item.label]))
    const pinned=savedPins.split(',').filter(k=>labels.has(k))
    const open = [...new Set([...pinned,...keys, resource])].filter(key => labels.has(key))
    function persist(next: string[]) {
        try { sessionStorage.setItem(storage, JSON.stringify(next)) } catch { /* 浏览器禁用存储。 */ }
    }
    useEffect(() => {
        persist(open)
        if(open.join(',')!==keys.join(','))setKeys(open)
    }, [menus,resource])
    function keep(next:string[]){
        open.filter(key=>!next.includes(key)).forEach(forget)
        setKeys(next);persist(next)
    }
    const right=open.filter((key,index)=>pinned.includes(key)||index<=open.indexOf(resource))
    const actions = <Dropdown trigger={['click']} menu={{items:[
        {key:'refresh',label:text.refresh,icon:<ReloadOutlined/>,onClick:refresh},
        {key:'pin',label:pinned.includes(resource)?nav.unpin:nav.pin,icon:<PushpinOutlined/>,disabled:!resource,onClick:()=>setSavedPins((pinned.includes(resource)?pinned.filter(k=>k!==resource):[...pinned,resource]).join(','))},
        {key:'others',label:nav.closeOthers,onClick:()=>keep(open.filter(k=>pinned.includes(k)||k===resource))},
        {key:'right',label:shortcuts.closeRight,disabled:right.length===open.length,onClick:()=>keep(right)},
    ]}}><Button type="text" icon={<MoreOutlined/>} aria-label={rowText.actions}/></Dropdown>
    return <Tabs tabBarExtraContent={actions} type="editable-card" hideAdd activeKey={resource || homeTab} onChange={key => navigate(key === homeTab ? '' : key)}
        items={[{key:homeTab,label:nav.home,closable:false}, ...open.map(key => ({key,label:labels.get(key),icon:pinned.includes(key)?<PushpinOutlined/>:undefined,closable:!pinned.includes(key)}))]}
        onEdit={(key, action) => {
            if (action !== 'remove' || typeof key !== 'string') return
            const next = open.filter(item => item !== key)
            if (key === resource) navigate(next[open.indexOf(key)]??next.at(-1)??'')
            keep(next)
        }}/>
}

const Appearance = React.createContext<{dark:boolean; toggle:()=>void; setOwner:(id?:number)=>void}>({dark:false,toggle:()=>{},setOwner:()=>{}})

type SettingsGroup = {switches?:string[];group:string; label:string; editable:boolean;abilities?:string[]}
type SettingsValues = Record<string,string | number | boolean>
type LoginContext={host_login:boolean;configured_fields:string[];registration_routes?:string[];profiles?:[string,string][]}
type SettingsData = {fields:Field[];values:SettingsValues;resettable:boolean;public_images:string[];revision?:string|null;scope?:string;context?:LoginContext;parameters?:Record<string,{default:SettingsValues[string];overridden:boolean;locked:boolean}>}
const smsLabels:Record<string,string>=language==='zh-Hans'?{}:language==='zh-Hant'?
    {enabled:'啟用後台簡訊',profile:'服務商設定',sender:'傳送方（選填）',template:'範本 ID（選填）'}:
    {enabled:'Enable SMS',profile:'Provider profile',sender:'Sender (optional)',template:'Template ID (optional)'}
function settingsField(group:string,field:Field,context?:LoginContext):Field{
    if(group==='ui_sms'){
        const options:[string,string][]|undefined=field.name==='profile'?context?.profiles?.map(([name,driver])=>[name,name===driver?name:`${name} · ${driver}`]):undefined
        return {...field,label:smsLabels[field.name]??field.label,options}
    }
    if(group==='ui_security'&&field.name==='password_min')return {...field,label:language==='zh-Hans'?field.label:language==='zh-Hant'?'密碼最少字元數（6–32）':'Minimum password length (6–32)'}
    if(group==='ui_uploads'&&field.name==='disk')return {...field,label:language==='zh-Hans'?field.label:language==='zh-Hant'?'私有磁碟':'Private disk',options:field.options?.map(([key,label])=>[key,language==='zh-Hans'?label:language==='zh-Hant'?(key==='s3'?'S3 相容私有儲存桶':'本機私有磁碟'):(key==='s3'?'Private S3-compatible bucket':'Private local disk')])}
    if(group==='ui_security'&&field.name==='allow_registration')return {...field,label:language==='zh-Hans'?field.label:language==='zh-Hant'?'允許宿主開放註冊':'Allow public registration on the host'}
    if(group==='ui_security'&&field.name==='session_minutes')return {...field,label:language==='zh-Hans'?field.label:language==='zh-Hant'?'內建登入最長工作階段（分鐘，0 或 5–1440）':'Maximum session length (minutes, 0 or 5–1440)'}
    if(group==='ui_security'&&field.name==='password_composition')return {...field,label:compositionLabel,options:field.options?.map(([key,label])=>[key,passwordComposition[key]??label])}
    return field
}
const [resetDefaults,resetNotice,discard]=language==='zh-Hans'?['恢复默认值','将清除本页已保存的覆盖值并重新使用当前应用默认配置。','撤销更改']:language==='zh-Hant'?['還原預設值','將清除此頁已儲存的覆寫值，重新使用目前應用程式的預設設定。','撤銷變更']:['Restore defaults','Remove saved overrides on this page and use current application defaults.','Discard changes']

const storageText=language==='zh-Hans'?['测试读写','写入、回读和清理成功，草稿尚未保存。','仅影响新上传。目录限 1–48 位英文字母、数字、短横线和下划线。至少保留一种格式。保存前自动测试私有盘。']:language==='zh-Hant'?['測試讀寫','寫入、讀取與清理成功，草稿尚未儲存。','只影響新上傳。目錄限 1–48 位英文字母、數字、短橫線和底線。至少保留一種格式。儲存前自動測試私有磁碟。']:['Test storage','Write, read and cleanup succeeded. Draft not saved.','New uploads only. Use 1–48 letters (A–Z, a–z), digits, hyphens or underscores. Keep at least one format. Saving automatically tests the private disk.']
const [testMail,mailHint,accepted,mailConfirm,mailTitle]=language==='zh-Hans'?
    ['发送测试邮件','使用部署环境为后台指定的邮件器。启用并保存后可向当前账号邮箱发送测试，每分钟最多 3 次。','邮件服务已接受邮件，请检查收件箱。','使用已保存的发件人向我的账号邮箱发送测试邮件？','邮件渠道']:language==='zh-Hant'?
    ['傳送測試郵件','使用部署環境為後台指定的郵件器。啟用並儲存後可向目前帳號信箱傳送測試，每分鐘最多 3 次。','郵件服務已接受郵件，請檢查收件匣。','使用已儲存的寄件人向我的帳號信箱傳送測試郵件？','郵件管道']:
    ['Send test email','Uses the mailer selected by the host for Admin. Enable and save before testing with your account email. Up to 3 attempts per minute.','The mail service accepted the message. Check your inbox.','Send a test email to my account using the saved sender?','Mail delivery']
const [testSms,smsHint,smsAccepted,smsConfirm]=language==='zh-Hans'?
    ['发送测试短信','请选择宿主已配置的服务商。文本通道留空模板 ID；具名模板使用 code，腾讯云使用第一个参数。签名由服务商配置时留空发送方。修改前先关闭短信登录。每分钟最多试发 3 次。','服务商已受理，请检查手机。','用已保存的配置向我的绑定手机发一条测试短信？测试码不能登录。']:language==='zh-Hant'?
    ['傳送測試簡訊','請選擇主機已設定的服務商。文字通道留空範本 ID；具名範本使用 code，騰訊雲使用第一個參數。簽名由服務商設定時留空傳送方。修改前先關閉簡訊登入。每分鐘最多測試 3 次。','服務商已受理，請檢查手機。','使用已儲存的設定傳送測試簡訊至我的綁定手機？測試碼不能登入。']:
    ['Send test SMS','Select a profile configured on the host. Leave the template ID blank for text. Templates use code, or the first parameter on Tencent Cloud. Leave the sender blank for provider signatures. Turn off SMS sign-in before editing. Up to 3 tests per minute.','The provider accepted the SMS. Check your phone.','Send a test to my linked phone using saved settings? The test code cannot sign you in.']
function SettingsForm({group, editable,abilities=[]}: SettingsGroup) {
    const sms=group==='ui_sms'
    const [form] = Form.useForm<SettingsValues>()
    const draft=Form.useWatch([],form) as SettingsValues|undefined
    const [page, setPage] = useState<SettingsData>()
    const [busy, setBusy] = useState(false)
    const [error, setError] = useState('')
    const {message} = App.useApp()
    const path = `settings/${group}`
    async function load() {
        setBusy(true)
        setError('')
        try {
            const {data} = await request<SettingsData>(path)
            setPage(data)
            form.setFieldsValue(data.values)
        } catch (e) { setPage(undefined); setError((e as Error).message) }
        finally { setBusy(false) }
    }
    useEffect(() => { load() }, [group])
    async function sendTest(){
        if(!editable||busy||!page)return
        setBusy(true);setError('')
        try{await request(`${path}/send-test`,'POST',{revision:page.revision});message.success(sms?smsAccepted:accepted)}
        catch(e){setError((e as Error).message)}finally{setBusy(false)}
    }
    async function save(values:SettingsValues,reset=false,test=false) {
        if (!page || !editable || busy) return
        const changes = Object.fromEntries(Object.entries(values).filter(([key,value]) => value !== page.values[key]))
        if (!test&&!reset&&!Object.keys(changes).length) { message.info(moduleText.unchanged); return }
        setBusy(true)
        setError('')
        try {
            if(test){
                await request(`${path}/test`,'POST',{original:page.values,values})
                message.success(storageText[1]);return
            }
            const snapshot={original:page.values,revision:page.revision}
            if(reset)await request(`${path}/reset`,'POST',snapshot)
            else await request(path,'PATCH',{...snapshot,values:changes})
            message.success(rowText.success)
            await load()
        } catch(e) {
            if (e instanceof RequestError && e.fields) form.setFields(Object.entries(e.fields).map(([name,errors])=>({name,errors})))
            else setError((e as Error).message)
        } finally { setBusy(false) }
    }
    return <>
        {error && <Alert type="error" title={error} action={<Button disabled={busy} onClick={load}>{text.retry}</Button>}/>}
        <Form form={form} layout="vertical" onFinish={values=>save(values)} disabled={!editable || busy} style={{maxWidth:640}}>
            {group==='ui_mail'&&page&&<Alert type="info" showIcon style={{marginBottom:18}} title={mailTitle} description={mailHint}/>}
            {sms&&page&&<Alert type="info" showIcon style={{marginBottom:18}} title="SMS" description={smsHint}/>}
            {group==='ui_uploads'&&page&&<Alert showIcon type="info" style={{marginBottom:18,overflowWrap:'anywhere'}} title={`${draft?.disk??page.values.disk} · admin/${draft?.directory??page.values.directory}/…`} description={<>{storageText[2]}{(draft?.disk??page.values.disk)==='s3'&&<p>{language==='zh-Hans'?'请在各节点配置同一私有 S3 桶。历史附件仍从原磁盘读取，请保留原配置。':language==='zh-Hant'?'請在各節點設定相同的私有 S3 儲存桶。舊附件仍從原磁碟讀取，請保留原設定。':'Configure the same private S3 bucket on every node. Keep previous disks available for existing files.'}</p>}</>}/>}
            {group==='ui_security'&&page&&<SecurityImpact values={{...page.values,...draft}} context={page.context}/>}
            {group==='website'&&page&&<WebsitePreview values={draft??page.values}/>}
            {group==='ui_brand'&&page&&<BrandPreview values={draft??page.values}/>}
            {page?.fields.map(f=>group==='ui_security'&&f.name==='login_mode'?loginModeInput(f,page.context,!editable||busy):page.public_images?.includes(f.name)?<Form.Item key={f.name} name={f.name} label={f.label} extra={publishNote}><PublicImage abilities={abilities} editable={editable&&!busy}/></Form.Item>:fieldInput(group==='ui_brand'?brandField(f):settingsField(group,f,page.context)))}
            {page && editable && <Space wrap><Button type="primary" htmlType="submit" loading={busy}>{rowText.save}</Button>
                {group==='ui_uploads'&&<Button onClick={()=>save(form.getFieldsValue(),false,true)}>{storageText[0]}</Button>}
                {(group==='ui_mail'||sms)&&<Popconfirm title={sms?smsConfirm:mailConfirm} onConfirm={sendTest}><Button disabled={busy||!page.values.enabled||page.fields.some(f=>draft?.[f.name]!==page.values[f.name])}>{sms?testSms:testMail}</Button></Popconfirm>}
                <Button onClick={()=>form.setFieldsValue(page.values)}>{discard}</Button>
                {page.resettable&&<Popconfirm title={resetDefaults} description={resetNotice} onConfirm={()=>save({},true)}><Button danger>{resetDefaults}</Button></Popconfirm>}
            </Space>}
        </Form>
    </>
}

const [modeLabel,configured,modeNote,hostNote,effectiveLabel,noLoginMethod,chooseMethod]=language==='zh-Hans'?
    ['内置登录方式','跟随部署配置','可多选。请确认管理员已绑定所选的登录标识，保存后从下次登录生效。','当前由宿主管理登录，内置登录方式不生效。','保存后可使用','没有可用的登录方式，请联系管理员。','请至少选择一种登录方式']:language==='zh-Hant'?
    ['內建登入方式','跟隨部署設定','可複選。請確認管理員已綁定所選的登入識別欄位，儲存後從下次登入生效。','目前由宿主管理登入，內建登入方式不生效。','儲存後可使用','沒有可用的登入方式，請聯絡管理員。','請至少選擇一種登入方式']:
    ['Built-in sign-in methods','Use deployment settings','Choose one or more methods. Check that administrators have a selected identifier. Changes apply at the next sign-in.','The host manages sign-in. Built-in methods do not apply.','After saving','No sign-in method is available. Contact your administrator.','Select at least one sign-in method']
function selectedMethods(context:LoginContext,mode:string){
    return context.configured_fields.filter(field=>mode==='configured'||mode.split('_').includes(field))
}
function LoginMethods({context,disabled,value='configured',onChange,id}:{context:LoginContext;disabled:boolean;value?:string;onChange?:(value:string)=>void;id?:string}){
    const selected=selectedMethods(context,value)
    const encode=(keys:string[])=>['email','username','phone'].filter(key=>keys.includes(key)).join('_')
    return <Space id={id} orientation="vertical" className="login-methods">
        <Space><Switch aria-label={configured} checked={value==='configured'} disabled={disabled} onChange={useDefaults=>onChange?.(useDefaults?'configured':encode(selected))}/>{configured}</Space>
        <Checkbox.Group value={selected} onChange={keys=>onChange?.(encode(keys))} options={['username','phone','email'].map(key=>({label:loginLabel([key]),value:key,disabled:disabled||!context.configured_fields.includes(key)}))}/>
    </Space>
}
function loginModeInput(field:Field,context:LoginContext|undefined,disabled:boolean){
    return <Form.Item key={field.name} label={modeLabel} name={field.name} extra={context?.host_login?hostNote:modeNote} rules={[{required:true,message:chooseMethod}]}>
        <LoginMethods disabled={disabled||!context||context.host_login} context={context??{host_login:false,configured_fields:[]}}/>
    </Form.Item>
}
function SecurityImpact({values,context}:{values:SettingsValues;context?:LoginContext}){
    const routes=context?.registration_routes??[]
    const registration=language==='zh-Hans'?[
        '未检测到公开注册入口。开启此项不会新增路由。','允许通过宿主已开放的入口注册。新账号不会自动获得后台权限。','关闭公开注册，包括首次第三方登录建号。已有账号仍可登录。',
    ]:language==='zh-Hant'?[
        '未偵測到公開註冊入口。啟用此項不會新增路由。','允許透過宿主已開放的入口註冊。新帳號不會自動取得後台權限。','關閉公開註冊，包含首次第三方登入建帳。既有帳號仍可登入。',
    ]:[
        'No public registration routes detected. This switch does not create routes.','The host accepts public registrations. New accounts do not receive Admin access.','Public registration is closed, including new social accounts. Existing accounts can still sign in.',
    ]
    const limit=values.session_minutes
    const lifetime=language==='zh-Hans'?(limit?`内置登录满 ${limit} 分钟后，下次访问后台时会退出本设备的网站登录。活动不会续期。`:'仅使用宿主的会话期限。'):language==='zh-Hant'?(limit?`內建登入滿 ${limit} 分鐘後，下次存取後台時會登出本裝置的網站登入。活動不會續期。`:'僅使用宿主的工作階段期限。'):(limit?`After ${limit} minutes, the next Admin request signs this device out of the website. Activity does not extend this limit.`:'Only the host session lifetime applies.')
    const {password_min:min,attempts,decay_seconds:seconds}=values
    const impact=language==='zh-Hans'?`后台新密码至少 ${min} 个字符，已有密码继续有效。内置登录按账号和 IP 在 ${seconds} 秒内最多允许 ${attempts} 次失败。宿主接管登录时使用宿主的限流规则。`:language==='zh-Hant'?`後台新密碼至少 ${min} 個字元，已有密碼繼續有效。內建登入依帳號與 IP 在 ${seconds} 秒內最多允許 ${attempts} 次失敗。宿主接管登入時使用宿主的限流規則。`:`New Admin passwords require ${min} characters. Existing passwords remain valid. Built-in login allows ${attempts} failures per account and IP in ${seconds} seconds. Host login uses its own limits.`
    const fields=context&&selectedMethods(context,String(values.login_mode))
    const enabled=[values.password_login&&fields?.length&&loginLabel(fields),values.sms_code&&smsMethod,values.email_code&&emailMethod].filter(Boolean)
    const codeOnly=!values.password_login&&!context?.host_login
    const reminder=language==='zh-Hans'?'关闭密码登录前，请确认当前账号已绑定唯一的收件地址，并已实际收到验证码。':language==='zh-Hant'?'關閉密碼登入前，請確認目前帳號已綁定唯一的收件地址，且已實際收到驗證碼。':'Before disabling passwords, check that your account has a unique destination and that you have received a code.'
    return <Alert type={codeOnly||(!enabled.length&&!context?.host_login)?'warning':'info'} showIcon style={{marginBottom:18}} title={impact} description={<>
        <div>{compositionLabel}: {passwordComposition[String(values.password_composition)]}</div>
        <div className="session-impact">{context?.host_login?hostNote:lifetime}</div>
        <div className="registration-impact">{registration[!routes.length?0:values.allow_registration?1:2]} {routes.join(' · ')}</div>
        {fields&&!context?.host_login&&<><strong className="login-impact">{effectiveLabel}: {enabled.join(' · ')||chooseMethod}</strong>{codeOnly&&<div>{reminder}</div>}</>}
    </>}/>
}

const [layoutLabel,markLabel,brandHint]=language==='zh-Hans'?['默认布局','工作区账号水印','刷新后生效。桌面布局可由个人偏好覆盖；水印显示当前账号编号。']:language==='zh-Hant'?['預設版面配置','工作區帳號浮水印','重新整理後生效。個人偏好可覆寫桌面配置；浮水印顯示目前帳號編號。']:['Default layout','Workspace account watermark','Reload to apply. Personal preferences override the desktop layout. The watermark shows the signed-in account ID.']
function brandField(f:Field):Field{
    if(f.name==='layout')return {...f,label:layoutLabel,options:layoutOptions}
    return f.name==='watermark'?{...f,label:markLabel}:f
}
// 按 WCAG 相对亮度检查普通文字。仅调整文字用色，保留用户选择的品牌色。
function luminance(hex:string){
    const [r,g,b]=[1,3,5].map(i=>{
        const v=parseInt(hex.slice(i,i+2),16)/255
        return v<=.04045?v/12.92:((v+.055)/1.055)**2.4
    })
    return .2126*r+.7152*g+.0722*b
}
function accentText(hex:string,dark:boolean){
    const background=luminance(dark?'#192435':'#ffffff')
    const ratio=(color:string)=>{
        const value=luminance(color)
        return (Math.max(value,background)+.05)/(Math.min(value,background)+.05)
    }
    const original=ratio(hex)
    let color=hex
    for(let step=1;step<=20&&ratio(color)<4.5;step++){
        color='#'+[1,3,5].map(i=>{
            const v=parseInt(hex.slice(i,i+2),16)
            return Math.round(v+((dark?255:0)-v)*step/20).toString(16).padStart(2,'0')
        }).join('')
    }
    return {color,original,ratio:ratio(color)}
}
const contrastHint=language==='zh-Hans'?'文字对比度 · 低于 4.5:1 时自动调整页签文字颜色':language==='zh-Hant'?'文字對比度 · 低於 4.5:1 時自動調整頁籤文字顏色':'Text contrast · Tab text is adjusted below 4.5:1'
function BrandPreview({values}:{values:SettingsValues}){
    const primary=String(values.primary??'')
    const {token}=theme.useToken()
    const color=/^#[a-f0-9]{6}$/i.test(primary)?primary:'#1677ff'
    return <Card size="small" className="brand-preview" style={{marginBottom:20}}>
        <Space wrap><strong>{values.title}</strong><Tag>{ui.preview}</Tag>
            <Tag><span style={{color}}>●</span> {color}</Tag>
            {layoutOptions.find(([key])=>key===values.layout)?.[1]}
        </Space>
        <Watermark content={values.watermark?'ID #123':''} gap={[60,30]} font={{color:token.colorTextTertiary}}>
            <div style={{display:'grid',gridTemplateColumns:values.layout==='top'?'1fr':'22% 1fr',gap:6,height:90,marginBlock:10}}>
                {values.layout!=='side'&&<div style={{gridColumn:'1/-1',background:color,height:18}}/>}
                {values.layout!=='top'&&<div style={{background:values.layout==='mixed'?token.colorFillSecondary:color}}/>}
                <div style={{background:token.colorFillQuaternary,minHeight:60}}/>
            </div>
        </Watermark>
        <small>{contrastHint}</small>
        <div style={{display:'flex',flexWrap:'wrap',marginBlock:8}}>{[false,true].map(dark=>{
            const sample=accentText(color,dark)
            return <div key={String(dark)} className="contrast-sample" style={{flex:'1 1 175px',padding:10,background:dark?'#192435':'#fff',color:sample.color}}>
                {dark?text.dark:text.light} · {sample.original.toFixed(2)}:1 {sample.color!==color&&`→ ${sample.ratio.toFixed(2)}:1`}
            </div>
        })}</div>
        <small>{brandHint}</small>
    </Card>
}

function WebsitePreview({values}:{values:SettingsValues}){
    const cn=language.startsWith('zh')
    const logo=String(values.logo??'')
    const safe=/^\/(?!\/)[a-z0-9._/-]+\.(png|jpg|jpeg|webp|ico)$/.test(logo)&&!logo.includes('..')&&!logo.includes('//')
    return <Card size="small" style={{marginBottom:20}}>
        <Space wrap>{safe&&<img src={logo} alt="Logo" style={{maxWidth:90,maxHeight:48}}/>}<strong>{values.name}</strong><Tag>{ui.preview}</Tag></Space>
        <p>{values.description}</p>
        <small>{[values.copyright,values.contact,values.icp,values.police].filter(Boolean).join(' · ')}</small>
        <div>{cn?'图片请使用本站公开路径，例如 /images/logo.png。':'Use public paths on this site, e.g. /images/logo.png.'}</div>
    </Card>
}

const [paramKey,paramGroup,paramSearch,paramAll,paramCustom,paramDefault,paramValue,paramLocked,paramRestore,paramScope,paramMissing]=language==='zh-Hans'?
    ['参数','设置组','搜索参数名或键','全部','已覆盖','默认值','当前值','已锁定','恢复此项','生效范围','未公开']:language==='zh-Hant'?
    ['參數','設定群組','搜尋參數名稱或鍵','全部','已覆寫','預設值','目前值','已鎖定','還原此項','生效範圍','未公開']:
    ['Parameter','Settings group','Search name or key','All','Overridden','Default','Current','Locked','Reset field','Applies to','Not exposed']

const [flagOn,flagOff,flagConfirm]=language==='zh-Hans'?['已开启','已关闭','确认更改开关？']:language==='zh-Hant'?['已開啟','已關閉','確認變更開關？']:['On','Off','Apply this change?']

function Parameters({groups,abilities,flags=false}:{groups:SettingsGroup[];abilities:string[];flags?:boolean}){
    const [group,setGroup]=useState(groups[0]?.group)
    const selected=groups.find(g=>g.group===group)
    return <Card className="parameters">
        <Select aria-label={paramGroup} value={group} onChange={setGroup} style={{width:'100%',maxWidth:360,marginBottom:16}}
            options={groups.map(g=>({value:g.group,label:`${g.label} · ${g.group}`}))}/>
        {selected?<ParameterList key={group} {...selected} abilities={abilities} flags={flags}/>:<Alert type="warning" title={directoryLabels.noAccess}/>}
    </Card>
}

function ParameterList({group,editable,abilities=[],flags=false,switches=[]}:SettingsGroup & {flags?:boolean}){
    const [page,setPage]=useState<SettingsData>()
    const [keyword,search]=useState('')
    const [filter,setFilter]=useState(paramAll)
    const [editing,edit]=useState<Field>()
    const [busy,setBusy]=useState(false)
    const [error,setError]=useState('')
    const [refresh,reload]=useState(0)
    const {message}=App.useApp()
    const path=`settings/${group}`
    useEffect(()=>{
        let active=true
        setError('');setPage(undefined)
        request<SettingsData>(path).then(r=>{if(active)setPage(r.data)}).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[refresh,path])
    async function change(field:Field,values?:SettingsValues){
        if(!page||!editable||busy)return
        setBusy(true);setError('')
        try{
            const snapshot={original:page.values,revision:page.revision}
            if(values)await request(path,'PATCH',{...snapshot,values:{[field.name]:values[field.name]}})
            else await request(`${path}/reset/${field.name}`,'POST',snapshot)
            message.success(rowText.success);edit(undefined);reload(n=>n+1)
        }catch(e){setError(e instanceof RequestError?e.fields?.[field.name]?.[0]??e.message:(e as Error).message)}finally{setBusy(false)}
    }
    const rows=page?.fields.map(f=>settingsField(group,f,page.context)).filter(f=>{
        const meta=page.parameters?.[f.name]
        return `${group}.${f.name} ${f.label}`.toLowerCase().includes(keyword.trim().toLowerCase())&&
            (flags ? switches.includes(f.name)&&(filter===paramAll||page.values[f.name]===(filter===flagOn))
                : filter===paramAll||meta?.overridden===(filter===paramCustom))
    })
    const display=(value?:SettingsValues[string])=><bdi style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere'}}>{value===undefined?paramMissing:value===''?'""':String(value)}</bdi>
    return <>
        {page?.scope&&<p>{paramScope} · {page.scope}</p>}
        <Space wrap style={{marginBottom:16}}>
            <Input allowClear placeholder={paramSearch} onChange={e=>search(e.target.value)}/>
            {page?.parameters&&<Segmented options={flags?[paramAll,flagOn,flagOff]:[paramAll,paramCustom,paramDefault]} value={filter} onChange={setFilter}/>}
            <Button disabled={busy} onClick={()=>reload(n=>n+1)}>{text.refresh}</Button>
        </Space>
        {error&&!editing&&<Alert type="error" title={error}/>}
        <Table<Field> rowKey="name" loading={!page&&!error} scroll={{x:850}} dataSource={rows} columns={[
            {title:paramKey,width:240,render:(_,f)=><><strong>{f.label}</strong><br/><code>{group}.{f.name}</code><br/><Tag>{f.kind}</Tag>
                {page?.parameters?.[f.name]?.overridden&&<Tag color="blue">{paramCustom}</Tag>}{page?.parameters?.[f.name]?.locked&&<Tag>{paramLocked}</Tag>}</>},
            {title:paramValue,width:190,render:(_,f)=>display(page?.values[f.name])},
            {title:paramDefault,width:190,render:(_,f)=>display(page?.parameters?.[f.name]?.default)},
            {title:rowText.actions,render:(_,f)=>group==='ui_security'&&f.name==='login_mode'&&page?.context?.host_login?hostNote:editable&&!page?.parameters?.[f.name]?.locked&&<Space wrap>
                {flags?<Popconfirm title={flagConfirm}
                    description={<>{f.label} · {String(page?.values[f.name])} → {String(!page?.values[f.name])}<br/>{paramScope} · {page?.scope}</>}
                    onConfirm={()=>change(f,{[f.name]:!page?.values[f.name]})}>
                    <Button disabled={busy}>{page?.values[f.name]?flagOff:flagOn}</Button>
                </Popconfirm>:<Button disabled={busy} onClick={()=>{setError('');edit(f)}}>{rowText.edit}</Button>}
                {page?.resettable&&page.parameters?.[f.name]?.overridden&&<Popconfirm title={`${paramRestore} · ${f.label}`} description={<>{display(page.parameters[f.name].default)}{flags&&<p>{paramScope} · {page.scope}</p>}</>} onConfirm={()=>change(f)}>
                    <Button disabled={busy}>{paramRestore}</Button></Popconfirm>}
            </Space>},
        ]}/>
        {page&&editing&&<Drawer open title={`${group}.${editing.name}`} onClose={()=>{if(!busy)edit(undefined)}}>
            {error&&<Alert type="error" title={error}/>}
            <Form layout="vertical" disabled={busy} initialValues={{[editing.name]:page.values[editing.name]}} onFinish={values=>change(editing,values)}>
                {group==='ui_security'&&editing.name==='login_mode'?loginModeInput(editing,page.context,busy):page.public_images.includes(editing.name)?<Form.Item name={editing.name} label={editing.label} extra={publishNote}><PublicImage abilities={abilities} editable={!busy}/></Form.Item>:fieldInput(editing)}
                <p>{paramDefault} · {display(page.parameters?.[editing.name]?.default)}</p>
                <Button type="primary" htmlType="submit" loading={busy}>{rowText.save}</Button>
            </Form>
        </Drawer>}
    </>
}

const maintenanceText=language==='zh-Hans'?{
    title:'维护模式',up:'网站运行中',down:'网站维护中',start:'开始维护',stop:'结束维护',
    hint:'维护期间，普通访问返回 503，队列和调度遵循框架维护规则。请保留当前浏览器，如需从服务器恢复，请运行：',
    proof:'确认密码后，先检查此浏览器能否在维护期间访问后台。验证失败不会启用维护。',conflict:'状态已变化或维护通行验证失败，请刷新后重试。',
}:language==='zh-Hant'?{
    title:'維護模式',up:'網站運作中',down:'網站維護中',start:'開始維護',stop:'結束維護',
    hint:'維護期間，一般存取回傳 503，佇列與排程遵循框架維護規則。請保留目前瀏覽器，如需從伺服器恢復，請執行：',
    proof:'確認密碼後，先檢查此瀏覽器能否在維護期間存取後台。驗證失敗不會啟用維護。',conflict:'狀態已變更或維護通行驗證失敗，請重新整理後再試。',
}:{
    title:'Maintenance mode',up:'Site online',down:'Under maintenance',start:'Start maintenance',stop:'End maintenance',
    hint:'Public requests receive 503. Workers and scheduled tasks follow framework maintenance rules. Keep this browser available. To restore service from the server, run:',
    proof:'After password confirmation, Admin checks that this browser can access the site during maintenance. If verification fails, the site stays online.',conflict:'The state changed or the browser check failed. Refresh and try again.',
}
type MaintenanceState={active:boolean;driver:string;control:boolean;operation?:string}
function Maintenance(){
    const t=maintenanceText
    const [state,setState]=useState<MaintenanceState>()
    const [busy,setBusy]=useState(false)
    const [error,setError]=useState('')
    const {message}=App.useApp()
    async function load(){
        setBusy(true);setError('')
        try{setState((await request<MaintenanceState>('maintenance')).data)}
        catch(e){setState(undefined);setError((e as Error).message)}finally{setBusy(false)}
    }
    useEffect(()=>{load()},[])
    async function change(values?:{current_password:string}){
        if(!state||busy)return false
        setBusy(true)
        try{
            if(state.active)await request('maintenance','DELETE',{operation:state.operation})
            else {
                const {data}=await request<{ticket:string}>('maintenance/prepare','POST',values)
                await request('maintenance','POST',{ticket:data.ticket})
            }
            message.success(rowText.success)
            return true
        }catch(e){message.error(e instanceof RequestError&&e.status===409?t.conflict:(e as Error).message);return false}
        finally{await load()}
    }
    return <Card className="maintenance" style={{marginBottom:16}} title={t.title} extra={<Button disabled={busy} onClick={load}>{text.refresh}</Button>}>
        {error&&<Alert type="error" title={error}/>}
        {state&&<Space orientation="vertical">
            <Space wrap><Tag color={state.active?'warning':'success'}>{state.active?t.down:t.up}</Tag><code>{state.driver}</code></Space>
            {(state.active||state.control)&&<div>{t.hint} <Typography.Text code copyable>./artisan up</Typography.Text></div>}
            {state.control&&(state.active?<Popconfirm title={t.stop} onConfirm={()=>change()}><Button type="primary" loading={busy}>{t.stop}</Button></Popconfirm>:
                <ModalForm<{current_password:string}> title={t.start} width={460} trigger={<Button danger disabled={busy}>{t.start}</Button>} modalProps={{destroyOnHidden:true,okText:t.start,okButtonProps:{danger:true}}} onFinish={change}>
                    <Alert type="warning" showIcon title={t.hint} description={<><code>./artisan up</code><p>{t.proof}</p></>} style={{marginBottom:16}}/>
                    <ProFormText.Password name="current_password" label={accountText.currentPassword} fieldProps={{autoComplete:'current-password'}} rules={[{required:true}]}/>
                </ModalForm>)}
        </Space>}
    </Card>
}

function Settings({website=false,security=false,uploads=false,parameters=false,flags=false,mail=false,abilities}:{mail?:boolean;parameters?:boolean;flags?:boolean;uploads?:boolean;website?:boolean;security?:boolean;abilities?:string[]}) {
    const [groups,setGroups] = useState<SettingsGroup[]>()
    const [error,setError] = useState('')
    useEffect(() => { request<SettingsGroup[]>('settings').then(r => setGroups(r.data)).catch(e => setError(e.message)) }, [])
    if (error) return <Alert type="error" title={error}/>
    if (!groups) return <Spin/>
    if(flags)return <Parameters flags groups={groups.filter(g=>g.switches?.length)} abilities={abilities??[]}/>
    if(parameters)return <Parameters groups={groups} abilities={abilities??[]}/>
    const site=groups.find(g=>g.group==='website')
    if(website)return site?<Card className="website-settings"><SettingsForm {...site} abilities={abilities}/></Card>:<Alert type="warning" title={directoryLabels.noAccess}/>
    const policy=groups.find(g=>g.group==='ui_security')
    if(security)return policy?<><Maintenance/><Card className="security-settings"><SettingsForm {...policy}/></Card></>:<Alert type="warning" title={directoryLabels.noAccess}/>
    const storage=groups.find(g=>g.group==='ui_uploads')
    if(uploads)return storage?<Card className="upload-settings"><SettingsForm {...storage}/></Card>:<Alert type="warning" title={directoryLabels.noAccess}/>
    if(mail){
        const channels=groups.filter(g=>g.group==='ui_mail'||g.group==='ui_sms').map(g=>({key:g.group,label:g.group==='ui_sms'?'SMS':'SMTP',children:<Card className={g.group==='ui_sms'?'sms-settings':'mail-settings'}><SettingsForm {...g}/></Card>}))
        if(!channels.length)return <Alert type="warning" title={directoryLabels.noAccess}/>
        return channels.length===1?channels[0].children:<Tabs items={channels}/>
    }
    const others=groups.filter(g=>!['website','ui_security','ui_uploads','ui_mail','ui_sms'].includes(g.group))
    if(site&&!others.length)return <Card><SettingsForm {...site} abilities={abilities}/></Card>
    if (!groups.length) return <Alert type="warning" title={locale.Empty?.description}/>
    return <Tabs defaultActiveKey={others.find(g=>g.group==='ui_brand')?.group??others[0]?.group} items={others.map(group => ({key:group.group,label:group.label,children:<SettingsForm {...group} abilities={abilities}/>}))}/>
}

type AuditChange={revision?:number;deleted?:boolean;redacted?:string[]}
type AuditEntry = {
    request_id?:string;targets?:string[];changes?:{old?:AuditChange;attributes?:AuditChange}
    revoked?:number; changed?:number; session_ref?:string
    id: number; event: string; actor: string | null; created_at: number; status?: number; ip?:string|null; platform?:string
    action?: string; ids?: number[]; record?: number; role?: number; user?: number; resource?:string; mode?:string
}

const [auditStart,auditEnd,auditApply,auditClear]=language==='zh-Hans'?['日志起日','日志止日','筛选','清除筛选']:language==='zh-Hant'?['記錄起日','記錄迄日','篩選','清除篩選']:['Logged from','Logged through','Apply filters','Clear filters']
function AuditLog({menus,resource,exportable,canRespond,abilities}:{abilities:string[];menus:MenuItem[];resource:string;exportable:boolean;canRespond:boolean}) {
    const [exportPage,requestId,previousValue,newValue,redacted]=language==='zh-Hans'
        ?['导出本页 CSV','请求编号','变更前','变更后','已脱敏']
        :language==='zh-Hant'?['匯出本頁 CSV','請求編號','變更前','變更後','已遮蔽']:['Export page CSV','Request ID','Before','After','Redacted']
    const change=(value?:AuditChange)=>[
        value?.revision!=null?'#'+value.revision:null,
        value?.deleted!=null?'deleted = '+value.deleted:null,
        value?.redacted?.length?redacted+' · '+value.redacted.join(', '):null
    ].filter(Boolean).join(' · ')||'—'
    const personal=resource==='@recent'
    const [detail,setDetail]=useState<AuditEntry>()
    const [channelTitle,sessionTitle]=language==='zh-Hans'?['登录渠道','同一会话']:language==='zh-Hant'?['登入管道','同一工作階段']:['Login channel','Same session']
    const [sessionRef,link]=useState<string>()
    const [moduleLabel,deviceLabel]=language==='zh-Hans'?['模块','设备平台']:language==='zh-Hant'?['模組','裝置平台']:['Module','Device platform']
    const source=menus.find(item=>item.resource&&item.resource===detail?.event.split('.')[2])
    const [event,setEvent]=useState(resource==='@logins'?'admin.api.login':'')
    const [filters,setFilters]=useState<{start?:string;end?:string;status?:number;actor?:string;module?:string;channel?:string}>({})
    const actor=personal?undefined:filters.actor?.trim()
    const [form]=Form.useForm()
    const [page, setPage] = useState<{ items: AuditEntry[]; next: number | null }>()
    const [history, setHistory] = useState<number[]>([])
    const [error, setError] = useState('')
    const [loading, setLoading] = useState(false)
    async function load(cursors: number[],download=false) {
        setError('')
        setLoading(true)
        try {
            const before = cursors.at(-1)
            const query = new URLSearchParams()
            if(before)query.set('before',String(before))
            if(event)query.set('event',event)
            if(actor)query.set('actor',actor)
            if(filters.module)query.set('module',filters.module)
            if(sessionRef)query.set('session_ref',sessionRef)
            if(event==='admin.api.login'&&filters.channel)query.set('channel',filters.channel)
            if(filters.start)query.set('created_from',dayBoundary(filters.start))
            if(filters.end)query.set('created_before',dayBoundary(filters.end,true))
            if(filters.status!=null)query.set('status',String(filters.status))
            if(download){
                await downloadSheet('audit/export?'+query,'audit')
                return
            }
            const result = await request<{items:AuditEntry[]; next:number | null}>(`${personal?'me/activity':'audit'}?${query}`)
            setPage(result.data)
            setHistory(cursors)
        } catch (e) {
            setPage(undefined)
            setError((e as Error).message)
        } finally { setLoading(false) }
    }
    useEffect(() => { setHistory([]);load([]) }, [event,actor,filters,sessionRef])
    return <Card aria-label={resource==='@recent'?ui.recent:undefined}><Space wrap style={{marginBottom:18}}>
        <Segmented disabled={loading} options={[{value:'',label:sections.audit},{value:'admin.api.login',label:ui.logins},{value:'admin.api.logout',label:text.signOut}]} value={event} onChange={setEvent}/>
        {!personal&&<RiskPanel request={request} canRespond={canRespond}/>}
        {!personal&&abilities.includes('admin.exceptions.view')&&<ExceptionPanel request={request} boundary={dayBoundary}
            trace={abilities.includes('admin.exceptions.trace')} resolve={abilities.includes('admin.exceptions.resolve')}/>}
    </Space>
        <Form form={form} layout="inline" disabled={loading} className="audit-filters" style={{rowGap:12,marginBottom:16}} onFinish={setFilters}>
            {!personal&&exportable&&<Button icon={<DownloadOutlined/>} disabled={loading||!page?.items.length} onClick={()=>load(history,true)}>{exportPage}</Button>}
            {sessionRef&&<Tag closable onClose={()=>link(undefined)}>{sessionTitle} · {sessionRef.slice(0,8)}</Tag>}
            {event==='admin.api.login'&&<Form.Item name="channel"><Select aria-label={channelTitle} placeholder={channelTitle} allowClear style={{width:165}}
                options={['password','email_code','sms_code','passkey','two_factor','socialite','oidc'].map(value=>({value,label:value}))}/></Form.Item>}
            <Form.Item name="module"><Select allowClear aria-label={moduleLabel} placeholder={moduleLabel} style={{width:180}}
                options={menus.filter(item=>/^[a-zA-Z0-9_-]+$/.test(item.resource)).map(item=>({label:item.label,value:item.resource}))}/></Form.Item>
            {resource!=='@recent'&&<Form.Item name="actor"><Input allowClear aria-label={moduleText.actor} placeholder={moduleText.actor} style={{width:150}}/></Form.Item>}
            <Form.Item name="start" label={auditStart}><Input type="date" aria-label={auditStart}/></Form.Item>
            <Form.Item name="end" label={auditEnd}><Input type="date" aria-label={auditEnd}/></Form.Item>
            <Form.Item name="status" label="HTTP" rules={[{type:'number',min:100,max:599}]}><InputNumber aria-label="HTTP" precision={0} min={100} max={599}/></Form.Item>
            <Space wrap><Button type="primary" htmlType="submit">{auditApply}</Button><Button onClick={()=>{form.resetFields();setFilters({});link(undefined)}}>{auditClear}</Button></Space>
        </Form>
        {error && <Alert type="error" title={error}/>}
        {detail&&<Modal open title={eventTitle(detail.event,menus)} footer={null} onCancel={()=>setDetail(undefined)}>
            <Descriptions column={1} size="small" bordered items={[
                {key:'time',label:moduleText.time,children:new Date(detail.created_at).toLocaleString(language)},
                {key:'device',label:deviceLabel,children:detail.platform??'—'},
                ...(detail.event==='admin.api.login'?[{key:'channel',label:channelTitle,children:detail.action??'—'}]:[]),
                ...(detail.session_ref?[{key:'session',label:sessionTitle,children:<Button type="link" className="audit-session" onClick={()=>{
                    form.resetFields(); setFilters({}); setEvent(''); link(detail.session_ref); setDetail(undefined)
                }}>{sessionTitle} · {detail.session_ref.slice(0,8)}</Button>}]:[]),
                {key:'status',label:moduleText.status,children:detail.status??'—'},
                {key:'source',label:moduleLabel,children:source?<a href={pageUrl(source.resource)}>{source.label}</a>:detail.event},
                {key:'target',label:moduleText.target,children:detail.targets?.join(', ')||[detail.resource,detail.record,detail.action].filter(Boolean).join(' · ')||'—'},
                ...(detail.request_id?[{key:'request-id',label:requestId,children:<Typography.Text copyable>{detail.request_id}</Typography.Text>}]:[]),
                ...(detail.changes?[
                    {key:'old',label:previousValue,children:change(detail.changes.old)},
                    {key:'new',label:newValue,children:change(detail.changes.attributes)}
                ]:[]),
            ]}/>
        </Modal>}
        <Table<AuditEntry> rowKey="id" dataSource={page?.items ?? []} loading={loading} pagination={false}
            scroll={{x:'max-content'}} columns={[
                {title:rowText.view,render:(_,row)=><Button type="link" onClick={()=>setDetail(row)}>{rowText.view}</Button>},
                {title:moduleText.time, dataIndex:'created_at', render: time => new Date(time).toLocaleString(language)},
                {title:moduleText.actor, dataIndex:'actor', render: actor => actor ?? moduleText.anonymous},
                {title:channelTitle,dataIndex:'action',hidden:event!=='admin.api.login',render:action=>action??'—'},
                {title:'IP',dataIndex:'ip',hidden:event!=='admin.api.login',render:ip=>ip?<bdi>{ip}</bdi>:'—'},
                {title:rowText.actions, dataIndex:'event', render: (event, row) => <span title={event}>{event==='admin.api.members.devices.destroy'?
                    [revokeListed,row.revoked!==undefined&&`${row.revoked}/${row.revoked+(row.changed??0)}`].filter(Boolean).join(' · '):
                    [eventTitle(event,menus),row.resource,row.action,row.mode?.startsWith('custom:')?row.mode:undefined].filter(Boolean).join(' · ')}</span>},
                {title:moduleText.target, render: (_, row) => [row.role && `${directoryLabels.role} ${row.role}`, row.user && `${directoryLabels.user} ${row.user}`,
                    row.ids?.join(', ') ?? row.record].filter(Boolean).join(' · ') || '—', width:240, ellipsis:true},
                {title:moduleText.status, dataIndex:'status', render: status => status ? <Tag color={status < 400 ? 'green' : 'red'}>{status}</Tag> : '—'},
            ]} footer={() => <Space>
                <Button disabled={loading} onClick={() => load([])}>{text.refresh}</Button>
                <Button disabled={loading || !history.length} onClick={() => load(history.slice(0,-1))}>{moduleText.previous}</Button>
                <Button disabled={loading || !page?.next} onClick={() => page?.next && load([...history,page.next])}>{moduleText.next}</Button>
            </Space>}/>
    </Card>
}

type Attachment = { conversions?:string[]; id:number; name:string; bytes:number; mime:string; disk:string; user_id:number; folder_id:number; references:string[];uploaded_at:number|null;width:number|null;height:number|null }
const [dimensionsLabel,uploadedAt,firstDay,lastDay]=language==='zh-Hans'?['图片尺寸','上传时间','上传起日','上传止日']:language==='zh-Hant'?['圖片尺寸','上傳時間','上傳起日','上傳迄日']:['Image dimensions','Upload time','Uploaded from','Uploaded through']
const [pickImage,publishNote,references,avatarLabel]=language==='zh-Hans'?['选择图片','保存后图片将公开展示，解除所有公开引用后停止公开。','引用位置','头像']:language==='zh-Hant'?['選擇圖片','儲存後圖片將公開顯示，解除所有公開引用後停止公開。','引用位置','頭像']:['Choose image','Saving publishes the image until the last public reference is removed.','Used by','Avatar']

function useUploadPolicy(enabled:boolean,images=false){
    const [policy,setPolicy]=useState<{extensions:string[];max_kib:number}>()
    useEffect(()=>{
        if(!enabled)return
        let active=true
        request<{extensions:string[];max_kib:number}>('media/policy').then(({data})=>{if(active)setPolicy(data)}).catch(()=>{if(active)setPolicy(undefined)})
        return ()=>{active=false}
    },[enabled])
    function forType(imageOnly:boolean){
        const accept=policy?.extensions.filter(e=>!imageOnly||e!=='pdf').map(e=>'.'+e).join(',')
        const hint=policy?`${accept} · ≤ ${policy.max_kib} KiB`:''
        return {accept,hint,check:(file:File)=>{
            if(!policy||file.size>policy.max_kib*1024||!accept?.split(',').some(ext=>ext&&file.name.toLowerCase().endsWith(ext)))throw new Error(hint)
        }}
    }
    return {...forType(images),forType}
}
function PublicImage({value='',onChange,abilities,editable,id,avatar}:{value?:string;onChange?:(v:string)=>void;abilities:string[];editable:boolean;id?:string;avatar?:number}){
    const [open,setOpen]=useState(false)
    const [search,setSearch]=useState('')
    const [result,setResult]=useState<Result<Attachment[]>>()
    const [page,setPage]=useState(1)
    const [error,setError]=useState('')
    const [busy,setBusy]=useState(false)
    const input=useRef<HTMLInputElement>(null)
    const uploadPolicy=useUploadPolicy(open&&abilities.includes('admin.media.upload'),true)
    const canView=abilities.includes('admin.media.view')
    const key=/^media:([1-9]\d*)$/.exec(value)?.[1]
    useEffect(()=>{
        if(!open)return
        let active=true
        setError('');setResult(undefined)
        const params=new URLSearchParams({type:'image',page:String(page)})
        if(avatar)params.set('user_id',String(avatar))
        if(search.trim())params.set('search',search.trim())
        request<Attachment[]>(`media?${params}`).then(r=>{if(active)setResult(r)}).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[open,page,search,avatar])
    function choose(key:number){onChange?.(`media:${key}`);setOpen(false)}
    async function upload(file:File){
        setBusy(true);setError('')
        try{
            uploadPolicy.check(file)
            const data=new FormData();data.append('file',file)
            choose((await request<{id:number}>('media','POST',data)).data.id)
        }catch(e){setError((e as Error).message)}finally{setBusy(false)}
    }
    return <div className="public-image"><Space wrap>
        {key&&<Image width={54} height={40} style={{objectFit:'contain'}} src={`${api}/${canView?'media':'branding'}/${key}`}/>}
        {!avatar&&<Input id={id} value={value} allowClear placeholder="/images/logo.png" onChange={e=>onChange?.(e.target.value)}/>}
        {editable&&canView&&<Button onClick={()=>setOpen(true)}>{avatar?avatarTitle:pickImage}</Button>}
    </Space>
    <Drawer open={open} title={pickImage} onClose={()=>setOpen(false)} closable={!busy}>
        {avatar&&<p>{avatarNote}</p>}
        <Space wrap><Input.Search allowClear placeholder={moduleText.file} onSearch={s=>{setPage(1);setSearch(s)}}/>
            {abilities.includes('admin.media.upload')&&<><input hidden type="file" ref={input} accept={uploadPolicy.accept} onChange={e=>{const f=e.target.files?.[0];e.target.value='';if(f)void upload(f)}}/><Button disabled={!uploadPolicy.accept} loading={busy} onClick={()=>input.current?.click()}>{moduleText.uploadFile}</Button><small>{uploadPolicy.hint}</small></>}
        </Space>
        {error&&<Alert type="error" title={error}/>}
        <Table<Attachment> rowKey="id" showHeader={false} loading={!result&&!error} dataSource={result?.data} pagination={{current:page,total:result?.meta?.total,pageSize:20,showSizeChanger:false,onChange:setPage,simple:true}} columns={[
            {render:(_,row)=><Button type="text" style={{height:'auto',maxWidth:'100%'}} disabled={busy} onClick={()=>choose(row.id)}><img width={60} height={46} style={{objectFit:'contain'}} alt="" src={`${api}/media/${row.id}/thumbnail`}/><span style={{whiteSpace:'normal',overflowWrap:'anywhere'}}>{row.name}</span></Button>},
        ]}/>
    </Drawer></div>
}

const [images,used,unused,dropFile,fileLimit,deleteFiles,blockedFiles,cleanupLabel,cleanupNote,uploadReport,retryFiles,uploaded,waiting,removeNote]=language==='zh-Hans'?
    ['图片','已引用','未引用','点击或拖入文件上传','每次请选择 1～20 个文件','批量删除','请先取消勾选仍被引用的文件','重试清理','已从媒体库移除，磁盘文件待清理','上传结果','重试失败项','已上传','等待上传','确认永久删除以下文件？']:language==='zh-Hant'?
    ['圖片','已引用','未引用','按一下或拖入檔案上傳','每次請選擇 1～20 個檔案','批次刪除','請先取消勾選仍被引用的檔案','重試清理','已從媒體庫移除，磁碟檔案待清理','上傳結果','重試失敗項','已上傳','等待上傳','確認永久刪除以下檔案？']:
    ['Images','In use','Unused',language==='en'?'Click or drop files to upload':moduleText.uploadFile,'Select 1–20 files at a time','Delete selected','Deselect files still in use first','Retry cleanup','Removed from the library; disk cleanup pending','Upload results','Retry failed files','Uploaded','Waiting','Permanently delete these files?']
type UploadItem={file:File;id?:number;error?:string}
type MediaFolder=Pick<Attachment,'id'|'name'|'user_id'>
const [cropLabel,cropNote,saveCopy,widthLabel,heightLabel,cropError]=language==='zh-Hans'?
    ['裁剪','拖动选区或输入像素坐标。副本保存到你的未归档文件。','另存为 PNG','宽度','高度','无法处理图片，请检查选区、图片尺寸及 PNG 上传限制。']:language==='zh-Hant'?
    ['裁剪','拖曳選區或輸入像素座標。副本儲存至你的未歸檔檔案。','另存為 PNG','寬度','高度','無法處理圖片，請檢查選區、圖片尺寸及 PNG 上傳限制。']:
    ['Crop','Drag to select or enter pixel coordinates. The copy goes to your unfiled files.','Save PNG copy','Width','Height','Check the selection, image dimensions and PNG upload limits.']
function MediaCrop({file,close}:{file:Pick<Attachment,'id'|'name'>;close:(id?:number)=>void}){
    const [size,resize]=useState({width:0,height:0})
    const [box,select]=useState({x:0,y:0,width:0,height:0})
    const [busy,setBusy]=useState(false)
    const [error,setError]=useState('')
    const anchor=useRef<{x:number;y:number}|null>(null)
    function draw(e:React.PointerEvent<HTMLDivElement>){
        if(!size.width||busy)return
        const rect=e.currentTarget.getBoundingClientRect()
        const x=Math.max(0,Math.min(size.width,Math.round((e.clientX-rect.left)*size.width/rect.width)))
        const y=Math.max(0,Math.min(size.height,Math.round((e.clientY-rect.top)*size.height/rect.height)))
        if(e.type==='pointerdown'){e.currentTarget.setPointerCapture(e.pointerId);anchor.current={x,y};return}
        const p=anchor.current
        if(p&&p.x!==x&&p.y!==y)select({x:Math.min(x,p.x),y:Math.min(y,p.y),width:Math.abs(x-p.x),height:Math.abs(y-p.y)})
    }
    const valid=box.width>0&&box.height>0&&box.x>=0&&box.y>=0&&box.x+box.width<=size.width&&box.y+box.height<=size.height
    async function save(){
        if(!valid||busy)return
        setBusy(true);setError('')
        try{close((await request<{id:number}>(`media/${file.id}/crop`,'POST',box)).data.id)}
        catch(e){setError(e instanceof RequestError&&e.status===422?cropError:(e as Error).message)}finally{setBusy(false)}
    }
    return <Modal open className="media-crop" title={cropLabel} onCancel={()=>{if(!busy)close()}} onOk={save} okText={saveCopy} confirmLoading={busy} okButtonProps={{disabled:!valid}}>
        <p>{cropNote}</p>
        <div style={{position:'relative',width:'fit-content',maxWidth:'100%',overflow:'hidden',touchAction:'none',cursor:'crosshair',margin:'12px auto'}} onPointerDown={draw} onPointerMove={draw} onLostPointerCapture={()=>anchor.current=null}>
            <img draggable={false} alt={file.name} src={`${api}/media/${file.id}`} style={{display:'block',maxWidth:'100%',maxHeight:'42vh'}} onError={()=>setError(cropError)} onLoad={({currentTarget:t})=>{const s={width:t.naturalWidth,height:t.naturalHeight};resize(s);select({...s,x:0,y:0})}}/>
            {valid&&<div style={{position:'absolute',pointerEvents:'none',left:`${100*box.x/size.width}%`,top:`${100*box.y/size.height}%`,width:`${100*box.width/size.width}%`,height:`${100*box.height/size.height}%`,boxShadow:'0 0 0 9999px #0009,inset 0 0 0 1px white'}}/>}
        </div>
        <Space wrap>{(['x','y','width','height'] as const).map((key,i)=>{const label=['X','Y',widthLabel,heightLabel][i];return <label key={key}>{label}<br/><InputNumber aria-label={label} disabled={busy} min={i<2?0:1} precision={0} value={box[key]} onChange={n=>select({...box,[key]:n??0})}/></label>})}</Space>
        {error&&<Alert type="error" title={error}/>}
    </Modal>
}
const [linkLabel,linkNote,minutesLabel,expiresLabel,generateLink]=language==='zh-Hans'?
    ['临时链接','仅已登录且有权下载此文件的用户可用。','有效期（分钟）','到期时间','生成链接']:language==='zh-Hant'?
    ['臨時連結','僅已登入且有權下載此檔案的使用者可用。','有效期（分鐘）','到期時間','產生連結']:
    ['Temporary link','Recipients must sign in and have permission to download this file.','Lifetime (minutes)','Expires','Generate link']
function MediaLink({file,close}:{file:Attachment;close:()=>void}){
    const [minutes,setMinutes]=useState(15)
    const [link,setLink]=useState<{url:string;expires_at:number}>()
    const [busy,setBusy]=useState(false)
    const [error,setError]=useState('')
    async function generate(){
        setBusy(true);setError('');setLink(undefined)
        try{setLink((await request<{url:string;expires_at:number}>(`media/${file.id}/link`,'POST',{minutes})).data)}
        catch(e){setError((e as Error).message)}finally{setBusy(false)}
    }
    const url=link&&new URL(link.url,location.origin).href
    return <Modal open className="media-link" title={linkLabel} onCancel={close} onOk={generate} okText={generateLink} confirmLoading={busy}>
        <Typography.Paragraph style={{overflowWrap:'anywhere'}}>{file.name}</Typography.Paragraph>
        <Space wrap>{minutesLabel}<Select disabled={busy} aria-label={minutesLabel} value={minutes} options={[1,5,15,30,60].map(value=>({value,label:String(value)}))} onChange={v=>{setMinutes(v);setLink(undefined)}}/></Space>
        <p>{linkNote}</p>
        {error&&<Alert type="error" title={error}/>}
        {link&&url&&<><p>{expiresLabel} · {new Date(link.expires_at*1000).toLocaleString()}</p>
            <Typography.Paragraph copyable={{text:url}} style={{overflowWrap:'anywhere'}}><a href={url} download>{url}</a></Typography.Paragraph></>}
    </Modal>
}
const [folderLabel,allFiles,rootFolder,newFolder,renameFolder,removeFolder,moveFiles,moveNote]=language==='zh-Hans'?
    ['目录','全部文件','未归档','新建目录','重命名目录','删除空目录','移动到','只能移入文件所有者的目录。移动不更改下载地址或已发布的图片。']:language==='zh-Hant'?
    ['目錄','全部檔案','未歸檔','新增目錄','重新命名目錄','刪除空目錄','移動至','只能移入檔案擁有者的目錄。移動不會變更下載位址或已發佈的圖片。']:
    ['Folder','All files','Unfiled','New folder','Rename folder','Delete empty folder','Move to','Files can only enter their owner’s folders. Moving keeps downloads and published images intact.']
function Media({abilities,user}:{abilities:string[];user?:number}) {
    const view=abilities.includes('admin.media.view')
    const organize=abilities.includes('admin.media.upload')
    const canDelete=abilities.includes('admin.media.delete')
    const [pending,setPending]=useState<number[]>([])
    const [report,setReport]=useState<UploadItem[]>([])
    const [deleting,setDeleting]=useState<Attachment[]>([])
    const [folders,setFolders]=useState<MediaFolder[]>([])
    const [sharing,share]=useState<Attachment>()
    const [cropping,crop]=useState<Attachment>()
    const [folder,setFolder]=useState(-1)
    const [editing,edit]=useState<MediaFolder|null>()
    const [name,setName]=useState('')
    const [selected,select]=useState<Attachment[]>([])
    const [moving,move]=useState(false)
    const [destination,target]=useState<number>()
    const currentFolder=folders.find(f=>f.id===folder)
    const choices=folders.map(f=>({value:f.id,label:f.user_id===user?f.name:`${f.name} · #${f.user_id}`}))
    const unfiled={value:0,label:rootFolder}
    const canUpload=organize&&(folder<=0||currentFolder?.user_id===user)
    const uploadPolicy=useUploadPolicy(abilities.includes('admin.media.upload'))
    const table = useRef<ActionType>(null)
    const picker = useRef<HTMLInputElement>(null)
    const [busy,setBusy] = useState(false)
    const {message} = App.useApp()
    async function loadFolders(){setFolders((await request<MediaFolder[]>('media/folders')).data)}
    async function loadPending(){setPending((await request<number[]>('media/cleanup')).data)}
    useEffect(()=>{if(view&&canDelete)loadPending().catch(e=>message.error(e.message));else setPending([])},[view,canDelete,abilities.includes('admin.media.manage_all')])
    useEffect(()=>{if(view)loadFolders().catch(e=>message.error(e.message))},[view,abilities.includes('admin.media.manage_all')])
    function openFolder(id:number){setFolder(id);select([])}
    async function organizeFiles(action:'save'|'remove'|'move'){
        if(busy)return
        setBusy(true)
        try{
            if(action==='move'){
                await request(`media/folders/${destination}/move`,'POST',{ids:selected.map(f=>f.id)})
                move(false);select([]);await table.current?.reload()
            }else if(action==='remove'){
                await request(`media/folders/${folder}`,'DELETE');openFolder(-1)
            }else{
                const result=await request<{id:number}>(editing?`media/folders/${editing.id}`:'media/folders',editing?'PUT':'POST',{name:name.trim()})
                edit(undefined);openFolder(result.data.id)
            }
            message.success(rowText.success);await loadFolders()
        }catch(e){message.error((e as Error).message)}finally{setBusy(false)}
    }
    async function removeFiles(ids:number[],action:'single'|'batch'|'retry') {
        if(busy)return
        setBusy(true)
        try {
            const path=action==='retry'?'media/cleanup':action==='batch'?'media':`media/${ids[0]}`
            const result=await request<{pending:number[]}|undefined>(path,action==='retry'?'POST':'DELETE',action==='single'?undefined:{ids})
            if(result.data?.pending.length)message.warning(cleanupNote)
            else message.success(rowText.success)
        }catch(e){message.error((e as Error).message)}finally{
            setDeleting([]);select([]);setBusy(false)
            loadPending().catch(e=>message.error(e.message));table.current?.reload(true)
        }
    }
    async function upload(files:File[]){
        if(busy||!canUpload)return
        if(!files.length||files.length>20){message.warning(fileLimit);return}
        setBusy(true)
        const items:UploadItem[]=files.map(file=>({file}))
        if(files.length>1)setReport(items)
        for(const [i,{file}] of items.entries()){
            try{
                uploadPolicy.check(file)
                const data=new FormData();data.append('file',file)
                const result=await request<{id:number}>(folder>0?`media?folder_id=${folder}`:'media','POST',data)
                items[i]={file,id:result.data.id}
            }catch(e){items[i]={file,error:e instanceof RequestError?e.fields?.file?.[0]??e.message:(e as Error).message}}
            if(files.length>1||items[i].error)setReport([...items])
            else {setReport([]);message.success(rowText.success)}
        }
        setBusy(false);select([]);await table.current?.reload(true)
    }
    if (!abilities.includes('admin.media.view')) return <Alert type="warning" title={directoryLabels.noAccess}/>
    return <>
    {canDelete&&pending.length>0&&<Alert className="pending-media" type="warning" title={`${cleanupNote} (${pending.length})`} action={<Button loading={busy} onClick={()=>removeFiles(pending,'retry')}>{cleanupLabel}</Button>}/>}
    <Modal className="upload-report" open={report.length>0} title={`${uploadReport} (${report.filter(r=>r.id||r.error).length}/${report.length})`} closable={!busy} onCancel={()=>{if(!busy)setReport([])}} footer={<Space wrap>
        {report.some(r=>r.error)&&<Button disabled={busy||!canUpload} onClick={()=>upload(report.filter(r=>r.error).map(r=>r.file))}>{retryFiles}</Button>}
        <Button type="primary" disabled={busy} onClick={()=>setReport([])}>{language==='zh-Hans'?'关闭':language==='zh-Hant'?'關閉':'Close'}</Button>
    </Space>}>
        {report.map(({file,id,error},i)=><p key={i} style={{overflowWrap:'anywhere'}}><bdi>{file.name}</bdi> · <Typography.Text type={error?'danger':id?'success':'secondary'}>{error??(id?`${uploaded} #${id}`:waiting)}</Typography.Text></p>)}
    </Modal>
    <Modal className="delete-media" open={deleting.length>0} title={removeNote} okText={deleteFiles} okButtonProps={{danger:true}} confirmLoading={busy} onCancel={()=>{if(!busy)setDeleting([])}} onOk={()=>removeFiles(deleting.map(f=>f.id),'batch')}>
        {deleting.map(file=><p key={file.id} style={{overflowWrap:'anywhere'}}>#{file.id} · <bdi>{file.name}</bdi></p>)}
    </Modal>
    <Space wrap className="media-folders" style={{marginBottom:12}}>
        <Select aria-label={folderLabel} style={{width:210}} showSearch={{optionFilterProp:'label'}} value={folder} disabled={busy} onChange={openFolder} options={[{value:-1,label:allFiles},unfiled,...choices]}/>
        {organize&&<Button disabled={busy} onClick={()=>{edit(null);setName('')}}>{newFolder}</Button>}
        {organize&&currentFolder&&<Button disabled={busy} onClick={()=>{edit(currentFolder);setName(currentFolder.name)}}>{renameFolder}</Button>}
        {currentFolder&&abilities.includes('admin.media.delete')&&<Popconfirm title={`${removeFolder} · ${currentFolder.name}`} onConfirm={()=>organizeFiles('remove')}><Button disabled={busy} danger>{removeFolder}</Button></Popconfirm>}
        {organize&&<Button disabled={!selected.length||busy} onClick={()=>{target(undefined);move(true)}}>{moveFiles} ({selected.length})</Button>}
        {canDelete&&<Button danger disabled={!selected.length||busy||selected.some(f=>f.references.length>0)} onClick={()=>setDeleting(selected)}>{deleteFiles} ({selected.length})</Button>}
        {canDelete&&selected.some(f=>f.references.length>0)&&<small>{blockedFiles}</small>}
    </Space>
    {sharing&&<MediaLink file={sharing} close={()=>share(undefined)}/>}
    {cropping&&<MediaCrop file={cropping} close={id=>{crop(undefined);if(id){message.success(`${uploaded} #${id}`);table.current?.reload(true)}}}/>}
    <Modal open={editing!==undefined} title={editing?renameFolder:newFolder} confirmLoading={busy} okButtonProps={{disabled:!name.trim()}} onCancel={()=>edit(undefined)} onOk={()=>organizeFiles('save')}>
        <Input aria-label={folderLabel} maxLength={80} value={name} onChange={e=>setName(e.target.value)}/>
    </Modal>
    <Modal open={moving} title={`${moveFiles} (${selected.length})`} confirmLoading={busy} okButtonProps={{disabled:destination===undefined}} onCancel={()=>move(false)} onOk={()=>organizeFiles('move')}>
        <Select style={{width:'100%'}} aria-label={moveFiles} value={destination} onChange={target} options={[unfiled,...choices.filter((_,i)=>selected.every(f=>f.user_id===folders[i].user_id))].filter(o=>selected.some(f=>f.folder_id!==o.value))}/>
        <p>{moveNote}</p>
    </Modal>
    <ProTable<Attachment,{name?:string;type?:string;disk?:string;user_id?:number;usage?:string;start?:string;end?:string}> key={folder} className="media-library" rowKey="id" actionRef={table} search={{labelWidth:'auto',defaultCollapsed:false}} pagination={{pageSize:20,showSizeChanger:false}}
        rowSelection={organize||canDelete?{selectedRowKeys:selected.map(f=>f.id),onChange:(_,rows)=>select(rows)}:false}
        onChange={()=>select([])} onSubmit={()=>select([])} onReset={()=>select([])}
        scroll={{x:'max-content'}} aria-label={listTitles.files} onRequestError={e => message.error(e.message)}
        request={async ({current,name,type,disk,user_id,usage,start,end}) => {
            const query=new URLSearchParams({page:String(current??1)})
            if(folder>=0)query.set('folder_id',String(folder))
            if(name?.trim())query.set('search',name.trim())
            if(type)query.set('type',type)
            if(disk)query.set('disk',disk)
            if(user_id!=null)query.set('user_id',String(user_id))
            if(usage)query.set('usage',usage)
            if(start)query.set('uploaded_from',dayBoundary(start))
            if(end)query.set('uploaded_before',dayBoundary(end,true))
            const result = await request<Attachment[]>(`media?${query}`)
            return {data:result.data,total:result.meta?.total,success:true}
        }} toolBarRender={() => canUpload ? [
            <input hidden key="file" type="file" multiple ref={picker} accept={uploadPolicy.accept} onChange={e => {
                const files = Array.from(e.target.files??[])
                e.target.value = ''
                if (files.length) upload(files)
            }}/>,
            <small key="policy">{uploadPolicy.hint}</small>,
            <Button key="upload" disabled={!uploadPolicy.accept} type="primary" loading={busy} onClick={() => picker.current?.click()}
                onDragOver={e=>e.preventDefault()} onDrop={e=>{
                    e.preventDefault()
                    if(busy||!uploadPolicy.accept)return
                    upload(Array.from(e.dataTransfer.files))
                }}>{dropFile}</Button>
        ] : []} columns={[
            {title:moduleText.file,dataIndex:'name',width:300,render:(name,row)=><Space>{row.mime.startsWith('image/')?<Image width={52} height={38} style={{objectFit:'cover',borderRadius:5}} alt={row.name} src={`${api}/media/${row.id}/thumbnail`} preview={{src:`${api}/media/${row.id}`}}/>:<Icon name="articles"/>}<bdi>{name}</bdi></Space>},
            {title:moduleText.type,dataIndex:'type',hideInTable:true,valueType:'select',valueEnum:{image:images,pdf:'PDF'}},
            {title:folderLabel,dataIndex:'folder_id',search:false,render:(_,row)=>row.folder_id?folders.find(f=>f.id===row.folder_id)?.name??`#${row.folder_id}`:rootFolder},
            {title:moduleText.type,dataIndex:'mime',search:false}, {title:moduleText.bytes,dataIndex:'bytes',search:false},
            {title:moduleText.uploader,dataIndex:'user_id',search:abilities.includes('admin.media.manage_all')?undefined:false,valueType:'digit',fieldProps:{min:1,precision:0,placeholder:'ID'}},
            {title:references,dataIndex:'usage',hideInTable:true,valueType:'select',valueEnum:{used,unused}},
            {title:references,search:false,render:(_,row)=>row.references?.length?row.references.map(ref=><Tag key={ref}>{ref.replace(/^@avatar\./,`${avatarLabel} #`)}</Tag>):<Tag>{unused}</Tag>},
            {title:firstDay,dataIndex:'start',hideInTable:true,fieldProps:{type:'date','aria-label':firstDay}},
            {title:lastDay,dataIndex:'end',hideInTable:true,fieldProps:{type:'date','aria-label':lastDay}},
            {title:dimensionsLabel,dataIndex:'width',search:false,render:(_,row)=>row.width&&row.height?`${row.width} × ${row.height} px`:'—'},
            {title:uploadedAt,dataIndex:'uploaded_at',search:false,render:(_,row)=>row.uploaded_at==null?'—':new Date(row.uploaded_at*1000).toLocaleString()},
            {title:language==='zh-Hans'?'磁盘':language==='zh-Hant'?'磁碟':'Disk',dataIndex:'disk',valueType:'select',valueEnum:{local:'local',s3:'S3'}},
            {title:rowText.actions,valueType:'option',render:(_,row) => <Space>
                <a href={`${api}/media/${row.id}`} download>{moduleText.downloadFile}</a>
                {!!row.conversions?.length&&<Dropdown trigger={['click']} menu={{items:row.conversions.map(format=>({
                    key:format,label:<a download href={`${api}/media/${row.id}/convert/${encodeURIComponent(format)}`}>{format.toUpperCase()}</a>
                }))}}><Button type="link">{language==='zh-Hans'?'转换下载':language==='zh-Hant'?'轉換下載':'Convert'} <DownOutlined/></Button></Dropdown>}
                <Button type="link" onClick={()=>share(row)}>{linkLabel}</Button>
                {organize&&uploadPolicy.accept?.includes('.png')&&row.mime.startsWith('image/')&&<Button type="link" onClick={()=>crop(row)}>{cropLabel}</Button>}
                {canDelete && <Popconfirm title={rowText.deletePrompt} onConfirm={() => removeFiles([row.id],'single')}>
                    <Button type="link" disabled={busy||!!row.references?.length} danger>{rowText.remove}</Button>
                </Popconfirm>}
            </Space>},
        ]}/></>
}



const readAll:Record<typeof language,string>={
    'zh-Hans':'全部标为已读','zh-Hant':'全部標為已讀',en:'Mark all as read',
    ja:'すべて既読にする',ko:'모두 읽음으로 표시',fr:'Tout marquer comme lu',
    de:'Alle als gelesen markieren',es:'Marcar todo como leído',pt:'Marcar tudo como lido',
    it:'Segna tutto come letto',ru:'Отметить все как прочитанные',ar:'تحديد الكل كمقروء',
    hi:'सभी को पढ़ा हुआ चिह्नित करें',id:'Tandai semua telah dibaca',vi:'Đánh dấu tất cả là đã đọc',
    th:'ทำเครื่องหมายว่าอ่านแล้วทั้งหมด',tr:'Tümünü okundu olarak işaretle',nl:'Alles als gelezen markeren',
}

const [sentBy,sentFrom,sentThrough]=language==='zh-Hans'?['发送方','起始日','截止日']:language==='zh-Hant'?['傳送者','起始日','截止日']:['Sender','Sent from','Sent through']
type InboxFilters={type?:string;created_from?:string;created_through?:string}
function Inbox({refresh,menus}:{refresh:()=>void;menus:MenuItem[]}) {
    const [form]=Form.useForm<InboxFilters>()
    const [filters,setFilters]=useState<InboxFilters>({})
    const [detail,setDetail]=useState<Notice>()
    const source=menus.find(item=>item.resource===detail?.resource)
    useEffect(()=>{
        const connected=()=>{void table.current?.reload()}
        window.addEventListener('online',connected)
        return ()=>window.removeEventListener('online',connected)
    },[])
    const [unread,setUnread] = useState(()=>new URLSearchParams(location.search).get('unread')==='1')
    function filter(value:boolean){
        const url=new URL(location.href)
        if(value)url.searchParams.set('unread','1')
        else url.searchParams.delete('unread')
        history.replaceState(history.state,'',url)
        setUnread(value)
    }
    const [busy,setBusy] = useState(false)
    const table = useRef<ActionType>(null)
    const {message} = App.useApp()
    async function mark(row?:Notice) {
        setBusy(true)
        try {
            if(row)await request(`notifications/${row.id}/read`,row.unread ? 'PUT' : 'DELETE')
            else await request('notifications/read','PUT',{})
            await table.current?.reload(unread)
            refresh()
        } catch(e) { message.error((e as Error).message) }
        finally { setBusy(false) }
    }
    return <>
        <Card size="small" style={{marginBottom:12}}>
            <Form form={form} layout="inline" style={{rowGap:12}} onFinish={setFilters}>
                <Form.Item name="type" label={moduleText.type}><Input allowClear aria-label={moduleText.type} maxLength={255} style={{width:168}}/></Form.Item>
                <Form.Item name="created_from" label={sentFrom+' (UTC)'}><Input aria-label={sentFrom} type="date"/></Form.Item>
                <Form.Item name="created_through" label={sentThrough+' (UTC)'}><Input aria-label={sentThrough} type="date"/></Form.Item>
                <Space wrap><Button type="primary" htmlType="submit">{auditApply}</Button>
                    <Button onClick={()=>{form.resetFields();setFilters({})}}>{auditClear}</Button></Space>
            </Form>
        </Card>
        {detail&&<Modal open title={detail.title||moduleText.title} onCancel={()=>setDetail(undefined)} footer={null}>
            <Space orientation="vertical" style={{width:'100%',overflowWrap:'anywhere'}}>
                <Tag>{detail.type}</Tag>
                {detail.sender&&<span>{sentBy} · {detail.sender}</span>}
                <span>{detail.created_at} UTC</span>
                <div style={{whiteSpace:'pre-wrap'}}>{detail.body}</div>
                {source&&<a href={pageUrl(source.resource)}>{source.label}</a>}
            </Space>
        </Modal>}
        <ProTable<Notice> rowKey="id" actionRef={table} search={false} pagination={{pageSize:20,showSizeChanger:false}}
        scroll={{x:'max-content'}} aria-label={listTitles.messages} onRequestError={e => message.error(e.message)}
        params={{unread:Number(unread),...filters}} request={async ({current,unread}) => {
            const query=new URLSearchParams({page:String(current??1),unread:String(unread)})
            for(const [key,value] of Object.entries(filters))if(value?.trim())query.set(key,value.trim())
            const result = await request<Notice[]>(`notifications?${query}`)
            return {data:result.data,total:result.meta?.total,success:true}
        }} toolBarRender={() => [
            <Button key="read-all" disabled={busy} onClick={()=>mark()}>{readAll[language]}</Button>,
            <Space key="filter">{moduleText.unreadOnly}<Switch aria-label={moduleText.unreadOnly} checked={unread} onChange={filter}/></Space>]}
        columns={[
            {title:moduleText.status,render:(_,row) => row.unread ? <Tag color="blue">{moduleText.unread}</Tag> : moduleText.read},
            {title:moduleText.title,dataIndex:'title',width:200,ellipsis:true,render:(_,row)=><Button type="link" style={{maxWidth:'100%'}} onClick={()=>setDetail(row)}>{row.title||rowText.view}</Button>},
            {title:moduleText.type,dataIndex:'type',width:170,ellipsis:true},
            {title:sentBy,dataIndex:'sender',width:120,ellipsis:true},
            {title:moduleText.body,dataIndex:'body',width:360,render:(_,row) => <div style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere'}}>{row.body}</div>},
            {title:`${moduleText.time} (UTC)`,dataIndex:'created_at'},
            {title:rowText.actions,valueType:'option',render:(_,row) => <Button type="link" disabled={busy} onClick={() => mark(row)}>{row.unread ? moduleText.markRead : moduleText.markUnread}</Button>},
        ]}/>
    </>
}

type PageBlock = {title:string} & (
    {type:'text'; body:string} | {type:'statistic'; value:string} | {type:'details'; items:[string,string][]} | {type:'timeline'; items:[string,string][]} |
    {type:'component'; name:string; data:unknown}
)
type CustomPage = {version:1; resource:string; blocks:PageBlock[];tool?:{fields:Field[];form:Schema['form']}}

function PageContent({blocks}: Pick<CustomPage,'blocks'>) {
    return <Space orientation="vertical" style={{width:'100%'}} size="middle">
        {blocks.map((block, index) => <Card key={index}>
            {block.type === 'component' ? <><Typography.Title level={4}>{block.title}</Typography.Title><HostComponent name={block.name} data={block.data}/></> :
             block.type === 'statistic' ? <Statistic title={block.title} value={block.value}/> :
             block.type === 'timeline' ? <section aria-label={block.title}>
                <Typography.Title level={4}>{block.title}</Typography.Title>
                <Timeline items={block.items.map(([event,description],key)=>({key,content:
                    <div style={{overflowWrap:'anywhere'}}><Typography.Text strong>{event}</Typography.Text>
                        <div><Typography.Text type="secondary">{description}</Typography.Text></div>
                    </div>
                }))}/>
             </section> :
             block.type === 'details' ? <Descriptions title={block.title} column={1} items={block.items.map(([label,children],key) => ({key,label,children}))}/> :
             <><Typography.Title level={4}>{block.title}</Typography.Title><Typography.Paragraph style={{whiteSpace:'pre-wrap'}}>{block.body}</Typography.Paragraph></>}
        </Card>)}
    </Space>
}

// 单个模块的渲染错误只影响当前区块。
class WidgetBoundary extends React.Component<{children:React.ReactNode;label:string}> {
    state={failed:false}
    static getDerivedStateFromError(){return {failed:true}}
    render(){
        return this.state.failed?<Alert type="error" title={this.props.label}/>:this.props.children
    }
}

function DashboardWidgets({menus,user}:{menus:MenuItem[];user:number}){
    const widgets=menus.filter(item=>item.dashboard_order!==undefined)
        .sort((a,b)=>a.dashboard_order!-b.dashboard_order!||a.resource.localeCompare(b.resource,'en'))
    return widgets.map(item=><section aria-label={item.label} data-widget={item.resource} key={`${user}:${item.resource}`}>
        <WidgetBoundary label={item.label}>
            <ResourcePage user={user} resource={item.resource} item={item}/>
        </WidgetBoundary>
    </section>)
}

// 独立工具页与记录动作共用输入控件和规则，结果始终由服务端生成。
function ToolPage({schema}:{schema:CustomPage}) {
    const [form]=Form.useForm()
    const [result,setResult]=useState<PageBlock[]>()
    const [busy,setBusy]=useState(false)
    const [error,setError]=useState('')
    const tool=schema.tool
    if(!tool)return <PageContent blocks={schema.blocks}/>
    async function submit(values:Record<string,unknown>) {
        if(!tool||busy)return
        setBusy(true)
        setError('')
        setResult(undefined)
        try {
            const response=await request<PageBlock[]>(`pages/${schema.resource}/submit`,'POST',
                formPayload(values,tool.fields,tool.form))
            setResult(response.data)
        } catch(e) {
            if(e instanceof RequestError&&e.fields) {
                const errors=Object.entries(e.fields).map(([name,errors])=>({name,errors}))
                form.setFields(errors)
                if(errors.length&&form.getFieldInstance(errors[0].name)) {
                    form.scrollToField(errors[0].name,{block:'center',focus:true})
                    return
                }
            }
            setError((e as Error).message)
        } finally {setBusy(false)}
    }
    return <Space orientation="vertical" style={{width:'100%'}}>
        <PageContent blocks={schema.blocks}/>
        <Card>
            <Form form={form} name="tool" layout="vertical" disabled={busy} initialValues={fieldDefaults(tool.fields)}
                onKeyDownCapture={protectComposition} onFinish={submit}
                onValuesChange={()=>{setResult(undefined);setError('')}}>
                {tool.fields.map(f=>fieldInput(f,tool.form))}
                <Button htmlType="submit" type="primary" loading={busy}>{rowText.confirm}</Button>
            </Form>
            {error&&<Alert type="error" title={error}/>}
        </Card>
        {result&&<div role="status"><PageContent blocks={result}/></div>}
    </Space>
}

function ReadFailure({error,area,retry}:{error:Error;area:string;retry:()=>void}) {
    const {status,requestId}=error instanceof RequestError?error:{status:undefined,requestId:undefined}
    const missing=status===404
    const back=history.state?.adminPosition>0
    return <Alert className="read-failure" type={missing?'warning':'error'}
        title={missing?failureText.missing:status?error.message:failureText.offline}
        description={<Space orientation="vertical">
            <span>{area}{status && ` · HTTP ${status}`}</span>
            {requestId && <Typography.Text copyable={{text:requestId}}>{failureText.id} {requestId}</Typography.Text>}
            <Space wrap>
                {back&&<Button onClick={()=>history.back()}>{failureText.back}</Button>}
                <Button href={pageUrl('')}>{text.home}</Button>
                {!missing && status!==403 && <Button type="primary" onClick={retry}>{text.retry}</Button>}
            </Space>
        </Space>}/>
}

function ResourcePage({resource,user,item}:{resource:string;user:number;item?:MenuItem}) {
    const [schema,setSchema]=useState<Schema|CustomPage>()
    const [error,setError]=useState<Error>()
    const [revision,reload]=useState(0)
    function refreshSchema() {
        setError(undefined)
        reload(n=>n+1)
    }
    useEffect(()=>{
        let active=true
        request<Schema|CustomPage>(`schemas/${resource}`).then(({data})=>{
            if(active)setSchema(data)
        }).catch(e=>{
            if(active){setSchema(undefined);setError(e)}
        })
        return ()=>{active=false}
    },[resource,revision])
    if(error)return <ReadFailure error={error} area={item?.label??resource} retry={refreshSchema}/>
    if(!schema)return <Spin delay={200}/>
    if('blocks' in schema)return <ToolPage key={schema.resource} schema={schema}/>
    return <ResourceTable refreshSchema={refreshSchema} key={user+'.'+schema.resource} schema={item?.personal_tasks?{...schema,fields:taskFields(schema.fields)}:schema} user={user}
        title={item?.personal_tasks?listTitles.tasks:item?resourceTitle(item.label):rowText.records}/>
}

function Dashboard({prefs,passwordPath,refreshSession,register,factors,apiTokens,profileAvailable}:{profileAvailable:boolean;apiTokens?:string;factors?:FactorRoutes;prefs:PreferencesState;passwordPath?:string;refreshSession:()=>Promise<void>;register?:HostMethods['register']}) {
    const [resource,setResource]=useState<string>(()=>history.state?.adminPage??initialResource)
    const [revision,setRevision]=useState(0)
    const [favorites,setFavorites]=useState<string[]>([])
    const pages=useRef(new Map<string,{url:string;scroll:number;grid?:boolean}>())
    const pageStorage=useRef('')
    function forget(key:string){
        pages.current.delete(key)
        if(pageStorage.current)persistPages(pageStorage.current,pages.current)
    }
    const [pending]=useState(()=>new Set<React.RefObject<boolean>>())
    const position=useRef<number>(history.state?.adminPosition??0)
    function mayLeave() {
        return ![...pending].some(ref=>ref.current)||window.confirm(discardMessage)
    }
    function remember(){
        if(new URLSearchParams(location.search).has('edit'))return
        pages.current.set(resource,{url:location.pathname+location.search,scroll:window.scrollY,grid:history.state?.adminGrid===resource})
        if(pageStorage.current)persistPages(pageStorage.current,pages.current)
    }
    function refreshPage(){
        if(new URLSearchParams(location.search).has('edit'))return location.reload()
        if(!mayLeave())return
        remember();setRevision(v=>v+1)
    }
    React.useLayoutEffect(()=>{
        const saved=pages.current.get(resource)
        if(!saved?.scroll)return
        // 异步表格撑开页面后再恢复位置；用户主动滚动时立即让出控制。
        const observer=new ResizeObserver(()=>{
            window.scrollTo(0,saved.scroll)
            if(Math.abs(window.scrollY-saved.scroll)<2)stop()
        })
        const stop=()=>{observer.disconnect();window.removeEventListener('wheel',stop);window.removeEventListener('touchstart',stop);clearTimeout(timer)}
        const timer=setTimeout(stop,3000)
        window.addEventListener('wheel',stop);window.addEventListener('touchstart',stop)
        observer.observe(document.body)
        return stop
    },[resource,revision])
    const {token}=theme.useToken()
    const appearance = React.useContext(Appearance)
    const desktop = Grid.useBreakpoint().lg
    const [user, setUser] = useState<number>()
    const {setOwner}=appearance
    React.useLayoutEffect(()=>{
        setOwner(user)
        return ()=>setOwner(undefined)
    },[user,setOwner])
    const scope=user===undefined?undefined:`${adminHome}.${user}`
    const [collapsed,setCollapsed]=useAppearancePreference('compact',scope,'0')
    const compact=collapsed==='1'
    const [show,setShow] = useState(false)
    const [profile,setProfile]=useState<Account>()
    const [inbox,setInbox]=useState<{items:Notice[];total:number;error?:string;loading?:boolean}>({items:[],total:0,loading:true})
    const inboxRequest=useRef(0)
    function toggle(){
        if(!desktop){setShow(!show);return}
        setCollapsed(compact?'0':'1')
    }
    async function fetchAccount(){
        try{setProfile((await request<Account>('me/profile')).data)}catch{setProfile(undefined)}
    }
    async function refreshInbox(){
        const id=++inboxRequest.current
        if(!menus?.some(m=>m.resource==='notifications'))return setInbox({items:[],total:0})
        setInbox(previous=>({...previous,loading:true,error:undefined}))
        try{
            const r=await request<Notice[]>('notifications?unread=1')
            if(id===inboxRequest.current)setInbox({items:r.data,total:r.meta?.total??0})
        }catch(e){if(id===inboxRequest.current)setInbox({items:[],total:0,error:(e as Error).message||text.retry})}
    }
    const [layout,setLayout]=useAppearancePreference('layout',scope,'')
    const override=layoutOptions.some(([key])=>key===layout)?layout:''
    const [menus, setMenus] = useState<MenuItem[]>()
    const [menuDepth,setMenuDepth]=useState(4)
    const [abilities, setAbilities] = useState<string[]>()
    const [policy,setPolicy]=useState<PasswordPolicy>({password_min:6,password_composition:'length'})
    const [personalActivity,setPersonalActivity]=useState(false)
    const [managesScopes,setManagesScopes]=useState(false)
    const [metadata,setMetadata]=useState<PermissionLabels>({})
    const [error, setError] = useState<Error>()
    useEffect(()=>{
        const connected=()=>{void refreshInbox()}
        connected()
        window.addEventListener('online',connected)
        return ()=>window.removeEventListener('online',connected)
    },[menus])
    useEffect(()=>{if(profileAvailable)void fetchAccount();else setProfile(undefined)},[profileAvailable])
    function applyMenus(list:Result<MenuItem[]>){
        setMenus(list.data)
        setMenuDepth(list.menu_depth??4)
    }
    async function loadMenus() { applyMenus(await request<MenuItem[]>('menus?pages=1')) }
    useEffect(() => {
        let active=true
        // 切页时后台复核权限，未返回前保持导航稳定。
        Promise.all([request<MenuItem[]>('menus?pages=1'),request<PasswordPolicy & {id:number; abilities:string[];permission_labels:PermissionLabels;manages_scopes:boolean;personal_activity:boolean}>('me')])
            .then(([list,{data}])=>{
                if(!active)return
                if(user!==undefined && user!==data.id)return location.reload()
                setPersonalActivity(data.personal_activity);setManagesScopes(data.manages_scopes);setPolicy({password_min:data.password_min??6,password_composition:data.password_composition??'length'})
                const allowed=navigationFor(list.data,data.abilities,passwordPath,data.personal_activity)
                const keys=new Set(allowed.map(item=>item.resource))
                if(!pageStorage.current){
                    pageStorage.current='openrust.admin.grids.'+adminHome+'.'+data.id
                    restorePages(pageStorage.current,pages.current,keys,resource,pageUrl)
                }
                for(const key of pages.current.keys())if(key&&!keys.has(key))pages.current.delete(key)
                persistPages(pageStorage.current,pages.current)
                setError(undefined);applyMenus(list);setUser(data.id);setAbilities(data.abilities);setMetadata(data.permission_labels??{})
            }).catch(e=>{
                if(!active)return
                setError(e)
                if(e.status===403)refreshSession().catch(err=>{if(active)setError(err)})
            })
        return ()=>{active=false}
    },[resource,revision])
    useEffect(()=>{
        const restore=()=>{
            const index=history.state?.adminPosition??0
            if(index===position.current)return
            // 浏览器已切换历史项。取消时原路返回，保留原表单实例和输入。
            if(!mayLeave())return history.go(position.current-index)
            position.current=index
            setShow(false)
            setResource(history.state?.adminPage??initialResource)
        }
        window.addEventListener('popstate',restore)
        return ()=>window.removeEventListener('popstate',restore)
    }, [])
    const navigation=navigationFor(menus??[],abilities??[],passwordPath,personalActivity)
    const full=abilities?.includes('admin.menus.manage')===true
    const home={resource:'',label:nav.consoleLabel}
    // 页面别名与摆放位置分离。改到自定义目录后，旧书签仍定位到获准访问的同一页面。
    const moved=new Set(menus?.filter(item=>item.group||item.subgroups?.length).map(item=>item.resource))
    const directory=full?resolveCatalog([home,...navigation.filter(item=>!moved.has(item.resource))]):[]
    const slots=directory.flatMap(g=>g.sections.flatMap(s=>s.pages))
    const slot=slots.find(p=>p.item.resource===resource)
    const target=full&&resource.startsWith('@page-')
        ?resolveCatalog([home,...navigation]).flatMap(g=>g.sections.flatMap(s=>s.pages)).find(p=>p.key===resource)?.item.resource
        :undefined
    React.useLayoutEffect(()=>{
        if(target===undefined)return
        history.replaceState({...history.state,adminPage:target},'',pageUrl(target))
        setResource(target)
    },[target])
    function navigate(key:string,target?:string){
        const href=navigation.find(item=>item.resource===key)?.href
        if(href){
            window.open(href,'_blank','noopener,noreferrer')
            setShow(false)
            return
        }
        // 独立编辑页交给浏览器处理未保存内容的离开确认。
        if(new URLSearchParams(location.search).has('edit'))return location.assign(pageUrl(key))
        setShow(false)
        if(key===resource||!mayLeave())return
        remember()
        if(target)forget(key)
        history.pushState({adminPage:key,adminPosition:++position.current},'',target??pages.current.get(key)?.url??pageUrl(key))
        setResource(key)
        window.scrollTo(0,0)
    }
    function follow(event:React.MouseEvent){
        if(event.defaultPrevented||event.button!==0||event.ctrlKey||event.metaKey||event.shiftKey||event.altKey)return
        const link=(event.target as Element).closest('a')
        if(!link||link.target||link.hasAttribute('download'))return
        const href=link.getAttribute('href')
        const key=href===pageUrl('')?'':navigation.find(item=>pageUrl(item.resource)===href)?.resource
        if(key===undefined)return
        event.preventDefault()
        navigate(key)
    }
    const current=navigation.find(item=>item.resource===resource)
    const inspector=inspectors.find(i=>i.resource===resource)
    const accountItems=navigation.filter(item=>item.personal&&!['@profile','@password','@preferences','notifications'].includes(item.resource))
    if(apiTokens&&!navigation.some(item=>item.href===apiTokens)){
        const label=language==='zh-Hans'?'个人访问令牌':language==='zh-Hant'?'個人存取權杖':'Personal access tokens'
        accountItems.push({resource:'@api-tokens',label,href:apiTokens})
    }
    const placed=new Map(slots.map(p=>[p.item.resource,p.group]))
    const activeGroup=placed.get(resource)??(current?.personal?text.home:current?.group??text.home)
    const subgroups=current?.personal?undefined:current?.subgroups
    const [expanded,setExpanded]=useState<string[]>([])
    React.useLayoutEffect(()=>{
        if(!menus||!abilities)return
        const path=subgroups??[]
        const required=[`group:${activeGroup}`,...path.map((_,i)=>branchKey(activeGroup,path.slice(0,i+1)))]
        setExpanded(keys=>[...new Set([...keys,...required])])
    },[activeGroup,subgroups,desktop,compact,!!menus,!!abilities])
    const groups=new Map<string,MenuItem[]>(full?[]:[[text.home,[home]]])
    for(const item of navigation){
        if(item.personal||placed.has(item.resource))continue
        const group=item.group??nav.content
        if(!groups.has(group))groups.set(group,[])
        groups.get(group)!.push(item)
    }
    const link=(item:MenuItem)=>({key:item.resource||homeTab,icon:<Icon name={item.options?.icon??item.resource}/>,label:<a href={item.href??pageUrl(item.resource)} target={item.href?"_blank":undefined} rel={item.href?"noopener noreferrer":undefined}>{item.label}</a>})
    type Entry=NonNullable<MenuProps['items']>[number]
    const nested=(group:string,rows:MenuItem[])=>branches<Entry>(group,rows,link,(key,label,children)=>({key,label,children}))
    const items=directory.map(g=>{
        const extra=groups.get(g.name)??[]
        groups.delete(g.name)
        const first=g.sections[0].pages[0].item
        const sections=g.sections.map(s=>({type:'group' as const,key:`section:${g.name}:${s.name}`,label:s.name,children:s.pages.map(p=>link(p.item))}))
        return {key:`group:${g.name}`,icon:<Icon name={g.icon}/>,label:g.name,first:first?.resource,children:[...sections,...nested(g.name,extra)]}
    })
    for(const [group,children] of groups)items.push({key:`group:${group}`,icon:<Icon name={children[0].resource}/>,label:group,first:children[0].resource,children:nested(group,children)})
    const siteLayout=root.dataset.layout||'side'
    const mixed=desktop&&(override||siteLayout)==='mixed'
    const top=desktop&&(override||siteLayout)==='top'
    // Menu.ItemGroup 会阻止点击冒泡到 Layout。直接处理菜单选项，也覆盖整行和键盘激活。
    const selectMenu:MenuProps['onClick']=({key,domEvent:e})=>{
        if(e.defaultPrevented||e.ctrlKey||e.metaKey||e.shiftKey||e.altKey||('button' in e&&e.button!==0))return
        const destination=key===homeTab?'':key.startsWith('group:')?items.find(item=>item.key===key)?.first:key
        if(destination===undefined)return
        e.preventDefault()
        navigate(destination)
    }
    const light=prefs.rail==='light'
    const brand=<a className="brand" href={pageUrl('')}><BrandMark/><span>{document.title}</span></a>
    const sidebar=<>
        {brand}
        <ConfigProvider theme={{components:{Menu:{iconSize:token.fontSizeLG,iconMarginInlineEnd:token.marginXS}}}}>
            <Menu onClick={selectMenu} theme={light?'light':'dark'} mode="inline" inlineIndent={token.fontSizeLG+token.marginXS} openKeys={desktop&&compact?undefined:expanded} onOpenChange={keys=>{if(!desktop||!compact)setExpanded(keys)}} selectedKeys={[resource||homeTab]} items={mixed?items.find(item=>item.label===activeGroup)?.children:items}/>
        </ConfigProvider>
    </>
    return <Layout onClick={follow} className={`shell ${light?"light-rail":""} ${top?"top-layout":""}`} style={{ minHeight: '100dvh' }}>
        {!top&&<Layout.Sider className="rail" collapsible trigger={null} collapsed={desktop?compact:true} collapsedWidth={desktop?64:0} width={220}>
            {desktop&&sidebar}
        </Layout.Sider>}
        {!desktop&&<Drawer className={`nav-drawer ${light?"light-rail":""}`} open={show} onClose={()=>setShow(false)} placement={document.dir==='rtl'?'right':'left'} size={260} closable={false}>{sidebar}</Drawer>}
        <div className="workspace">
            {root.dataset.watermark==='true'&&user!==undefined&&<div aria-hidden className="account-watermark" style={{position:'fixed',inset:0,pointerEvents:'none',zIndex:99}}>
                <Watermark inherit={false} content={`ID #${user}`} font={{color:appearance.dark?'rgba(255,255,255,.10)':'rgba(0,0,0,.08)'}} style={{height:'100%'}}/>
            </div>}
            <PageProgress label={current?.label ?? nav.consoleLabel}/>
            <header><div className="crumbs">
                {top?brand:<Button type="text" aria-label={ui.toggle} disabled={desktop&&user===undefined} icon={desktop&&!compact?<MenuFoldOutlined/>:<MenuUnfoldOutlined/>} onClick={toggle}/>}
                {top||mixed?<Menu onClick={selectMenu} mode="horizontal" selectedKeys={[mixed?`group:${activeGroup}`:resource||homeTab]} items={mixed?items.map(item=>item.first===undefined?item:{key:item.key,label:<a href={pageUrl(item.first)}>{item.label}</a>}):items}/>:prefs.crumbs==='1'&&<Breadcrumb items={[{title:nav.home,href:resource ? pageUrl('') : undefined},
                ...(activeGroup!==text.home ? [{title:activeGroup}] : []), ...(subgroups??[]).map(title=>({title})), ...(slot&&resource ? [{title:slot.section}] : []), ...(resource ? [{title:current?.label ?? resource}] : [])]}/>}</div>
                <div className="tools">
                    {user!==undefined&&<Toolbar scope={`${adminHome}.${user}`} current={resource} onFavorites={setFavorites} navigation={navigation} link={pageUrl} navigate={navigate} unread={inbox.total} dark={appearance.dark} switchTheme={appearance.toggle} clearLocale={clearLocale}/>}
                    <AccountMenu showProfile={profileAvailable||!!factors} user={profile} passwordPath={passwordPath} items={accountItems}/>
                </div>
            </header>
            {prefs.tabs==='1'&&<div className="page-tabs">{menus && user !== undefined && <PageTabs menus={navigation} user={user} resource={resource} navigate={navigate} refresh={refreshPage} forget={forget}/>}</div>}
            <PendingForms.Provider value={pending}>
            <main key={`${resource}:${revision}`} className="page-body" aria-label={current?.label??nav.consoleLabel}>
            {error ? <ReadFailure area={nav.consoleLabel} error={error} retry={()=>setRevision(n=>n+1)}/> : resource.startsWith('@page-') ? !abilities||target!==undefined ? <Skeleton active/> : <Alert type="warning" title={directoryLabels.noAccess}/> :
                resource === 'transfers' && abilities ? <Transfers request={request} status={batchStatus} save={downloadSheet}/> :
                resource === 'send-message' && abilities ? abilities.includes('admin.messages.dispatch') ? <SendMessage request={request}/> : <Alert type="warning" title={directoryLabels.noAccess}/> :
                resource === 'deliveries' && abilities ? abilities.includes('admin.messages.dispatch') ? <Deliveries request={request}/> : <Alert type="warning" title={directoryLabels.noAccess}/> :
                resource === 'message-templates' && abilities ? abilities.includes('admin.messages.manage') ? <MessageTemplates request={request} abilities={abilities}/> : <Alert type="warning" title={directoryLabels.noAccess}/> :
                resource === 'announcements' && abilities ? abilities.includes('admin.announcements.manage') ? <Announcements request={request}/> : <Alert type="warning" title={directoryLabels.noAccess}/> :
                resource === 'team-tasks' && abilities ? <TeamTasks request={request} canDispatch={abilities.includes('admin.tasks.dispatch')}/> :
                resource === 'notifications' ? <Inbox refresh={refreshInbox} menus={navigation}/> : resource === 'media' && abilities ? <Media abilities={abilities} user={user}/> : resource === '@mail' ? <Settings mail/> : resource === '@features' ? <Settings flags abilities={abilities}/> : resource === '@parameters' ? <Settings parameters abilities={abilities}/> : resource === '@uploads' ? <Settings uploads/> : resource === '@security' ? <Settings security/> : resource === '@website' ? <Settings website abilities={abilities}/> : resource === 'settings' ? <Settings abilities={abilities}/> : resource === '@risks' && abilities ? abilities.includes('admin.audit.view') ? <RiskPanel inline request={request} canRespond={abilities.includes('admin.audit.respond')}/> : <Alert type="warning" title={directoryLabels.noAccess}/> :
                resource === '@exceptions' && abilities ? abilities.includes('admin.audit.view')&&abilities.includes('admin.exceptions.view')? <ExceptionPanel inline request={request} boundary={dayBoundary} trace={abilities.includes('admin.exceptions.trace')} resolve={abilities.includes('admin.exceptions.resolve')}/> : <Alert type="warning" title={directoryLabels.noAccess}/> :
                ['audit','@logins','@recent'].includes(resource) && user!==undefined && abilities ?
                (resource==='@recent'?personalActivity:abilities.includes('admin.audit.view')) ? <AuditLog abilities={abilities??[]} canRespond={!!abilities?.includes('admin.audit.respond')} exportable={!!abilities?.includes('admin.audit.export')} key={resource+':'+user} menus={navigation} resource={resource}/> : <Alert type="warning" title={directoryLabels.noAccess}/> : resource === 'menus' && abilities ?
                !abilities.includes('admin.menus.manage') ? <Alert type="warning" title={directoryLabels.noAccess}/> : menus?.length ? <MenuEditor depth={menuDepth} abilities={abilities} key={JSON.stringify(menus)} request={request} menus={menus.filter(item=>!item.personal)} reload={loadMenus}/> : <Spin/> :
                ['organization','@companies','@positions','@assignments'].includes(resource) && abilities ? <Organization initial={resource==='@companies'?'companies':resource==='@positions'?'positions':resource==='@assignments'?'users':'departments'} request={request} navigate={navigate}/> :
                inspector&&abilities ? abilities.includes(inspector.ability) ? <Inspector docsUrl={pageUrl('@api-docs')} generatorUrl={pageUrl('@generator')} request={request} item={inspector} abilities={abilities}/> : <Alert type="warning" title={directoryLabels.noAccess}/> :
                (resource==='@dictionary-types'||resource==='@dictionary-items')&&abilities ? abilities.includes('admin.dictionaries.manage')?<Dictionaries entries={resource==='@dictionary-items'} request={request} link={pageUrl} navigate={navigate}/>:<Alert type="warning" title={directoryLabels.noAccess}/> :
                resource === '@groups' && abilities ? abilities.includes('admin.users.manage') ? <UserGroups request={request} organization={abilities.includes('admin.organization.manage')}/> : <Alert type="warning" title={directoryLabels.noAccess}/> :
                resource === '@scopes' && abilities ? managesScopes ? <DataScopes request={request}/> : <Alert type="warning" title={directoryLabels.noAccess}/> :
                resource === '@permissions' && abilities ? <Roles matrix abilities={abilities} request={request} metadata={metadata}/> :
                resource === '@preferences' && user!==undefined ? <Preferences scope={`${adminHome}.${user}`} prefs={{...prefs,layout:override,setLayout,expand:()=>setCollapsed('0')}} primary={primary} siteLayout={siteLayout}/> :
                resource === '@devices' && passwordPath==='me/password' ? <DeviceList/> :
                resource === '@password' ? passwordPath ? <ChangePassword policy={policy} path={passwordPath} register={register}/> : <Alert type="warning" title={directoryLabels.noAccess}/> :
                resource === '@profile' ? <>{profileAvailable?<Profile refresh={fetchAccount} metadata={metadata}/>:!factors&&<Alert type="warning" title={directoryLabels.noAccess}/>}{factors&&<TwoFactor routes={factors} send={request}/>}</> :
                ['@members','@member-sessions'].includes(resource) && abilities ? abilities.includes('admin.users.manage')&&(resource==='@members'||abilities.includes('admin.sessions.view')) ? <MemberDirectory focusDevices={resource==='@member-sessions'} avatarUrl={avatarUrl} devices={member=><DeviceList member={member}/>} policy={policy} request={request} download={ids=>downloadSheet('roles/members/export','members',{ids})}/> : <Alert type="warning" title={directoryLabels.noAccess}/> :
                resource === 'roles' && abilities ? <Roles abilities={abilities} request={request} metadata={metadata} managesScopes={managesScopes}/> :
                resource && resource!=='@overview' ? user===undefined||resource.startsWith('@')||['roles','menus','audit','media','organization'].includes(resource) ? <Spin delay={200}/> : <ResourcePage key={user+'.'+resource} resource={resource} user={user} item={current}/> :
                menus && abilities && user!==undefined ? <><Overview user={user} abilities={abilities} scope={`${adminHome}.${user}`} navigate={navigate} favorites={favorites} statsOnly={resource==='@overview'} name={profile?.name??''} request={request} link={pageUrl} navigation={navigation} inbox={inbox} reload={refreshInbox}/>{!resource&&<DashboardWidgets user={user} menus={menus.filter(m=>navigation.some(i=>i.resource===m.resource))}/>}</> : <Skeleton active/>}
            </main>
            </PendingForms.Provider>
        </div>
    </Layout>
}

const primary=root.dataset.primary||'#1677ff'
function Shell() {
    const [owner,setOwner]=useState<number>()
    const scope=owner===undefined?undefined:`${adminHome}.${owner}`
    const [mode,setMode]=useAppearancePreference('theme',scope,'system')
    const [accent,setAccent]=useAppearancePreference('accent',scope,primary)
    const [rail,setRail]=useAppearancePreference('rail',scope,'dark')
    const [tabs,setTabs]=useAppearancePreference('tabs',scope,'1')
    const [crumbs,setCrumbs]=useAppearancePreference('crumbs',scope,'1')
    const [systemDark,setSystemDark]=useState(()=>matchMedia('(prefers-color-scheme: dark)').matches)
    useEffect(()=>{
        const media=matchMedia('(prefers-color-scheme: dark)')
        const apply=()=>setSystemDark(media.matches)
        media.addEventListener('change',apply)
        return ()=>media.removeEventListener('change',apply)
    },[])
    const dark=mode==='system'?systemDark:mode==='dark'
    const brandColor=/^#[a-f0-9]{6}$/i.test(accent)?accent:primary
    const readable=accentText(brandColor,dark).color
    const toggle=()=>setMode(dark?'light':'dark')
    const prefs={mode,setMode,accent,setAccent,rail,setRail,tabs,setTabs,crumbs,setCrumbs}
    return <Appearance.Provider value={{dark,toggle,setOwner}}><ConfigProvider button={{autoInsertSpace:false}} locale={locale} direction={document.dir === 'rtl' ? 'rtl' : 'ltr'} theme={{algorithm:dark ? theme.darkAlgorithm : theme.defaultAlgorithm,
        token:{colorPrimary:brandColor,colorLink:readable,borderRadius:6,fontFamily:'Inter, -apple-system, BlinkMacSystemFont, "PingFang SC", "Microsoft YaHei", sans-serif',controlHeight:35},
        components:{Card:{headerHeight:55},Menu:{darkItemBg:'#001529',darkSubMenuItemBg:'#000c17',darkItemSelectedBg:brandColor,darkItemSelectedColor:luminance(brandColor)>.179?'#000':'#fff',darkItemColor:'#bfccdd',itemHeight:40,itemMarginBlock:3}}}}>
        <App style={{'--accent':brandColor,'--accent-text':readable} as React.CSSProperties} className={dark ? 'dark' : undefined}><Admin prefs={prefs}/></App>
    </ConfigProvider></Appearance.Provider>
}

createRoot(root).render(<Shell/>)
