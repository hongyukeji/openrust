import { useState } from 'react'
import { Button, Card, ColorPicker, Form, Radio, Switch } from 'antd'
import { directoryText, language, menuLabel, sections, text, treeText } from './languages'
import { ui, type MenuItem } from './workspace'
import { inspectors } from './inspection'
import { shortcuts } from './shortcuts'
import { taskText } from './tasks'

const words:Record<typeof language,string[]> = {
    'zh-Hans':['内容管理','用户与权限','系统管理','日志审计','界面偏好','跟随系统','主题色','浅色侧栏','固定标签','取消固定','关闭其他','控制台','用户管理','权限管理','部门管理','岗位管理','基本资料','数据概览','菜单管理','系统设置','文件管理','消息通知','首页'],
    'zh-Hant':['內容管理','使用者與權限','系統管理','稽核日誌','介面偏好','跟隨系統','主題色','淺色側欄','固定分頁','取消固定','關閉其他','控制台','使用者管理','權限管理','部門管理','職位管理','基本資料','資料概覽','選單管理','系統設定','檔案管理','訊息通知','首頁'],
    en:['Content','Users & access','System','Audit','Preferences','System default','Accent color','Light sidebar','Pin tab','Unpin tab','Close others','Console','User management','Permissions','Departments','Positions','Profile','Overview','Menus','Settings','Media','Notifications','Home'],
    ja:['コンテンツ','ユーザーと権限','システム','監査','表示設定','システムに従う','テーマ色','明るいサイドバー','固定','固定解除','他を閉じる'],
    ko:['콘텐츠','사용자 및 권한','시스템','감사','환경 설정','시스템 기본값','테마 색상','밝은 사이드바','고정','고정 해제','다른 탭 닫기'],
    fr:['Contenu','Utilisateurs et accès','Système','Audit','Préférences','Système','Couleur','Barre claire','Épingler','Désépingler','Fermer les autres'],
    de:['Inhalte','Benutzer und Rechte','System','Protokolle','Einstellungen','Systemstandard','Akzentfarbe','Helle Seitenleiste','Anheften','Lösen','Andere schließen'],
    es:['Contenido','Usuarios y permisos','Sistema','Auditoría','Preferencias','Sistema','Color','Barra clara','Fijar','Desfijar','Cerrar otras'],
    pt:['Conteúdo','Utilizadores e acesso','Sistema','Auditoria','Preferências','Sistema','Cor','Barra clara','Fixar','Desafixar','Fechar outros'],
    it:['Contenuti','Utenti e permessi','Sistema','Audit','Preferenze','Sistema','Colore','Barra chiara','Fissa','Sblocca','Chiudi altre'],
    ru:['Содержимое','Пользователи и права','Система','Аудит','Настройки интерфейса','Как в системе','Цвет','Светлая панель','Закрепить','Открепить','Закрыть другие'],
    ar:['المحتوى','المستخدمون والأذونات','النظام','التدقيق','التفضيلات','حسب النظام','اللون','شريط فاتح','تثبيت','إلغاء التثبيت','إغلاق الباقي'],
    hi:['सामग्री','उपयोगकर्ता और अनुमतियाँ','सिस्टम','ऑडिट','प्राथमिकताएँ','सिस्टम','रंग','हल्का साइडबार','पिन करें','पिन हटाएँ','अन्य बंद करें'],
    id:['Konten','Pengguna dan akses','Sistem','Audit','Preferensi','Sistem','Warna','Bilah terang','Sematkan','Lepas','Tutup lainnya'],
    vi:['Nội dung','Người dùng và quyền','Hệ thống','Nhật ký','Tùy chọn','Theo hệ thống','Màu','Thanh bên sáng','Ghim','Bỏ ghim','Đóng các tab khác'],
    th:['เนื้อหา','ผู้ใช้และสิทธิ์','ระบบ','บันทึก','การตั้งค่า','ตามระบบ','สี','แถบด้านข้างสว่าง','ปักหมุด','เลิกปักหมุด','ปิดแท็บอื่น'],
    tr:['İçerik','Kullanıcılar ve izinler','Sistem','Denetim','Tercihler','Sistem','Renk','Açık kenar çubuğu','Sabitle','Kaldır','Diğerlerini kapat'],
    nl:['Inhoud','Gebruikers en rechten','Systeem','Audit','Voorkeuren','Systeem','Kleur','Lichte zijbalk','Vastzetten','Losmaken','Andere sluiten'],
}
const accountLabels:Record<typeof language,[string,string,string,string,string]>={
    'zh-Hans':['个人资料','修改密码','当前密码','新密码','确认新密码'],
    'zh-Hant':['個人資料','修改密碼','目前密碼','新密碼','確認新密碼'],
    en:['Personal information','Change password','Current password','New password','Confirm new password'],
    ja:['個人情報','パスワード変更','現在のパスワード','新しいパスワード','新しいパスワードの確認'],
    ko:['내 정보','비밀번호 변경','현재 비밀번호','새 비밀번호','새 비밀번호 확인'],
    fr:['Profil','Changer le mot de passe','Mot de passe actuel','Nouveau mot de passe','Confirmer le mot de passe'],
    de:['Profil','Passwort ändern','Aktuelles Passwort','Neues Passwort','Passwort bestätigen'],
    es:['Perfil','Cambiar contraseña','Contraseña actual','Nueva contraseña','Confirmar contraseña'],
    pt:['Perfil','Alterar senha','Senha atual','Nova senha','Confirmar nova senha'],
    it:['Profilo','Cambia password','Password attuale','Nuova password','Conferma password'],
    ru:['Профиль','Изменить пароль','Текущий пароль','Новый пароль','Повторите пароль'],
    ar:['الملف الشخصي','تغيير كلمة المرور','كلمة المرور الحالية','كلمة المرور الجديدة','تأكيد كلمة المرور'],
    hi:['प्रोफ़ाइल','पासवर्ड बदलें','वर्तमान पासवर्ड','नया पासवर्ड','नए पासवर्ड की पुष्टि करें'],
    id:['Profil','Ubah kata sandi','Kata sandi saat ini','Kata sandi baru','Konfirmasi kata sandi baru'],
    vi:['Hồ sơ','Đổi mật khẩu','Mật khẩu hiện tại','Mật khẩu mới','Xác nhận mật khẩu mới'],
    th:['โปรไฟล์','เปลี่ยนรหัสผ่าน','รหัสผ่านปัจจุบัน','รหัสผ่านใหม่','ยืนยันรหัสผ่านใหม่'],
    tr:['Profil','Parola değiştir','Geçerli parola','Yeni parola','Yeni parolayı doğrula'],
    nl:['Profiel','Wachtwoord wijzigen','Huidig wachtwoord','Nieuw wachtwoord','Bevestig wachtwoord'],
}
const [personalInfo,changePassword,currentPassword,newPassword,confirmPassword]=accountLabels[language]
export const accountText={personalInfo,changePassword,currentPassword,newPassword,confirmPassword}
const layoutLabels:Record<typeof language,[string,string,string,string,string]>={
    'zh-Hans':['布局','左侧菜单','顶部菜单','混合布局','恢复默认'],
    'zh-Hant':['版面配置','側邊選單','頂部選單','混合配置','還原預設'],
    en:['Layout','Sidebar','Top menu','Mixed','Restore defaults'],
    ja:['レイアウト','サイド','上部','混合','初期設定に戻す'],ko:['레이아웃','왼쪽','상단','혼합','기본값 복원'],
    fr:['Disposition','Latérale','En haut','Mixte','Réinitialiser'],de:['Layout','Seitlich','Oben','Gemischt','Zurücksetzen'],
    es:['Diseño','Lateral','Superior','Mixto','Restablecer'],pt:['Layout','Lateral','Superior','Misto','Restaurar'],
    it:['Layout','Laterale','In alto','Misto','Ripristina'],ru:['Макет','Сбоку','Сверху','Смешанный','Сбросить'],
    ar:['التخطيط','جانبي','علوي','مختلط','استعادة الإعدادات'],hi:['लेआउट','बाएँ','ऊपर','मिश्रित','रीसेट'],
    id:['Tata letak','Samping','Atas','Campuran','Atur ulang'],vi:['Bố cục','Bên','Trên','Kết hợp','Đặt lại'],
    th:['เค้าโครง','ด้านข้าง','ด้านบน','ผสม','รีเซ็ต'],tr:['Yerleşim','Yan','Üst','Karma','Sıfırla'],
    nl:['Indeling','Zijkant','Boven','Gemengd','Herstellen'],
}
const [layout,side,top,mixed,reset]=layoutLabels[language]
export const layoutOptions:[string,string][]=[['side',side],['top',top],['mixed',mixed]]
const followLayout=language==='zh-Hans'?'跟随全站':language==='zh-Hant'?'跟隨全站':'Site default'
const [content,users,system,audit,preferences,auto,color,lightRail,pin,unpin,closeOthers,
    consoleLabel=text.home,userManagement=sections.members,permissions=directoryText.permissions,
    departments=directoryText.department,positions=directoryText.position,profile=text.profile,
    overview=text.overview,menus=sections.menu,settings=sections.settings,media=sections.media,
    notifications=sections.notifications,home=text.home]=words[language]
