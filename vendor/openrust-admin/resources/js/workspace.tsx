import { useEffect, useRef, useState } from 'react'
import { StarFilled, StarOutlined, FullscreenOutlined, FullscreenExitOutlined } from '@ant-design/icons'
import { shortcuts as labels } from './shortcuts'
import { App, Badge, Button, Dropdown, Empty, Input, Modal, Tooltip, theme, type InputRef } from 'antd'
import { CodeOutlined, MonitorOutlined, UserOutlined, HistoryOutlined, SafetyOutlined, TagsOutlined, CheckSquareOutlined, AppstoreOutlined, BellOutlined, DashboardOutlined, FileTextOutlined, FolderOpenOutlined, GlobalOutlined, MoonOutlined, NodeIndexOutlined, ProfileOutlined, SearchOutlined, SettingOutlined, SolutionOutlined, SunOutlined, TeamOutlined, UnorderedListOutlined } from '@ant-design/icons'
import { directoryText, language, moduleText, rowText, sections, text } from './languages'

const words:Record<typeof language,[string,string,string,string,string,string,string,string,string,string,string]> = {
    'zh-Hans':['欢迎回来','快捷入口','最近操作','菜单搜索','切换侧栏','全部','预览','编辑模式','展开','收起','登录日志'],
    'zh-Hant':['歡迎回來','快速入口','最近操作','搜尋選單','切換側欄','全部','預覽','編輯模式','展開','收合','登入日誌'],
    en:['Welcome back','Quick access','Recent activity','Find a page','Toggle navigation','All','Preview','Write','Expand','Collapse','Sign-in log'],
    ja:['おかえりなさい','クイックアクセス','最近の操作','メニュー検索','メニュー切替','すべて','プレビュー','編集','展開','折りたたむ','ログイン履歴'],
    ko:['환영합니다','바로가기','최근 활동','메뉴 검색','메뉴 전환','전체','미리보기','작성','펼치기','접기','로그인 기록'],
    fr:['Bon retour','Accès rapide','Activité récente','Rechercher une page','Navigation','Tout','Aperçu','Rédiger','Développer','Réduire','Connexions'],
    de:['Willkommen zurück','Schnellzugriff','Letzte Aktivitäten','Seite suchen','Navigation','Alle','Vorschau','Schreiben','Erweitern','Einklappen','Anmeldungen'],
    es:['Bienvenido','Acceso rápido','Actividad reciente','Buscar página','Navegación','Todo','Vista previa','Escribir','Expandir','Contraer','Accesos'],
    pt:['Boas-vindas','Acesso rápido','Atividade recente','Pesquisar página','Navegação','Tudo','Pré-visualizar','Escrever','Expandir','Recolher','Inícios de sessão'],
    it:['Bentornato','Accesso rapido','Attività recenti','Cerca pagina','Navigazione','Tutto','Anteprima','Scrivi','Espandi','Comprimi','Accessi'],
    ru:['С возвращением','Быстрый доступ','Последние действия','Поиск страницы','Навигация','Все','Просмотр','Редактор','Развернуть','Свернуть','Входы'],
    ar:['مرحبًا بعودتك','وصول سريع','النشاط الأخير','البحث عن صفحة','تبديل التنقل','الكل','معاينة','كتابة','توسيع','طي','سجل الدخول'],
    hi:['स्वागत है','त्वरित पहुँच','हाल की गतिविधि','पृष्ठ खोजें','नेविगेशन','सभी','पूर्वावलोकन','लिखें','विस्तार','समेटें','लॉगिन इतिहास'],
    id:['Selamat datang','Akses cepat','Aktivitas terbaru','Cari halaman','Navigasi','Semua','Pratinjau','Tulis','Perluas','Ciutkan','Riwayat masuk'],
    vi:['Chào mừng trở lại','Truy cập nhanh','Hoạt động gần đây','Tìm trang','Điều hướng','Tất cả','Xem trước','Viết','Mở rộng','Thu gọn','Lịch sử đăng nhập'],
    th:['ยินดีต้อนรับ','ทางลัด','กิจกรรมล่าสุด','ค้นหาหน้า','เมนู','ทั้งหมด','ดูตัวอย่าง','เขียน','ขยาย','ย่อ','ประวัติการเข้าสู่ระบบ'],
    tr:['Tekrar hoş geldiniz','Hızlı erişim','Son işlemler','Sayfa ara','Gezinme','Tümü','Önizleme','Yaz','Genişlet','Daralt','Giriş günlüğü'],
    nl:['Welkom terug','Snelle toegang','Recente activiteit','Pagina zoeken','Navigatie','Alle','Voorbeeld','Schrijven','Uitklappen','Inklappen','Aanmeldingen'],
}
const [welcome,quick,recent,search,toggle,all,preview,write,expand,collapse,logins] = words[language]
export const ui = {welcome,quick,recent,search,toggle,all,preview,write,expand,collapse,logins}
const locales = {'zh-Hans':'简体中文','zh-Hant':'繁體中文',en:'English',ja:'日本語',ko:'한국어',fr:'Français',de:'Deutsch',es:'Español',pt:'Português',it:'Italiano',ru:'Русский',ar:'العربية',hi:'हिन्दी',id:'Indonesia',vi:'Tiếng Việt',th:'ไทย',tr:'Türkçe',nl:'Nederlands'}

