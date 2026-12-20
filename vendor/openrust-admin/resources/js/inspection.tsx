import { useEffect, useState } from 'react'
import { Alert, Button, Card, Descriptions, Input, Table, Tag } from 'antd'
import { ReloadOutlined, SearchOutlined } from '@ant-design/icons'
import { language, rowText, text } from './languages'
import type { Request } from './roles'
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
export const inspectionLabels:Record<string,string>={
    'admin.generator.view':generatorLabel,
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
    {resource:'@generator',label:generatorLabel,group:tools,endpoint:'generator'},
    {resource:'@routes',label:routes,group:tools,endpoint:'routes'},
    {resource:'@packages',label:packages,group:tools,endpoint:'packages'},
].map(item=>({...item,ability:`admin.${item.endpoint}.view`}))

type Route={methods:string[];uri:string}
type Package={name:string;version:string}
type System={framework:string;admin:string;os:string;arch:string;configuration_cached:boolean;routes_cached:boolean;route_count:number;package_count:number;checked_at:number;metrics?:Record<string,number|null>;health:Record<string,{status:string;ms:number}>}
function Health({data}:{data:System}){
    const m=data.metrics
    const usage=(used?:number|null,total?:number|null)=>used==null||!total?w.unavailable:`${(100*used/total).toFixed(1)}% · ${(used/2**30).toFixed(2)} / ${(total/2**30).toFixed(2)} GiB`
    return <Descriptions bordered column={{xs:1,md:2}} style={{marginBottom:16}} items={[
        {label:'CPU',children:m?.cpu_percent==null?w.unavailable:`${m.cpu_percent.toFixed(1)}% · ${m.cores} cores`},
        {label:w.memory,children:usage(m?.memory_used,m?.memory_total)},
        {label:w.disk,children:usage(m?.disk_total&&m.disk_available!=null?m.disk_total-m.disk_available:null,m?.disk_total)},
        {label:w.health,children:dateTime(data.checked_at)},
        ...Object.entries(data.health).map(([label,v])=>({label,children:<Tag color={v.status==='ok'?'green':'red'}>{v.status} · {v.ms} ms</Tag>})),
    ]}/>
}
type Props={item:typeof inspectors[number];request:Request}
export function Inspector({item,request,abilities}:Props & {abilities:string[]}){
    if(item.endpoint==='generator')return <Generator request={request}/>
    if(item.endpoint==='failures'||item.endpoint==='batches')return <Jobs key={item.endpoint} kind={item.endpoint} request={request} abilities={abilities}/>
    if(item.endpoint==='queue'||item.endpoint==='schedule')return <Operations key={item.endpoint} kind={item.endpoint} request={request} abilities={abilities} control={abilities.includes(`admin.${item.endpoint}.control`)}/>
    return <InspectionTable item={item} request={request}/>
}
function InspectionTable({item,request}:Props){
    const [data,setData]=useState<System|Route[]|Package[]>()
    const [error,setError]=useState('')
    const [version,reload]=useState(0)
    const [term,setTerm]=useState('')
    useEffect(()=>{
        let active=true
        setData(undefined);setError('')
        request<System|Route[]|Package[]>(`dashboard/${item.endpoint}`).then(r=>{if(active)setData(r.data)}).catch(e=>{if(active)setError(e.message)})
        return ()=>{active=false}
    },[version,item,request])
    const matches=(input:string)=>input.toLowerCase().includes(term.trim().toLowerCase())
    const status=(enabled:boolean)=><Tag color={enabled?'success':'default'}>{enabled?rowText.yes:rowText.no}</Tag>
    return <Card loading={!data&&!error} extra={<Button icon={<ReloadOutlined/>} aria-label={text.refresh} onClick={()=>reload(v=>v+1)}/>}
        title={Array.isArray(data)?<Input allowClear prefix={<SearchOutlined/>} value={term} onChange={e=>setTerm(e.target.value)} placeholder={item.label} style={{maxWidth:320}}/>:item.label}>
        {error&&<Alert type="error" title={error}/>}
        {data&&!Array.isArray(data)&&item.resource!=='@cache'&&<Health data={data}/>}
        {data&&!Array.isArray(data)&&item.resource!=='@health'&&<Descriptions bordered column={{xs:1,sm:1,md:2}} items={item.resource==='@cache'?[
            {label:configCache,children:status(data.configuration_cached)},{label:routeCache,children:status(data.routes_cached)},
        ]:[{label:'OpenRust',children:data.framework},{label:'OpenRust Admin',children:data.admin},{label:'OS',children:data.os},{label:'CPU',children:data.arch},
            {label:routes,children:data.route_count},{label:packages,children:data.package_count}]}/>}
        {Array.isArray(data)&&(item.endpoint==='routes'?<Table rowKey="key" size="middle" scroll={{x:480}} dataSource={(data as Route[]).map((r,key)=>({...r,key})).filter(r=>matches(`${r.methods.join(' ')} ${r.uri}`))} columns={[
            {title:'HTTP',dataIndex:'methods',width:180,render:(methods:string[])=>methods.map(m=><Tag key={m} color={m==='GET'?'blue':m==='DELETE'?'red':'green'}>{m}</Tag>)},
            {title:'URI',dataIndex:'uri',render:v=><code dir="ltr">{v}</code>},
        ]}/>:<Table rowKey="name" size="middle" dataSource={(data as Package[]).filter(p=>matches(p.name))} columns={[
            {title:packages,dataIndex:'name'},{title:'SemVer',dataIndex:'version'},
        ]}/>)}
    </Card>
}