export const nav={content,users,userManagement,system,audit,preferences,pin,unpin,closeOthers,consoleLabel,home,permissions,profile,overview}
export const panels:Record<string,string> = {...Object.fromEntries(inspectors.map(i=>[i.resource,''])),'@dictionary-types':'','@dictionary-items':'','@mail':'settings','@parameters':'settings','@uploads':'settings','@security':'settings','@website':'settings','@scopes':'roles','@groups':'roles','@members':'roles','@permissions':'roles','@companies':'organization','@positions':'organization','@assignments':'organization','@logins':'audit','@recent':'','@preferences':'','@profile':'','@password':'','@overview':''}

panels['@devices']=''
const groups:Record<string,string>={roles:users,organization:users,menus:users,settings:system,media:system,notifications:system,audit}
export function groupOf(item:MenuItem){return item.group?.trim()||groups[item.resource]||content}
export function branchKey(group:string, path:string[]){
    return 'branch:'+JSON.stringify([group,...path])
}

// 目录按第一个可见子项的位置出现。菜单和编辑器使用同一套分组规则。
export function branches<T>(group:string, items:MenuItem[], leaf:(item:MenuItem)=>T,
    folder:(key:string,name:string,children:T[],members:MenuItem[])=>T,path:string[]=[]):T[]{
    const ordered:(MenuItem|string)[]=[]
    const byName=new Map<string,MenuItem[]>()
    for(const item of items){
        const child=item.subgroups?.[path.length]
        if(!child){ordered.push(item);continue}
        if(!byName.has(child)){byName.set(child,[]);ordered.push(child)}
        byName.get(child)!.push(item)
    }
    return ordered.map(entry=>{
        if(typeof entry!=='string')return leaf(entry)
        const members=byName.get(entry)!
        const next=[...path,entry]
        return folder(branchKey(group,next),entry,branches(group,members,leaf,folder,next),members)
    })
}