const systemLanguage:Record<typeof language,string>={
    'zh-Hans':'跟随系统','zh-Hant':'跟隨系統',en:'Follow system',ja:'システムに従う',ko:'시스템 설정 사용',
    fr:'Langue du système',de:'Systemsprache',es:'Idioma del sistema',pt:'Idioma do sistema',it:'Lingua di sistema',
    ru:'Язык системы',ar:'لغة النظام',hi:'सिस्टम की भाषा',id:'Bahasa sistem',vi:'Theo hệ thống',th:'ตามระบบ',tr:'Sistem dili',nl:'Systeemtaal',
}
export function LanguageMenu({clearLocale}:{clearLocale:()=>Promise<unknown>}) {
    const {message}=App.useApp()
    const [saving,setSaving]=useState(false)
    const data=document.getElementById('admin')!.dataset
    const parameter=data.languageQuery??'locale'
    const automatic=!data.localeKey&&data.preference!=='true'
    if(!parameter)return null
    return <Dropdown trigger={['click']} menu={{selectedKeys:[automatic?'system':language],items:[
        {key:'system',label:systemLanguage[language],disabled:data.preference==='true'&&data.clearLocale!=='true'},
        {type:'divider'},...Object.entries(locales).map(([key,label])=>({key,label})),
    ],style:{maxHeight:'70dvh',overflowY:'auto'},onClick:async({key})=>{
        const url=new URL(location.href)
        if(key==='system'){
            if(data.clearLocale==='true'){
                setSaving(true)
                try{await clearLocale()}catch(e){message.error((e as Error).message);return}finally{setSaving(false)}
            }
            url.searchParams.delete(parameter)
        }else url.searchParams.set(parameter,key)
        if(url.href!==location.href||data.clearLocale==='true')location.assign(url)
    }}}><Button type="text" loading={saving} aria-label={locales[language]} title={automatic?`${systemLanguage[language]} · ${locales[language]}`:locales[language]} icon={<GlobalOutlined/>}/></Dropdown>
}

export function Mark() {
    return <svg viewBox="0 0 40 40" width="34" height="34" aria-hidden="true" fill="none">
        <path fill="#69b1ff" d="M20 1 38 11 20 21 2 11Z"/>
        <path fill="currentColor" d="M2 15 18 24V39L2 30Z"/>
        <path fill="#91caff" d="m22 24 16-9v8l-16 9Z"/><path fill="#4096ff" d="m22 35 16-9v4l-16 9Z"/>
    </svg>
}

const icons:Record<string,typeof DashboardOutlined> = {
    '@system':MonitorOutlined,'@cache':MonitorOutlined,'@generator':CodeOutlined,'@routes':CodeOutlined,'@packages':CodeOutlined,
    '@profile':UserOutlined,'@recent':HistoryOutlined,history:HistoryOutlined,'@logins':HistoryOutlined,'@permissions':SafetyOutlined,'@members':TeamOutlined,
    todos:CheckSquareOutlined,categories:FolderOpenOutlined,tags:TagsOutlined,
    '':DashboardOutlined,articles:FileTextOutlined,briefing:ProfileOutlined,media:FolderOpenOutlined,notifications:BellOutlined,roles:TeamOutlined,menus:UnorderedListOutlined,organization:NodeIndexOutlined,audit:SolutionOutlined,settings:SettingOutlined}
