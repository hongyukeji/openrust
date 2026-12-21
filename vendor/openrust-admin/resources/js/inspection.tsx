import { useEffect, useState } from 'react'
import { Alert, Button, Card, Descriptions, Popconfirm, Select, Space, Table, Tag, Typography } from 'antd'
import { ReloadOutlined } from '@ant-design/icons'
import { language, rowText, text } from './languages'
import type { Request } from './roles'
import {ExtensionCatalog} from './extensions'
import {consoleLabel} from './api_console'
import { DeveloperCatalog, docsLabel } from './developer'
import { SchemaBrowser, schemaLabel } from './schema'
import { Generator, generatorLabel } from './generator'
import { Operations, operations } from './operations'
import { Jobs, opsWords as w, dateTime } from './jobs'

const words: Record<typeof language,[string,string,string,string,string,string,string,string]> = {
    'zh-Hans':['系统监控','系统信息','缓存状态','开发工具','路由查看','扩展查看','路由缓存','配置缓存'],
    'zh-Hant':['系統監控','系統資訊','快取狀態','開發工具','路由檢視','擴充套件','路由快取','設定快取'],
    en:['Monitoring','System information','Cache status','Developer tools','Routes','Packages','Route cache','Configuration cache'],
    ja:['監視','システム情報','キャッシュ状態','開発ツール','ルート','パッケージ','ルートキャッシュ','設定キャッシュ'],
    ko:['모니터링','시스템 정보','캐시 상태','개발 도구','라우트','패키지','라우트 캐시','설정 캐시'],
    fr:['Supervision','Informations système','État du cache','Développement','Routes','Paquets','Cache des routes','Cache de configuration'],
    de:['Überwachung','Systeminformationen','Cache-Status','Entwicklerwerkzeuge','Routen','Pakete','Routen-Cache','Konfigurations-Cache'],
    es:['Supervisión','Información del sistema','Estado de caché','Desarrollo','Rutas','Paquetes','Caché de rutas','Caché de configuración'],
    pt:['Monitorização','Informações do sistema','Estado do cache','Desenvolvimento','Rotas','Pacotes','Cache de rotas','Cache de configuração'],
    it:['Monitoraggio','Informazioni di sistema','Stato cache','Sviluppo','Rotte','Pacchetti','Cache delle rotte','Cache configurazione'],
    ru:['Мониторинг','Сведения о системе','Состояние кеша','Разработка','Маршруты','Пакеты','Кеш маршрутов','Кеш настроек'],
    ar:['المراقبة','معلومات النظام','حالة التخزين المؤقت','أدوات التطوير','المسارات','الحزم','ذاكرة المسارات','ذاكرة الإعدادات'],
    hi:['निगरानी','सिस्टम जानकारी','कैश स्थिति','डेवलपर टूल','रूट','पैकेज','रूट कैश','कॉन्फ़िगरेशन कैश'],
    id:['Pemantauan','Informasi sistem','Status cache','Alat pengembang','Rute','Paket','Cache rute','Cache konfigurasi'],
    vi:['Giám sát','Thông tin hệ thống','Trạng thái bộ nhớ đệm','Công cụ phát triển','Tuyến','Gói','Bộ nhớ đệm tuyến','Bộ nhớ đệm cấu hình'],
    th:['การตรวจสอบ','ข้อมูลระบบ','สถานะแคช','เครื่องมือพัฒนา','เส้นทาง','แพ็กเกจ','แคชเส้นทาง','แคชการตั้งค่า'],
    tr:['İzleme','Sistem bilgileri','Önbellek durumu','Geliştirici araçları','Rotalar','Paketler','Rota önbelleği','Yapılandırma önbelleği'],
    nl:['Bewaking','Systeeminformatie','Cachestatus','Ontwikkeltools','Routes','Pakketten','Routecache','Configuratiecache'],
}
const [monitor,system,cache,tools,routes,packages,routeCache,configCache]=words[language]
type CacheReport={store:string;configured_driver:string|null;probe:{status:string;ms:number};hit_rate:number|null;configuration_cached:boolean;routes_cached:boolean;scopes:string[];locks:string[]}
const cacheText=language==='zh-Hans'?['缓存仓储','命中率','失效','已失效','已登记范围']:language==='zh-Hant'?['快取儲存區','命中率','失效','已失效','已登記範圍']:['Store','Hit rate','Invalidate','Invalidated','Registered scopes']
const lockText=language==='zh-Hans'?['锁状态','已锁定','未锁定']:language==='zh-Hant'?['鎖定狀態','已鎖定','未鎖定']:['Lock status','Locked','Unlocked']
function LockState({request,scope}:{request:Request;scope:string}){
    const [value,setValue]=useState('')
    const [busy,setBusy]=useState(false)
    async function check(){
        setBusy(true);setValue('')
        try{
            const {data}=await request<{locked:boolean}>(`dashboard/cache/${scope}/lock`)
            setValue(lockText[data.locked?1:2])
        }catch(e){setValue((e as Error).message)}
        finally{setBusy(false)}
    }
    return <Space wrap><Button loading={busy} onClick={check}>{scope}</Button><span role="status">{value}</span></Space>
}
function CachePanel({request,abilities}:{request:Request;abilities:string[]}){
    const [report,setReport]=useState<CacheReport>()
    const [error,setError]=useState('')
    const [busy,setBusy]=useState('')
    const [revision,refresh]=useState(0)
    const [done,setDone]=useState('')
    useEffect(()=>{
        let active=true
        setError('')
        setReport(undefined)
        request<CacheReport>('dashboard/cache').then(r=>{if(active)setReport(r.data)}).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[request,revision])
    async function invalidate(scope:string){
        setBusy(scope);setError('');setDone('')
        try{
            await request(`dashboard/cache/${encodeURIComponent(scope)}/invalidate`,'POST',{})
            setDone(scope);refresh(v=>v+1)
        }catch(e){setError((e as Error).message)}
        finally{setBusy('')}
    }
    const status=(enabled:boolean)=><Tag color={enabled?'success':'default'}>{enabled?rowText.yes:rowText.no}</Tag>
    return <Card title={cache} loading={!report&&!error} extra={<Button icon={<ReloadOutlined/>} disabled={!!busy} aria-label={text.refresh} onClick={()=>{setDone('');refresh(v=>v+1)}}/>}>
        {error&&<Alert type="error" title={error}/>}
        {done&&<Alert type="success" title={cacheText[3]+' · '+done}/>}
        {report&&<Descriptions bordered column={{xs:1,md:2}} items={[
            {label:cacheText[0],children:<Space>{report.store}{report.configured_driver&&report.configured_driver!==report.store&&<Tag>{report.configured_driver}</Tag>}</Space>},
            {label:w.health,children:<Tag color={report.probe.status==='ok'?'green':'red'}>{report.probe.status} · {report.probe.ms} ms</Tag>},
            {label:cacheText[1],children:report.hit_rate==null?w.unavailable:`${report.hit_rate}%`},
            {label:configCache,children:status(report.configuration_cached)},
            {label:routeCache,children:status(report.routes_cached)},
            {label:lockText[0],children:report.locks.length?<Space orientation="vertical">{report.locks.map(scope=><LockState key={scope} scope={scope} request={request}/>)}</Space>:'—'},
            {label:cacheText[4],children:report.scopes.length?<Space orientation="vertical">{report.scopes.map(scope=><Space wrap key={scope}>
                <code>{scope}</code>
                {abilities.includes('admin.cache.invalidate')&&<Popconfirm title={cacheText[2]+' · '+scope+'?'} onConfirm={()=>invalidate(scope)}><Button danger disabled={!!busy} loading={busy===scope}>{cacheText[2]}</Button></Popconfirm>}
            </Space>)}</Space>:'—'}
        ]}/>}
    </Card>
}

export const inspectionLabels:Record<string,string>={
    'admin.generator.view':generatorLabel,
    'admin.docs.view':docsLabel,
    'admin.console.view':consoleLabel,
    'admin.routes.inspect':routes+' · '+docsLabel,
    'admin.schema.view':schemaLabel,
    'admin.cache.invalidate':cache+' · '+cacheText[2],
    'admin.system.view':system,'admin.routes.view':routes,'admin.packages.view':packages,
    'admin.queue.view':operations.queue,'admin.queue.control':operations.queue+' · '+operations.control,
    'admin.workers.restart':w.restart,
    'admin.failures.view':w.failures,'admin.failures.retry':w.failures+' · '+w.retry,'admin.failures.delete':w.delete,
    'admin.batches.view':w.batches,'admin.batches.retry':w.batches+' · '+w.retry,'admin.batches.cancel':w.cancel,
    'admin.schedule.view':operations.schedule,'admin.schedule.control':operations.schedule+' · '+operations.control,
    'admin.schedule.run':operations.schedule+' · '+w.run,
}
export const inspectors=[
    {resource:'@queue',label:operations.queue,group:monitor,endpoint:'queue'},
    {resource:'@failures',label:w.failures,group:monitor,endpoint:'failures'},
    {resource:'@batches',label:w.batches,group:monitor,endpoint:'batches'},
    {resource:'@schedule',label:operations.schedule,group:monitor,endpoint:'schedule'},
    {resource:'@system',label:system,group:monitor,endpoint:'system'},
    {resource:'@cache',label:cache,group:monitor,endpoint:'system'},
    {resource:'@health',label:w.health,group:monitor,endpoint:'system'},
    {resource:'@schema',label:schemaLabel,group:tools,endpoint:'schema'},
    {resource:'@generator',label:generatorLabel,group:tools,endpoint:'generator'},
    {resource:'@api-console',label:consoleLabel,group:tools,endpoint:'console'},
    {resource:'@api-docs',label:docsLabel,group:tools,endpoint:'docs'},
    {resource:'@routes',label:routes,group:tools,endpoint:'routes'},
    {resource:'@packages',label:packages,group:tools,endpoint:'packages'},
].map(item=>({...item,ability:`admin.${item.endpoint}.view`}))

type System={links:{name:string;url:string}[];application_version:string|null;environment:string;build:string;os_version:string|null;framework:string;admin:string;os:string;arch:string;configuration_cached:boolean;routes_cached:boolean;route_count:number;package_count:number;checked_at:number;metrics?:Record<string,number|null>;health:Record<string,{status:string;ms:number}>}
type Sample={id:string;at:number;service:string;status:string;ms:number}
const monitorText=language==='zh-Hans'?['服务','状态','最近检查','响应时间','分钟','暂无授权入口']:language==='zh-Hant'?['服務','狀態','最近檢查','回應時間','分鐘','暫無授權入口']:['Service','Status','Last check','Response time','min','No authorized links']
function ServiceHistory({data,rows}:{data:System;rows:Sample[]}){
    const [service,setService]=useState<string>()
    const [status,setStatus]=useState<string>()
    const [minutes,setMinutes]=useState(15)
    const options=(values:string[])=>Array.from(new Set(values),value=>({label:value,value}))
    const visible=rows.filter(r=>(!service||r.service===service)&&(!status||r.status===status)&&r.at>=data.checked_at-minutes*60)
    const peak=Math.max(1,...visible.map(row=>row.ms))
    return <Space orientation="vertical" style={{width:'100%'}}>
        <Space wrap>
            <Select aria-label={monitorText[0]} placeholder={monitorText[0]} allowClear style={{minWidth:144}} options={options(rows.map(r=>r.service))} value={service} onChange={setService}/>
            <Select aria-label={monitorText[1]} placeholder={monitorText[1]} allowClear style={{minWidth:144}} options={options(rows.map(r=>r.status))} value={status} onChange={setStatus}/>
            <Select aria-label={monitorText[4]} value={minutes} options={[5,15,60].map(value=>({value,label:value+' '+monitorText[4]}))} onChange={setMinutes}/>
        </Space>
        <Table rowKey="id" scroll={{x:580}} size="small" dataSource={visible} columns={[
            {title:monitorText[0],dataIndex:'service'},
            {title:monitorText[1],dataIndex:'status',render:v=><Tag color={v==='ok'?'green':v==='unconfigured'?'default':'red'}>{v}</Tag>},
            {title:monitorText[2],dataIndex:'at',render:dateTime},
            {title:monitorText[3],render:(_,row)=><Space><meter aria-label={monitorText[3]} min={0} max={peak} value={row.ms}/>{row.ms} ms</Space>}
        ]}/>
        <Space wrap>{data.links.length?data.links.map(link=><Button key={link.name} href={link.url}>{link.name}</Button>):monitorText[5]}</Space>
    </Space>
}

function Health({data}:{data:System}){
    const m=data.metrics
    const usage=(used?:number|null,total?:number|null)=>used==null||!total?w.unavailable:`${(100*used/total).toFixed(1)}% · ${(used/2**30).toFixed(2)} / ${(total/2**30).toFixed(2)} GiB`
    return <Descriptions bordered column={{xs:1,md:2}} style={{marginBottom:16}} items={[
        {label:'CPU',children:m?.cpu_percent==null?w.unavailable:`${m.cpu_percent.toFixed(1)}% · ${m.cores} cores`},
        {label:w.memory,children:usage(m?.memory_used,m?.memory_total)},
        {label:w.disk,children:usage(m?.disk_total&&m.disk_available!=null?m.disk_total-m.disk_available:null,m?.disk_total)},
        {label:w.health,children:dateTime(data.checked_at)},
        ...Object.entries(data.health).map(([label,v])=>({label,children:<Tag color={v.status==='ok'?'green':v.status==='unconfigured'?'default':'red'}>{v.status} · {v.ms} ms</Tag>})),
    ]}/>
}
const diagnostics=language==='zh-Hans'?['应用版本','环境','构建','系统运行时间','复制诊断信息']:language==='zh-Hant'?['應用程式版本','環境','建置','系統運行時間','複製診斷資訊']:['Application version','Environment','Build','System uptime','Copy diagnostics']
function SystemDetails({data}:{data:System}){
    const {application_version,environment,build,framework,admin,os,os_version,arch,route_count,package_count}=data
    const uptime=data.metrics?.uptime
    const report={application_version,environment,build,framework,admin,os,os_version,arch,route_count,package_count,uptime}
    return <Space orientation="vertical" style={{width:'100%'}}>
        <Descriptions bordered column={{xs:1,md:2}} items={[
            {label:diagnostics[0],children:application_version??w.unavailable},
            {label:diagnostics[1],children:environment},{label:diagnostics[2],children:build},
            {label:'OpenRust',children:framework},{label:'OpenRust Admin',children:admin},
            {label:'OS',children:[os,os_version].filter(Boolean).join(' ')},{label:'CPU',children:arch},
            {label:diagnostics[3],children:uptime==null?w.unavailable:uptime+' s'},
            {label:routes,children:route_count},{label:packages,children:package_count}
        ]}/>
        <Typography.Text copyable={{text:JSON.stringify(report,null,2)}}>{diagnostics[4]}</Typography.Text>
    </Space>
}
type Props={item:typeof inspectors[number];request:Request}
export function Inspector({item,request,abilities,generatorUrl,docsUrl}:Props & {abilities:string[];generatorUrl:string;docsUrl:string}){
    if(item.endpoint==='routes'||item.endpoint==='docs'||item.endpoint==='console')return <DeveloperCatalog debug={item.endpoint==='console'} key={item.endpoint} title={item.label} routes={item.endpoint==='routes'} request={request} docsUrl={abilities.includes('admin.docs.view')?docsUrl:undefined}/>
    if(item.endpoint==='schema')return <SchemaBrowser request={request} generatorUrl={abilities.includes('admin.generator.view')?generatorUrl:undefined}/>
    if(item.resource==='@cache')return <CachePanel request={request} abilities={abilities}/>
    if(item.endpoint==='generator')return <Generator request={request}/>
    if(item.endpoint==='failures'||item.endpoint==='batches')return <Jobs key={item.endpoint} kind={item.endpoint} request={request} abilities={abilities}/>
    if(item.endpoint==='queue'||item.endpoint==='schedule')return <Operations key={item.endpoint} kind={item.endpoint} request={request} abilities={abilities} control={abilities.includes(`admin.${item.endpoint}.control`)}/>
    if(item.endpoint==='packages')return <ExtensionCatalog title={item.label} request={request} check={abilities.includes('admin.system.view')?<ConnectionChecks request={request}/>:undefined}/>
    return <InspectionTable key={item.resource} item={item} request={request}/>
}
function ConnectionChecks({request}:{request:Request}){
    const [result,show]=useState<System>()
    const [busy,checking]=useState(false)
    const [error,fail]=useState('')
    async function probe(){
        checking(true);show(undefined);fail('')
        try{show((await request<System>('dashboard/system')).data)}
        catch(e){fail((e as Error).message)}
        finally{checking(false)}
    }
    return <>
        <Button loading={busy} onClick={probe}>{w.health}</Button>
        {error&&<Alert type="error" title={error}/>}
        {result&&<Health data={result}/>}
    </>
}
function InspectionTable({item,request}:Props){
    const [data,setData]=useState<System>()
    const [error,setError]=useState('')
    const [version,reload]=useState(0)
    const [samples,setSamples]=useState<Sample[]>([])
    useEffect(()=>{
        let active=true
        setData(undefined);setError('')
        request<System>(`dashboard/${item.endpoint}`).then(({data})=>{
            if(!active)return
            setData(data)
            if(item.resource==='@health'){
                const update=Object.entries(data.health).map(([service,v])=>({id:version+'-'+service,service,at:data.checked_at,...v}))
                setSamples(prev=>[...update,...prev.filter(r=>r.at>=data.checked_at-3600)].slice(0,180))
            }
        }).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[version,item,request])
    return <Card loading={!data&&!error} extra={<Button icon={<ReloadOutlined/>} aria-label={text.refresh} onClick={()=>reload(v=>v+1)}/>}
        title={item.label}>
        {error&&<Alert type="error" title={error}/>}
        {data&&<Health data={data}/>}
        {data&&item.resource==='@health'&&<ServiceHistory data={data} rows={samples}/>}
        {data&&item.resource==='@system'&&<SystemDetails data={data}/>}
    </Card>
}