export function navigationFor(items:MenuItem[],abilities:string[],passwordPath?:string,managesScopes=false,personalActivity=false) {
    const list:MenuItem[]=[{resource:'@overview',label:overview,group:text.home}]
    const names:Record<string,string>={organization:departments,menus,settings,media,notifications}
    for(const item of items){
        const key=item.resource
        const opts=item.options
        if(item.unplaced||opts?.disabled||opts?.hidden||(opts?.ability&&!abilities.includes(opts.ability)))continue
        const localized=opts?.labels?.[language]
        const group=groupOf(item)
        if(item.href){
            list.push({...item,label:localized??item.label,group})
            continue
        }
        const add=(resource:string,label:string)=>list.push({resource,label:resource===key?localized??label:label,group,subgroups:item.subgroups,options:resource===key?opts:undefined})
        const label=item.personal_tasks&&item.label==='待办事项'?taskText.name:menuLabel(key,item.label)
        if(item.personal||key==='notifications'){
            list.push({...item,label:localized??(key==='notifications'&&label===sections.notifications?notifications:label),group:text.profile,personal:true})
        } else if(key==='settings'){
            if(abilities.includes('admin.settings.ui_mail.view')||abilities.includes('admin.settings.ui_sms.view'))add('@mail',language==='zh-Hans'?'邮件与短信':language==='zh-Hant'?'郵件與簡訊':'Mail & SMS')
            add('@parameters',language==='zh-Hans'?'参数配置':language==='zh-Hant'?'參數設定':'Parameters')
            if(abilities.includes('admin.settings.ui_uploads.view'))add('@uploads',language==='zh-Hans'?'上传与存储':language==='zh-Hant'?'上傳與儲存':'Storage')
            if(abilities.includes('admin.settings.ui_security.view'))add('@security',language==='zh-Hans'?'注册与安全':language==='zh-Hant'?'註冊與安全':'Registration & security')
            if(abilities.includes('admin.settings.website.view'))add('@website',language==='zh-Hans'?'网站设置':language==='zh-Hant'?'網站設定':'Website')
            if(abilities.some(a=>a.startsWith('admin.settings.')&&a.endsWith('.view')&&!['website','ui_security','ui_uploads','ui_mail','ui_sms'].includes(a.split('.')[2])))add(key,label===sections.settings?settings:label)
        } else if(key==='roles'){
            if(abilities.includes('admin.users.manage')){
                add('@members',userManagement)
                add('@groups',language==='zh-Hans'?'用户分组':language==='zh-Hant'?'使用者分組':'User groups')
            }
            if(abilities.includes('admin.roles.manage')){add(key,label);add('@permissions',permissions)}
            if(managesScopes)add('@scopes',language==='zh-Hans'?'数据权限':language==='zh-Hant'?'資料權限':'Data scopes')
        } else if(key==='organization'){
            add('@companies',treeText.companies)
            add(key,label===sections.organization?departments:label)
            add('@positions',positions);add('@assignments',directoryText.assignments)
        } else {
            if(key==='audit'){
                add('@logins',ui.logins)
            }
            const standard=key==='menus'?sections.menu:sections[key as keyof typeof sections]
            add(key,names[key] && label===standard?names[key]:label)
        }
    }
    if(abilities.includes('admin.dictionaries.manage')){
        list.push({resource:'@dictionary-types',label:language==='zh-Hans'?'字典类型':language==='zh-Hant'?'字典類型':'Dictionary types',group:system},
            {resource:'@dictionary-items',label:language==='zh-Hans'?'字典项目':language==='zh-Hant'?'字典項目':'Dictionary entries',group:system})
    }
    list.push(...inspectors.filter(i=>abilities.includes(i.ability)))
    list.push({resource:'@profile',label:personalInfo,group:text.profile,personal:true})
    if(personalActivity)list.push({resource:'@recent',label:ui.recent,group:text.profile,personal:true})
    if(passwordPath)list.push({resource:'@password',label:changePassword,group:text.profile,personal:true})
    if(passwordPath==='me/password')list.push({resource:'@devices',label:language==='zh-Hans'?'登录设备':language==='zh-Hant'?'登入裝置':'Signed-in devices',group:text.profile,personal:true})
    list.push({resource:'@preferences',label:preferences,group:text.profile,personal:true})
    return list
}