export function Icon({name}:{name:string}) {
    const Glyph = Object.hasOwn(icons,name) ? icons[name] : AppstoreOutlined
    return <Glyph/>
}
export type MenuOptions={labels?:Record<string,string>;icon?:string;hidden?:boolean;disabled?:boolean;ability?:string}
export type MenuItem = {resource:string;href?:string;unplaced?:boolean;options?:MenuOptions;dashboard_order?:number;label:string;group?:string;subgroups?:string[];personal?:boolean;personal_tasks?:boolean}
export type Notice = {id:string;type:string;sender:string|null;resource:string|null;title:string|null;body:string|null;created_at:string;unread:boolean}
export function eventTitle(event:string, menus:MenuItem[]) {
    const parts = event.replace(/^admin\.api\./,'').split('.')
    const labels: Record<string,string> = {login:text.signIn,logout:text.signOut,store:rowText.create,update:rowText.edit,destroy:rowText.remove,delete:rowText.remove,profile:text.profile,users:sections.members,read:moduleText.markRead,unread:moduleText.markUnread,upload:moduleText.uploadFile,bulk:rowText.bulk,action:rowText.actions,import:'Excel ↑',export:'Excel ↓',positions:directoryText.position,departments:directoryText.department}
    return parts.map(key=>menus.find(m=>m.resource===key)?.label ?? labels[key] ?? key).join(' · ')
}
type ToolbarProps = {navigation:MenuItem[]; scope:string; current:string; onFavorites:(keys:string[])=>void; link:(key:string)=>string; navigate:(key:string)=>void; unread:number; dark:boolean; switchTheme:()=>void;clearLocale:()=>Promise<unknown>}

// 仅保存菜单键，显示时重新取当前权限下的名称与链接。
function useMenuKeys(scope:string,kind:string,navigation:MenuItem[]){
    const storage=`openrust.admin.${kind}.${scope}`
    const [keys,setKeys]=useState<string[]>(()=>{
        try{return localStorage.getItem(storage)?.split(',').filter(Boolean)??[]}catch{return []}
    })
    const visible=keys.filter(key=>navigation.some(item=>item.resource===key))
    function save(next:string[]){
        setKeys(next)
        try{localStorage.setItem(storage,next.join(','))}catch{/* 隐私模式下仅在当前页面保留。 */}
    }
    useEffect(()=>{if(visible.length!==keys.length)save(visible)},[navigation])
    return [visible,save] as const
}