// 未取得账号时不读写持久偏好。账号切换时在渲染子树之前丢弃旧的显示状态。
export function usePreference(key:string|undefined, initial:string){
    const storage=key&&`openrust.admin.${key}`
    function read(){
        try{return {storage,value:storage?localStorage.getItem(storage):null}}
        catch{return {storage,value:null}}
    }
    const [saved,set]=useState(read)
    if(saved.storage!==storage)set(read())
    return [saved.value??initial,(next:string)=>{
        if(!storage)return
        const value=next===initial?null:next
        set({storage,value})
        try{
            if(value===null)localStorage.removeItem(storage)
            else localStorage.setItem(storage,value)
        }catch{/* 浏览器禁用持久化时仅在当前页面生效。 */}
    }] as const
}

export function useAppearancePreference(name:string,scope:string|undefined,initial:string){
    return usePreference(scope&&`${name}.${scope}`,initial)
}

const [densityLabel,spacious,standard,dense]=language==='zh-Hans'?
    ['资源表格密度','宽松','标准','紧凑']:language==='zh-Hant'?
    ['資源表格密度','寬鬆','標準','緊湊']:['Resource table density','Spacious','Standard','Compact']

export function useTableDensity(scope:string){
    const [saved,set]=useAppearancePreference('density',scope,'middle')
    const value=saved==='large'||saved==='small'?saved:'middle'
    return [value,(next?:string)=>set(next==='large'||next==='small'?next:'middle')] as const
}