export function Toolbar({navigation,scope,current,onFavorites,link,navigate,unread,dark,switchTheme,clearLocale}:ToolbarProps) {
    const {token}=theme.useToken()
    const [open,setOpen] = useState(false)
    const input=useRef<InputRef>(null)
    const [term,setTerm] = useState('')
    const [favorites,saveFavorites]=useMenuKeys(scope,'favorites',navigation)
    useEffect(()=>onFavorites(favorites),[favorites.join(',')])
    const [recent,saveRecent]=useMenuKeys(scope,'visits',navigation)
    const [cursor,setCursor]=useState(0)
    const [full,setFull]=useState(!!document.fullscreenElement)
    const {message}=App.useApp()
    useEffect(()=>{
        const update=()=>setFull(!!document.fullscreenElement)
        document.addEventListener('fullscreenchange',update)
        return ()=>document.removeEventListener('fullscreenchange',update)
    },[])
    useEffect(()=>{
        if(current&&navigation.some(item=>item.resource===current))saveRecent([current,...recent.filter(key=>key!==current)].slice(0,8))
    },[current])
    const all:MenuItem[]=[{resource:'',label:text.home},...navigation]
    const lookup=(keys:string[])=>keys.flatMap(key=>navigation.filter(item=>item.resource===key))
    const query=term.trim().toLowerCase()
    const groups=query?[{title:'',items:all.filter(m=>`${m.group??''} ${m.label} ${m.resource}`.toLowerCase().includes(query))}]:[
        {title:labels.favorites,items:lookup(favorites)},
        {title:labels.recent,items:lookup(recent.filter(k=>!favorites.includes(k)))},
        {title:ui.all,items:all.filter(m=>!favorites.includes(m.resource)&&!recent.includes(m.resource))},
    ]
    const matches=groups.flatMap(group=>group.items)
    const active=matches[cursor]??matches[0]
    useEffect(()=>{if(open)document.querySelector('.search-results .highlight')?.scrollIntoView({block:'nearest'})},[cursor,term,open])
    useEffect(()=>{
        const handle=(event:KeyboardEvent)=>{
            if ((event.metaKey||event.ctrlKey) && event.key.toLowerCase()==='k') {
                event.preventDefault();setOpen(true)
            }
        }
        window.addEventListener('keydown',handle)
        return ()=>window.removeEventListener('keydown',handle)
    },[])
    return <>
        <Button className="search-trigger" type="text" icon={<SearchOutlined/>} aria-label={search} onClick={()=>setOpen(true)}><span>{search}</span><kbd>⌘ K</kbd></Button>
        <LanguageMenu clearLocale={clearLocale}/>
        {document.fullscreenEnabled&&<Tooltip title={labels.fullscreen}><Button className="screen-toggle" type="text" aria-label={labels.fullscreen} aria-pressed={full}
            icon={full?<FullscreenExitOutlined/>:<FullscreenOutlined/>} onClick={()=>{
                const change=document.fullscreenElement?document.exitFullscreen():document.documentElement.requestFullscreen()
                change.catch(e=>message.error(e.message))
            }}/></Tooltip>}
        <Tooltip title={dark?text.light:text.dark}><Button type="text" aria-label={dark?text.light:text.dark} icon={dark?<SunOutlined/>:<MoonOutlined/>} onClick={switchTheme}/></Tooltip>
        {navigation.some(m=>m.resource==='notifications') && <Button type="text" href={link('notifications')} aria-label={sections.notifications} icon={<Badge count={unread} size="small"><BellOutlined/></Badge>}/>}
        <Modal open={open} footer={null} title={search} onCancel={()=>setOpen(false)} destroyOnHidden afterClose={()=>{setTerm('');setCursor(0)}}
            afterOpenChange={visible=>{if(visible)input.current?.focus()}}>
            <Input ref={input} size="large" aria-label={search} prefix={<SearchOutlined/>} value={term} allowClear onChange={e=>{setTerm(e.target.value);setCursor(0)}} onKeyDown={e=>{
                if(e.nativeEvent.isComposing)return
                if(e.key==='Escape')setOpen(false)
                if((e.key==='ArrowDown'||e.key==='ArrowUp')&&matches.length){e.preventDefault();setCursor((cursor+matches.length+(e.key==='ArrowDown'?1:-1))%matches.length)}
                if(e.key==='Enter' && active){setOpen(false);navigate(active.resource)}
            }}/>
            {!matches.length&&<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>}
            <nav className="search-results" style={{'--accent':token.colorPrimary,'--tint':token.colorPrimaryBg,'--muted':token.colorTextSecondary} as React.CSSProperties}>{groups.map(({title,items})=>items.length>0&&<section key={title}>
                {title&&<div className="search-group">{title}{title===labels.recent&&<Button size="small" type="link" onClick={()=>{saveRecent([]);setCursor(0)}}>{labels.clear}</Button>}</div>}
                {items.map(m=>{
                    const saved=favorites.includes(m.resource)
                    const action=saved?labels.remove:labels.favorites
                    return <div className={m===active?'highlight':''} key={m.resource}>
                        <a href={m.href??link(m.resource)} target={m.href?"_blank":undefined} rel={m.href?"noopener noreferrer":undefined} onClick={()=>setOpen(false)}><Icon name={m.options?.icon??m.resource}/>{m.label}<small>{m.group}</small></a>
                        {m.resource&&<Tooltip title={action}><Button type="text" aria-label={`${action} · ${m.label}`} aria-pressed={saved}
                            icon={saved?<StarFilled style={{color:'#e8a317'}}/>:<StarOutlined/>} onClick={()=>{
                                saveFavorites(saved?favorites.filter(k=>k!==m.resource):[m.resource,...favorites]);setCursor(0)
                            }}/></Tooltip>}
                    </div>
                })}
            </section>)}</nav>
        </Modal>
    </>
}