export type PreferencesState={mode:string;setMode:(v:string)=>void;accent:string;setAccent:(v:string)=>void;rail:string;setRail:(v:string)=>void;tabs:string;setTabs:(v:string)=>void;crumbs:string;setCrumbs:(v:string)=>void}
export function Preferences({scope,prefs,primary,siteLayout}:{scope:string;prefs:PreferencesState&{layout:string;setLayout:(v:string)=>void;expand:()=>void};primary:string;siteLayout:string}) {
    const [density,setDensity]=useTableDensity(scope)
    return <Card title={preferences}><Form layout="vertical">
        <Form.Item label={preferences}><Radio.Group optionType="button" buttonStyle="solid" value={prefs.mode} onChange={e=>prefs.setMode(e.target.value)} options={[{value:'light',label:text.light},{value:'dark',label:text.dark},{value:'system',label:auto}]}/></Form.Item>
        <Form.Item label={color}><ColorPicker disabledAlpha showText value={prefs.accent} onChangeComplete={v=>prefs.setAccent(v.toHexString())} presets={[{label:color,colors:['#1677ff','#00a870','#6c52df','#ee6b27','#c43e6e','#00796b']}]}/></Form.Item>
        <Form.Item label={lightRail}><Switch checked={prefs.rail==='light'} onChange={v=>prefs.setRail(v?'light':'dark')}/></Form.Item>
        <Form.Item label={layout}><Radio.Group className="personal-layout" value={prefs.layout} onChange={e=>prefs.setLayout(e.target.value)} options={[{value:'',label:`${followLayout} (${layoutOptions.find(([key])=>key===siteLayout)?.[1]})`},...layoutOptions.map(([value,label])=>({value,label}))]}/></Form.Item>
        <Form.Item label={densityLabel}>
            <Radio.Group className="table-density" value={density} onChange={e=>setDensity(e.target.value)}
                options={[{value:'large',label:spacious},{value:'middle',label:standard},{value:'small',label:dense}]}/>
        </Form.Item>
        <Form.Item label={shortcuts.tabs}><Switch aria-label={shortcuts.tabs} checked={prefs.tabs==='1'} onChange={v=>prefs.setTabs(v?'1':'0')}/></Form.Item>
        <Form.Item label={shortcuts.crumbs}><Switch aria-label={shortcuts.crumbs} checked={prefs.crumbs==='1'} onChange={v=>prefs.setCrumbs(v?'1':'0')}/></Form.Item>
        <Button onClick={()=>{prefs.setMode('system');prefs.setRail('dark');prefs.setAccent(primary);prefs.setLayout('');prefs.setTabs('1');prefs.setCrumbs('1');setDensity();prefs.expand()}}>{reset}</Button>
    </Form></Card>
}
