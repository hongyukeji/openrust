import en from 'antd/locale/en_US'
import hans from 'antd/locale/zh_CN'
import hant from 'antd/locale/zh_TW'
import ja from 'antd/locale/ja_JP'
import ko from 'antd/locale/ko_KR'
import fr from 'antd/locale/fr_FR'
import de from 'antd/locale/de_DE'
import es from 'antd/locale/es_ES'
import pt from 'antd/locale/pt_PT'
import it from 'antd/locale/it_IT'
import ru from 'antd/locale/ru_RU'
import ar from 'antd/locale/ar_EG'
import hi from 'antd/locale/hi_IN'
import id from 'antd/locale/id_ID'
import vi from 'antd/locale/vi_VN'
import th from 'antd/locale/th_TH'
import tr from 'antd/locale/tr_TR'
import nl from 'antd/locale/nl_NL'

// 应用先按请求选择 BCP 47 语言，第三方包名只在这里转换。
const locales = {en,'zh-Hans':hans,'zh-Hant':hant,ja,ko,fr,de,es,pt,it,ru,ar,hi,id,vi,th,tr,nl}
type Language = keyof typeof locales
const selected = document.documentElement.lang
export const language: Language = Object.hasOwn(locales,selected) ? selected as Language : 'en'
export const locale = locales[language]

export const passwordComposition:Record<string,string>=language==='zh-Hans'?
    {length:'仅限制长度',alphanumeric:'字母和数字',mixed:'大小写字母和数字',strong:'大小写字母、数字和符号'}:language==='zh-Hant'?
    {length:'僅限制長度',alphanumeric:'字母和數字',mixed:'大小寫字母和數字',strong:'大小寫字母、數字和符號'}:
    {length:'Length only',alphanumeric:'Letters and numbers',mixed:'Uppercase, lowercase and numbers',strong:'Uppercase, lowercase, numbers and symbols'}
export const compositionLabel=language==='zh-Hans'?'新密码字符要求':language==='zh-Hant'?'新密碼字元要求':'New password requirements'
export type PasswordPolicy={password_min:number;password_composition:string}
export function passwordHint(policy:PasswordPolicy){
    return `≥ ${policy.password_min} · UTF-8 ≤ 72 B · ${passwordComposition[policy.password_composition]}`
}

type Labels = [email:string,password:string,signIn:string,signOut:string,verify:string,code:string,recovery:string,
    retry:string,denied:string,home:string,profile:string,dark:string,light:string,overview:string,refresh:string,monitoring:string]
const labels: Record<Language,Labels> = {
    en:['Email','Password','Sign in','Sign out','Verify','One-time code','Recovery code','Retry','This account cannot access the admin panel.','Dashboard','Profile','Dark mode','Light mode','Overview','Refresh','Monitoring'],
    'zh-Hans':['邮箱','密码','登录','退出登录','验证','动态验证码','恢复码','重试','当前账号没有后台访问权限','工作台','个人中心','深色模式','浅色模式','数据概览','刷新','运行监控'],
    'zh-Hant':['電子郵件','密碼','登入','登出','驗證','動態驗證碼','復原碼','重試','目前帳號沒有後台存取權限','工作台','個人資料','深色模式','淺色模式','資料概覽','重新整理','執行監控'],
    ja:['メールアドレス','パスワード','ログイン','ログアウト','確認','ワンタイムコード','リカバリーコード','再試行','このアカウントには管理画面のアクセス権がありません。','ダッシュボード','プロフィール','ダークモード','ライトモード','概要','更新','監視'],
    ko:['이메일','비밀번호','로그인','로그아웃','확인','일회용 인증 코드','복구 코드','다시 시도','이 계정은 관리 화면에 접근할 수 없습니다.','대시보드','프로필','다크 모드','라이트 모드','개요','새로 고침','모니터링'],
    fr:['Adresse e-mail','Mot de passe','Se connecter','Se déconnecter','Vérifier','Code à usage unique','Code de récupération','Réessayer','Ce compte ne peut pas accéder à l’administration.','Tableau de bord','Profil','Mode sombre','Mode clair','Vue d’ensemble','Actualiser','Supervision'],
    de:['E-Mail','Passwort','Anmelden','Abmelden','Bestätigen','Einmalcode','Wiederherstellungscode','Erneut versuchen','Dieses Konto hat keinen Zugriff auf die Verwaltung.','Dashboard','Profil','Dunkler Modus','Heller Modus','Übersicht','Aktualisieren','Überwachung'],
    es:['Correo electrónico','Contraseña','Iniciar sesión','Cerrar sesión','Verificar','Código de un solo uso','Código de recuperación','Reintentar','Esta cuenta no tiene acceso al panel de administración.','Panel de control','Perfil','Modo oscuro','Modo claro','Resumen','Actualizar','Supervisión'],
    pt:['E-mail','Palavra-passe','Iniciar sessão','Terminar sessão','Verificar','Código de utilização única','Código de recuperação','Tentar novamente','Esta conta não tem acesso à administração.','Painel','Perfil','Modo escuro','Modo claro','Resumo','Atualizar','Monitorização'],
    it:['Email','Password','Accedi','Esci','Verifica','Codice monouso','Codice di recupero','Riprova','Questo account non può accedere al pannello di amministrazione.','Pannello','Profilo','Modalità scura','Modalità chiara','Panoramica','Aggiorna','Monitoraggio'],
    ru:['Электронная почта','Пароль','Войти','Выйти','Подтвердить','Одноразовый код','Код восстановления','Повторить','У этой учётной записи нет доступа к панели управления.','Панель управления','Профиль','Тёмная тема','Светлая тема','Обзор','Обновить','Мониторинг'],
    ar:['البريد الإلكتروني','كلمة المرور','تسجيل الدخول','تسجيل الخروج','تحقق','رمز لمرة واحدة','رمز الاسترداد','إعادة المحاولة','لا يملك هذا الحساب صلاحية الوصول إلى لوحة الإدارة.','لوحة التحكم','الملف الشخصي','الوضع الداكن','الوضع الفاتح','نظرة عامة','تحديث','المراقبة'],
    hi:['ईमेल','पासवर्ड','साइन इन करें','साइन आउट करें','सत्यापित करें','वन-टाइम कोड','रिकवरी कोड','फिर कोशिश करें','इस खाते को व्यवस्थापक पैनल का ऐक्सेस नहीं है।','डैशबोर्ड','प्रोफ़ाइल','डार्क मोड','लाइट मोड','अवलोकन','रीफ़्रेश करें','निगरानी'],
    id:['Email','Kata sandi','Masuk','Keluar','Verifikasi','Kode sekali pakai','Kode pemulihan','Coba lagi','Akun ini tidak dapat mengakses panel admin.','Dasbor','Profil','Mode gelap','Mode terang','Ringkasan','Muat ulang','Pemantauan'],
    vi:['Email','Mật khẩu','Đăng nhập','Đăng xuất','Xác minh','Mã dùng một lần','Mã khôi phục','Thử lại','Tài khoản này không có quyền truy cập trang quản trị.','Bảng điều khiển','Hồ sơ','Chế độ tối','Chế độ sáng','Tổng quan','Làm mới','Giám sát'],
    th:['อีเมล','รหัสผ่าน','เข้าสู่ระบบ','ออกจากระบบ','ยืนยัน','รหัสแบบใช้ครั้งเดียว','รหัสกู้คืน','ลองอีกครั้ง','บัญชีนี้ไม่มีสิทธิ์เข้าถึงแผงผู้ดูแลระบบ','แดชบอร์ด','โปรไฟล์','โหมดมืด','โหมดสว่าง','ภาพรวม','รีเฟรช','การตรวจสอบ'],
    tr:['E-posta','Parola','Giriş yap','Çıkış yap','Doğrula','Tek kullanımlık kod','Kurtarma kodu','Tekrar dene','Bu hesabın yönetim paneline erişimi yok.','Kontrol paneli','Profil','Koyu mod','Açık mod','Genel bakış','Yenile','İzleme'],
    nl:['E-mailadres','Wachtwoord','Aanmelden','Afmelden','Verifiëren','Eenmalige code','Herstelcode','Opnieuw proberen','Dit account heeft geen toegang tot het beheerpaneel.','Dashboard','Profiel','Donkere modus','Lichte modus','Overzicht','Vernieuwen','Bewaking'],
}
const [email,password,signIn,signOut,verify,code,recovery,retry,denied,home,profile,dark,light,overview,refresh,monitoring] = labels[language]
export const failureText = language==='zh-Hans'
    ? {missing:'页面不存在',failed:'服务暂时不可用',offline:'无法连接服务器，请检查网络',id:'请求编号',back:'返回上页'}
    : language==='zh-Hant'
    ? {missing:'頁面不存在',failed:'服務暫時無法使用',offline:'無法連線到伺服器，請檢查網路',id:'請求編號',back:'返回上頁'}
    : {missing:'Page not found',failed:'Service temporarily unavailable',offline:'Cannot reach the server. Check your connection.',id:'Request ID',back:'Go back'}
export const text = {email,password,signIn,signOut,verify,code,recovery,retry,denied,home,profile,dark,light,overview,refresh,monitoring}

const identifiers: Record<Language, [username:string, phone:string]> = {
    en:['Username','Phone number'], 'zh-Hans':['用户名','手机号'], 'zh-Hant':['使用者名稱','手機號碼'],
    ja:['ユーザー名','電話番号'], ko:['사용자 이름','전화번호'], fr:['Nom d’utilisateur','Téléphone'],
    de:['Benutzername','Telefonnummer'], es:['Usuario','Teléfono'], pt:['Utilizador','Telefone'],
    it:['Nome utente','Telefono'], ru:['Имя пользователя','Телефон'], ar:['اسم المستخدم','رقم الهاتف'],
    hi:['उपयोगकर्ता नाम','फ़ोन नंबर'], id:['Nama pengguna','Nomor telepon'], vi:['Tên đăng nhập','Số điện thoại'],
    th:['ชื่อผู้ใช้','หมายเลขโทรศัพท์'], tr:['Kullanıcı adı','Telefon numarası'], nl:['Gebruikersnaam','Telefoonnummer'],
}
export function loginLabel(fields:string[]) {
    const [username,phone] = identifiers[language]
    return fields.map(field => field === 'email' ? email : field === 'username' ? username : field === 'phone' ? phone : field).join(' / ')
}

type MenuLabels = [roles:string,members:string,menus:string,media:string,organization:string,audit:string,notifications:string,settings:string]
const menus: Record<Language,MenuLabels> = {
    en:['Roles','Members','Menus','Media','Departments and positions','Activity log','Notifications','Settings'],
    'zh-Hans':['角色管理','成员管理','菜单设置','附件管理','部门岗位','操作日志','消息中心','应用设置'],
    'zh-Hant':['角色管理','成員管理','選單設定','附件管理','部門職位','操作記錄','訊息中心','應用程式設定'],
    ja:['ロール管理','メンバー管理','メニュー設定','添付ファイル','部署と役職','操作ログ','通知','アプリ設定'],
    ko:['역할 관리','구성원 관리','메뉴 설정','첨부 파일','부서 및 직책','활동 기록','알림','앱 설정'],
    fr:['Rôles','Membres','Menus','Médias','Services et postes','Journal d’activité','Notifications','Paramètres'],
    de:['Rollen','Mitglieder','Menüs','Medien','Abteilungen und Stellen','Aktivitätsprotokoll','Benachrichtigungen','Einstellungen'],
    es:['Roles','Miembros','Menús','Archivos','Departamentos y puestos','Registro de actividad','Notificaciones','Ajustes'],
    pt:['Funções','Membros','Menus','Anexos','Departamentos e cargos','Registo de atividade','Notificações','Definições'],
    it:['Ruoli','Membri','Menu','Allegati','Reparti e posizioni','Registro attività','Notifiche','Impostazioni'],
    ru:['Роли','Участники','Меню','Вложения','Отделы и должности','Журнал действий','Уведомления','Настройки'],
    ar:['الأدوار','الأعضاء','القوائم','المرفقات','الأقسام والمناصب','سجل النشاط','الإشعارات','الإعدادات'],
    hi:['भूमिकाएँ','सदस्य','मेन्यू','अटैचमेंट','विभाग और पद','गतिविधि लॉग','सूचनाएँ','सेटिंग'],
    id:['Peran','Anggota','Menu','Lampiran','Departemen dan jabatan','Log aktivitas','Notifikasi','Pengaturan'],
    vi:['Vai trò','Thành viên','Trình đơn','Tệp đính kèm','Phòng ban và chức vụ','Nhật ký hoạt động','Thông báo','Cài đặt'],
    th:['บทบาท','สมาชิก','เมนู','ไฟล์แนบ','แผนกและตำแหน่ง','บันทึกกิจกรรม','การแจ้งเตือน','การตั้งค่า'],
    tr:['Roller','Üyeler','Menüler','Ekler','Bölümler ve pozisyonlar','Etkinlik günlüğü','Bildirimler','Ayarlar'],
    nl:['Rollen','Leden','Menu’s','Bijlagen','Afdelingen en functies','Activiteitenlogboek','Meldingen','Instellingen'],
}
const paths = ['roles','roles','menus','media','organization','audit','notifications','settings']
const [roles,members,menu,media,organization,audit,notifications,settings] = menus[language]
export const sections = {roles,members,menu,media,organization,audit,notifications,settings}
const hierarchy:Record<Language,[string,string,string,string,string,string]>={
    'zh-Hans':['组织管理','组织','默认组织','顶级分类','新增子分类','上级分类'],
    'zh-Hant':['組織管理','組織','預設組織','頂層分類','新增子分類','上層分類'],
    en:['Organizations','Organization','Default organization','Top level','Add subcategory','Parent category'],
    ja:['組織管理','組織','既定の組織','最上位','子カテゴリを追加','親カテゴリ'],ko:['조직 관리','조직','기본 조직','최상위','하위 분류 추가','상위 분류'],
    fr:['Organisations','Organisation','Organisation par défaut','Racine','Ajouter une sous-catégorie','Catégorie parente'],de:['Organisationen','Organisation','Standardorganisation','Oberste Ebene','Unterkategorie hinzufügen','Übergeordnete Kategorie'],
    es:['Organizaciones','Organización','Organización predeterminada','Nivel superior','Añadir subcategoría','Categoría superior'],pt:['Organizações','Organização','Organização padrão','Raiz','Adicionar subcategoria','Categoria superior'],
    it:['Organizzazioni','Organizzazione','Organizzazione predefinita','Radice','Aggiungi sottocategoria','Categoria superiore'],ru:['Организации','Организация','Организация по умолчанию','Верхний уровень','Добавить подкатегорию','Родительская категория'],
    ar:['إدارة المؤسسات','المؤسسة','المؤسسة الافتراضية','المستوى الأعلى','إضافة فئة فرعية','الفئة الأصلية'],hi:['संगठन प्रबंधन','संगठन','डिफ़ॉल्ट संगठन','शीर्ष स्तर','उपश्रेणी जोड़ें','मूल श्रेणी'],
    id:['Organisasi','Organisasi','Organisasi default','Tingkat atas','Tambah subkategori','Kategori induk'],vi:['Quản lý tổ chức','Tổ chức','Tổ chức mặc định','Cấp cao nhất','Thêm danh mục con','Danh mục cha'],
    th:['จัดการองค์กร','องค์กร','องค์กรเริ่มต้น','ระดับบนสุด','เพิ่มหมวดหมู่ย่อย','หมวดหมู่หลัก'],tr:['Kuruluşlar','Kuruluş','Varsayılan kuruluş','Üst düzey','Alt kategori ekle','Üst kategori'],nl:['Organisaties','Organisatie','Standaardorganisatie','Hoofdniveau','Subcategorie toevoegen','Bovenliggende categorie'],
}
const [companies,company,unassigned,rootCategory,addChild,parentCategory]=hierarchy[language]
export const treeText={companies,company,unassigned,rootCategory,addChild,parentCategory}
export function menuLabel(resource:string,label:string) {
    if(resource==='transfers'&&label==='导入导出任务')return language==='zh-Hans'?label:language==='zh-Hant'?'匯入匯出任務':'Imports & exports'
    if(resource==='send-message'&&label==='发送消息')return language==='zh-Hans'?label:language==='zh-Hant'?'傳送訊息':'Send message'
    if(resource==='deliveries'&&label==='发送记录')return language==='zh-Hans'?label:language==='zh-Hant'?'傳送記錄':'Delivery history'
    if(resource==='message-templates'&&label==='消息模板')return language==='zh-Hans'?label:language==='zh-Hant'?'訊息範本':'Templates'
    if(resource==='announcements'&&label==='系统公告')return language==='zh-Hans'?label:language==='zh-Hant'?'系統公告':'Announcements'
    if(resource==='team-tasks'&&label==='团队待办')return language==='zh-Hans'?label:language==='zh-Hant'?'團隊待辦':'Team tasks'
    const index = paths.findIndex((path,i) => path === resource && menus['zh-Hans'][i] === label)
    return index === -1 ? label : menus[language][index]
}

type ResourceLabels = [records:string,actions:string,view:string,edit:string,create:string,remove:string,save:string,
    yes:string,no:string,success:string,confirm:string,deletePrompt:string,bulk:string,rollback:string]
const resources: Record<Language,ResourceLabels> = {
    en:['Records','Actions','View','Edit','Create','Delete','Save','Yes','No','Done','Confirm','Delete this record?','Selected records','If any record fails, all changes in this batch will be rolled back.'],
    'zh-Hans':['记录列表','操作','查看','编辑','新增','删除','保存','是','否','操作成功','确认','确认删除这条记录？','批量','任一记录处理失败时，整批数据库更改都会撤销。'],
    'zh-Hant':['記錄清單','操作','檢視','編輯','新增','刪除','儲存','是','否','操作成功','確認','確定刪除這筆記錄？','批次','任何一筆記錄處理失敗時，會復原整批變更。'],
    ja:['レコード一覧','操作','表示','編集','新規作成','削除','保存','はい','いいえ','完了しました','確認','このレコードを削除しますか？','一括操作','1 件でも失敗すると、すべての変更が取り消されます。'],
    ko:['레코드 목록','작업','보기','편집','추가','삭제','저장','예','아니요','완료','확인','이 레코드를 삭제하시겠습니까?','일괄 작업','하나라도 실패하면 이 일괄 작업의 모든 변경 사항이 취소됩니다.'],
    fr:['Enregistrements','Actions','Voir','Modifier','Créer','Supprimer','Enregistrer','Oui','Non','Opération réussie','Confirmer','Supprimer cet enregistrement ?','Sélection','En cas d’échec, toutes les modifications du lot seront annulées.'],
    de:['Datensätze','Aktionen','Anzeigen','Bearbeiten','Erstellen','Löschen','Speichern','Ja','Nein','Erfolgreich','Bestätigen','Diesen Datensatz löschen?','Auswahl','Bei einem Fehler werden alle Änderungen dieser Gruppe rückgängig gemacht.'],
    es:['Registros','Acciones','Ver','Editar','Crear','Eliminar','Guardar','Sí','No','Operación completada','Confirmar','¿Eliminar este registro?','Selección','Si falla un registro, se desharán todos los cambios del lote.'],
    pt:['Registos','Ações','Ver','Editar','Criar','Eliminar','Guardar','Sim','Não','Concluído','Confirmar','Eliminar este registo?','Seleção','Se um registo falhar, todas as alterações do lote serão anuladas.'],
    it:['Record','Azioni','Visualizza','Modifica','Crea','Elimina','Salva','Sì','No','Operazione completata','Conferma','Eliminare questo record?','Selezione','In caso di errore, tutte le modifiche del gruppo saranno annullate.'],
    ru:['Записи','Действия','Просмотр','Изменить','Создать','Удалить','Сохранить','Да','Нет','Готово','Подтвердить','Удалить эту запись?','Выбранные записи','При ошибке в любой записи все изменения этой группы будут отменены.'],
    ar:['السجلات','الإجراءات','عرض','تعديل','إضافة','حذف','حفظ','نعم','لا','تمت العملية','تأكيد','هل تريد حذف هذا السجل؟','السجلات المحددة','إذا فشلت معالجة أي سجل، فسيتم التراجع عن جميع تغييرات الدفعة.'],
    hi:['रिकॉर्ड','कार्रवाइयाँ','देखें','बदलें','जोड़ें','हटाएँ','सहेजें','हाँ','नहीं','सफल','पुष्टि करें','यह रिकॉर्ड हटाएँ?','चुने गए रिकॉर्ड','किसी भी रिकॉर्ड में त्रुटि होने पर इस बैच के सभी बदलाव वापस ले लिए जाएँगे।'],
    id:['Daftar data','Tindakan','Lihat','Edit','Tambah','Hapus','Simpan','Ya','Tidak','Berhasil','Konfirmasi','Hapus data ini?','Data terpilih','Jika satu data gagal, semua perubahan dalam kelompok ini akan dibatalkan.'],
    vi:['Bản ghi','Thao tác','Xem','Sửa','Thêm','Xóa','Lưu','Có','Không','Thành công','Xác nhận','Xóa bản ghi này?','Bản ghi đã chọn','Nếu một bản ghi gặp lỗi, mọi thay đổi trong lô sẽ bị hủy.'],
    th:['รายการ','การดำเนินการ','ดู','แก้ไข','เพิ่ม','ลบ','บันทึก','ใช่','ไม่','สำเร็จ','ยืนยัน','ลบรายการนี้หรือไม่','รายการที่เลือก','หากรายการใดล้มเหลว การเปลี่ยนแปลงทั้งหมดในชุดนี้จะถูกยกเลิก'],
    tr:['Kayıtlar','İşlemler','Görüntüle','Düzenle','Ekle','Sil','Kaydet','Evet','Hayır','Başarılı','Onayla','Bu kayıt silinsin mi?','Seçili kayıtlar','Bir kayıtta hata oluşursa bu gruptaki tüm değişiklikler geri alınır.'],
    nl:['Records','Acties','Bekijken','Bewerken','Toevoegen','Verwijderen','Opslaan','Ja','Nee','Gelukt','Bevestigen','Dit record verwijderen?','Geselecteerde records','Bij een fout worden alle wijzigingen in deze groep ongedaan gemaakt.'],
}
const [records,actions,view,edit,create,remove,save,yes,no,success,confirm,deletePrompt,bulk,rollback] = resources[language]
export const rowText = {records,actions,view,edit,create,remove,save,yes,no,success,confirm,deletePrompt,bulk,rollback}

const lists:Record<Language,[string,string,string,string,string,string]>={
    'zh-Hans':['用户列表','角色列表','权限矩阵','文件列表','消息列表','待办列表'],
    'zh-Hant':['使用者清單','角色清單','權限矩陣','檔案清單','訊息清單','待辦清單'],
    en:['User list','Role list','Permission matrix','Files','Messages','Task list'],
    ja:['ユーザー一覧','ロール一覧','権限マトリクス','ファイル一覧','メッセージ一覧','タスク一覧'],
    ko:['사용자 목록','역할 목록','권한 매트릭스','파일 목록','메시지 목록','작업 목록'],
    fr:['Utilisateurs','Rôles','Matrice des droits','Fichiers','Messages','Tâches'],
    de:['Benutzerliste','Rollenliste','Rechtematrix','Dateien','Nachrichten','Aufgabenliste'],
    es:['Usuarios','Roles','Matriz de permisos','Archivos','Mensajes','Tareas'],
    pt:['Utilizadores','Funções','Matriz de permissões','Ficheiros','Mensagens','Tarefas'],
    it:['Utenti','Ruoli','Matrice dei permessi','File','Messaggi','Attività'],
    ru:['Пользователи','Роли','Матрица прав','Файлы','Сообщения','Задачи'],
    ar:['قائمة المستخدمين','قائمة الأدوار','مصفوفة الأذونات','الملفات','الرسائل','المهام'],
    hi:['उपयोगकर्ता सूची','भूमिका सूची','अनुमति मैट्रिक्स','फ़ाइलें','संदेश','कार्य सूची'],
    id:['Daftar pengguna','Daftar peran','Matriks izin','Berkas','Pesan','Daftar tugas'],
    vi:['Người dùng','Vai trò','Ma trận quyền','Tệp','Tin nhắn','Công việc'],
    th:['รายชื่อผู้ใช้','รายการบทบาท','ตารางสิทธิ์','ไฟล์','ข้อความ','งาน'],
    tr:['Kullanıcı listesi','Rol listesi','Yetki matrisi','Dosyalar','Mesajlar','Görevler'],
    nl:['Gebruikers','Rollen','Rechtenmatrix','Bestanden','Berichten','Taken'],
}
const [users,roleList,matrix,files,messages,tasks]=lists[language]
export const listTitles={users,roles:roleList,matrix,files,messages,tasks}
export function resourceTitle(label:string){
    if(language==='zh-Hans'||language==='zh-Hant'){
        const suffix=language==='zh-Hans'?'列表':'清單'
        return label.replace(/(管理|列表|清單)$/u,'')+suffix
    }
    return label
}

type SheetLabels = [download:string,upload:string,choose:string,headers:string,size:string,rows:string]
const sheets: Record<Language,SheetLabels> = {
    en:['Export Excel','Import Excel','Choose file','Use one sheet with these headers in the first row','Maximum file size: 2 MiB','Import up to 100 rows as new records.'],
    'zh-Hans':['导出 Excel','导入 Excel','选择文件','使用单张工作表，首行填写以下字段名','文件最大 2 MiB','批量新增记录，最多导入 100 行。'],
    'zh-Hant':['匯出 Excel','匯入 Excel','選擇檔案','使用單一工作表，首列填寫以下欄位名稱','檔案上限為 2 MiB','批次新增記錄，最多匯入 100 列。'],
    ja:['Excel に出力','Excel から取込','ファイルを選択','シートは 1 枚とし、先頭行に次の列名を入力してください','ファイル上限 2 MiB','最大 100 行を新規レコードとして取り込みます。'],
    ko:['Excel 내보내기','Excel 가져오기','파일 선택','시트 하나의 첫 행에 다음 필드 이름을 입력하세요','최대 파일 크기 2 MiB','최대 100행을 새 레코드로 가져옵니다.'],
    fr:['Exporter vers Excel','Importer depuis Excel','Choisir un fichier','Utilisez une seule feuille avec ces en-têtes en première ligne','Taille maximale du fichier : 2 Mio','Importez jusqu’à 100 lignes comme nouveaux enregistrements.'],
    de:['Excel-Export','Excel-Import','Datei auswählen','Verwenden Sie ein Blatt mit diesen Spaltennamen in der ersten Zeile','Maximale Dateigröße: 2 MiB','Bis zu 100 Zeilen als neue Datensätze importieren.'],
    es:['Exportar a Excel','Importar desde Excel','Elegir archivo','Use una sola hoja con estos encabezados en la primera fila','Tamaño máximo del archivo: 2 MiB','Importe hasta 100 filas como registros nuevos.'],
    pt:['Exportar para Excel','Importar do Excel','Escolher ficheiro','Use uma única folha com estes cabeçalhos na primeira linha','Tamanho máximo do ficheiro: 2 MiB','Importe até 100 linhas como novos registos.'],
    it:['Esporta in Excel','Importa da Excel','Scegli file','Usa un solo foglio con queste intestazioni nella prima riga','Dimensione massima del file: 2 MiB','Importa fino a 100 righe come nuovi record.'],
    ru:['Экспорт в Excel','Импорт из Excel','Выбрать файл','Используйте один лист с этими заголовками в первой строке','Размер файла до 2 МиБ','Импорт до 100 строк в виде новых записей.'],
    ar:['تصدير إلى Excel','استيراد من Excel','اختيار ملف','استخدم ورقة واحدة بهذه العناوين في الصف الأول','الحد الأقصى لحجم الملف 2 MiB','استيراد ما يصل إلى 100 صف كسجلات جديدة.'],
    hi:['Excel में निर्यात','Excel से आयात','फ़ाइल चुनें','एक शीट की पहली पंक्ति में ये शीर्षक रखें','अधिकतम फ़ाइल आकार 2 MiB','नए रिकॉर्ड के रूप में अधिकतम 100 पंक्तियाँ आयात करें।'],
    id:['Ekspor ke Excel','Impor dari Excel','Pilih berkas','Gunakan satu lembar dengan judul berikut di baris pertama','Ukuran berkas maksimal 2 MiB','Impor hingga 100 baris sebagai data baru.'],
    vi:['Xuất Excel','Nhập Excel','Chọn tệp','Dùng một trang tính có các tiêu đề sau ở hàng đầu tiên','Kích thước tệp tối đa 2 MiB','Nhập tối đa 100 hàng dưới dạng bản ghi mới.'],
    th:['ส่งออก Excel','นำเข้า Excel','เลือกไฟล์','ใช้แผ่นงานเดียวที่มีหัวข้อต่อไปนี้ในแถวแรก','ขนาดไฟล์สูงสุด 2 MiB','นำเข้าเป็นรายการใหม่ได้สูงสุด 100 แถว'],
    tr:['Excel’e aktar','Excel’den al','Dosya seç','Tek bir sayfa kullanın ve ilk satıra şu başlıkları yazın','En fazla 2 MiB','En fazla 100 satır yeni kayıt olarak eklenir.'],
    nl:['Exporteren naar Excel','Importeren uit Excel','Bestand kiezen','Gebruik één werkblad met deze kolomnamen op de eerste rij','Maximale bestandsgrootte: 2 MiB','Importeer maximaal 100 rijen als nieuwe records.'],
}
const [download,upload,choose,headers,size,rows] = sheets[language]
const templates:Record<Language,string>={
    en:'Template','zh-Hans':'模板','zh-Hant':'範本',ja:'テンプレート',ko:'서식',fr:'Modèle',
    de:'Vorlage',es:'Plantilla',pt:'Modelo',it:'Modello',ru:'Шаблон',ar:'قالب',hi:'टेम्पलेट',
    id:'Templat',vi:'Mẫu',th:'แม่แบบ',tr:'Şablon',nl:'Sjabloon',
}
const failureReports:Record<Language,string>={
    en:'Download errors','zh-Hans':'下载错误清单','zh-Hant':'下載錯誤清單',ja:'エラー一覧をダウンロード',ko:'오류 목록 다운로드',
    fr:'Télécharger les erreurs',de:'Fehler herunterladen',es:'Descargar errores',pt:'Baixar erros',it:'Scarica errori',
    ru:'Скачать ошибки',ar:'تنزيل الأخطاء',hi:'त्रुटियाँ डाउनलोड करें',id:'Unduh kesalahan',vi:'Tải danh sách lỗi',
    th:'ดาวน์โหลดรายการข้อผิดพลาด',tr:'Hataları indir',nl:'Fouten downloaden',
}
export const sheetText = {failures:failureReports[language],download,upload,choose,headers,size,rows,template:templates[language],
    csv:download.replace('Excel','CSV'),formats:upload.replace('Excel','Excel / CSV'),
}

type DirectoryLabels = [name:string,user:string,lookup:string,role:string,permissions:string,administrator:string,
    add:string,detach:string,department:string,position:string,assignments:string,assign:string,denied:string,
    removeMembers:string,removeAssignments:string,access:string]
const directories: Record<Language,DirectoryLabels> = {
    en:['Name','User','Name or user ID','Role','Permissions','Built-in administrator','Add','Remove','Department','Position','Assignments','Assign position','Access denied','Remove role members first.','Remove existing assignments first.','Access admin panel'],
    'zh-Hans':['名称','用户','姓名或用户编号','角色','权限','内置管理员','添加','移除','部门','岗位','成员任职','分配岗位','没有访问权限','请先移除角色成员。','请先解除相关成员的任职。','进入后台'],
    'zh-Hant':['名稱','使用者','姓名或使用者編號','角色','權限','內建管理員','新增','移除','部門','職位','成員任職','指派職位','沒有存取權限','請先移除角色成員。','請先解除相關成員的任職。','進入後台'],
    ja:['名前','ユーザー','名前またはユーザー ID','ロール','権限','組み込み管理者','追加','解除','部署','役職','所属','役職の割り当て','アクセス権がありません','先にロールのメンバーを解除してください。','先に役職の割り当てを解除してください。','管理画面へのアクセス'],
    ko:['이름','사용자','이름 또는 사용자 ID','역할','권한','기본 관리자','추가','해제','부서','직책','구성원 배정','직책 배정','접근 권한이 없습니다','먼저 역할에서 구성원을 제거하세요.','먼저 기존 배정을 해제하세요.','관리 화면 접근'],
    fr:['Nom','Utilisateur','Nom ou identifiant','Rôle','Autorisations','Administrateur intégré','Ajouter','Retirer','Service','Poste','Affectations','Attribuer un poste','Accès refusé','Retirez d’abord les membres du rôle.','Retirez d’abord les affectations.','Accéder à l’administration'],
    de:['Name','Benutzer','Name oder Benutzer-ID','Rolle','Berechtigungen','Integrierter Administrator','Hinzufügen','Entfernen','Abteilung','Stelle','Zuweisungen','Stelle zuweisen','Zugriff verweigert','Entfernen Sie zuerst alle Rollenmitglieder.','Entfernen Sie zuerst die Zuweisungen.','Verwaltungszugriff'],
    es:['Nombre','Usuario','Nombre o ID de usuario','Rol','Permisos','Administrador integrado','Añadir','Quitar','Departamento','Puesto','Asignaciones','Asignar puesto','Acceso denegado','Quite primero los miembros del rol.','Quite primero las asignaciones.','Acceder al panel'],
    pt:['Nome','Utilizador','Nome ou ID do utilizador','Função','Permissões','Administrador integrado','Adicionar','Remover','Departamento','Cargo','Atribuições','Atribuir cargo','Acesso negado','Remova primeiro os membros da função.','Remova primeiro as atribuições.','Aceder ao painel'],
    it:['Nome','Utente','Nome o ID utente','Ruolo','Autorizzazioni','Amministratore integrato','Aggiungi','Rimuovi','Reparto','Posizione','Assegnazioni','Assegna posizione','Accesso negato','Rimuovi prima i membri del ruolo.','Rimuovi prima le assegnazioni.','Accedi al pannello'],
    ru:['Имя','Пользователь','Имя или ID пользователя','Роль','Права','Встроенный администратор','Добавить','Убрать','Отдел','Должность','Назначения','Назначить должность','Доступ запрещён','Сначала удалите участников роли.','Сначала отмените назначения.','Доступ к панели управления'],
    ar:['الاسم','المستخدم','الاسم أو معرّف المستخدم','الدور','الصلاحيات','المسؤول المدمج','إضافة','إزالة','القسم','المنصب','التعيينات','تعيين منصب','الوصول مرفوض','أزل أعضاء الدور أولاً.','أزل التعيينات أولاً.','دخول لوحة الإدارة'],
    hi:['नाम','उपयोगकर्ता','नाम या उपयोगकर्ता आईडी','भूमिका','अनुमतियाँ','अंतर्निहित व्यवस्थापक','जोड़ें','हटाएँ','विभाग','पद','नियुक्तियाँ','पद सौंपें','अनुमति नहीं है','पहले भूमिका के सदस्य हटाएँ।','पहले संबंधित नियुक्तियाँ हटाएँ।','व्यवस्थापक पैनल खोलें'],
    id:['Nama','Pengguna','Nama atau ID pengguna','Peran','Izin','Administrator bawaan','Tambah','Hapus','Departemen','Jabatan','Penugasan','Tetapkan jabatan','Akses ditolak','Hapus anggota peran terlebih dahulu.','Hapus penugasan terlebih dahulu.','Akses panel admin'],
    vi:['Tên','Người dùng','Tên hoặc ID người dùng','Vai trò','Quyền','Quản trị viên tích hợp','Thêm','Gỡ','Phòng ban','Chức vụ','Phân công','Gán chức vụ','Truy cập bị từ chối','Hãy gỡ thành viên khỏi vai trò trước.','Hãy gỡ các phân công trước.','Truy cập trang quản trị'],
    th:['ชื่อ','ผู้ใช้','ชื่อหรือรหัสผู้ใช้','บทบาท','สิทธิ์','ผู้ดูแลระบบในตัว','เพิ่ม','นำออก','แผนก','ตำแหน่ง','การมอบหมาย','กำหนดตำแหน่ง','ไม่มีสิทธิ์เข้าถึง','นำสมาชิกออกจากบทบาทก่อน','ยกเลิกการมอบหมายก่อน','เข้าถึงแผงผู้ดูแลระบบ'],
    tr:['Ad','Kullanıcı','Ad veya kullanıcı kimliği','Rol','İzinler','Yerleşik yönetici','Ekle','Kaldır','Bölüm','Pozisyon','Atamalar','Pozisyon ata','Erişim reddedildi','Önce rol üyelerini kaldırın.','Önce atamaları kaldırın.','Yönetim paneline erişim'],
    nl:['Naam','Gebruiker','Naam of gebruikers-ID','Rol','Rechten','Ingebouwde beheerder','Toevoegen','Verwijderen','Afdeling','Functie','Toewijzingen','Functie toewijzen','Toegang geweigerd','Verwijder eerst de leden van de rol.','Verwijder eerst de toewijzingen.','Toegang tot het beheerpaneel'],
}
const [name,user,lookup,role,permissions,administrator,add,detach,department,position,assignments,assign,noAccess,removeMembers,removeAssignments,access] = directories[language]
export const directoryText = {name,user,lookup,role,permissions,administrator,add,detach,department,position,assignments,assign,noAccess,removeMembers,removeAssignments,access}

type ModuleLabels = [resource:string, group:string, top:string, up:string, down:string, unchanged:string, time:string, actor:string, anonymous:string, target:string, status:string, previous:string, next:string, upload:string, file:string, type:string, bytes:string, uploader:string, download:string, unreadOnly:string, unread:string, read:string, title:string, body:string, markRead:string, markUnread:string]
const modules: Record<Language,ModuleLabels> = {
    'en':['Resource', 'Group', 'Leave blank for top level', 'Move up', 'Move down', 'No changes', 'Time', 'Actor ID', 'Anonymous', 'Target', 'Status', 'Previous', 'Next', 'Upload', 'File name', 'Type', 'Bytes', 'Uploader ID', 'Download', 'Unread only', 'Unread', 'Read', 'Title', 'Body', 'Mark as read', 'Mark as unread'],
    'zh-Hans':['资源', '分组', '留空为顶级菜单', '上移', '下移', '没有修改', '时间', '操作者编号', '匿名', '目标', '状态', '上一页', '下一页', '上传附件', '文件名', '类型', '字节数', '上传者编号', '下载', '仅看未读', '未读', '已读', '标题', '正文', '标为已读', '标为未读'],
    'zh-Hant':['資源', '群組', '留空為頂層選單', '上移', '下移', '沒有修改', '時間', '操作者編號', '匿名', '目標', '狀態', '上一頁', '下一頁', '上傳附件', '檔案名稱', '類型', '位元組數', '上傳者編號', '下載', '僅看未讀', '未讀', '已讀', '標題', '內文', '標為已讀', '標為未讀'],
    'ja':['リソース', 'グループ', '空欄で最上位', '上へ', '下へ', '変更なし', '日時', '操作ユーザー ID', '匿名', '対象', '状態', '前へ', '次へ', 'アップロード', 'ファイル名', '種類', 'バイト数', '投稿者 ID', 'ダウンロード', '未読のみ', '未読', '既読', 'タイトル', '本文', '既読にする', '未読にする'],
    'ko':['리소스', '그룹', '비워 두면 최상위', '위로', '아래로', '변경 사항 없음', '시간', '작업자 ID', '익명', '대상', '상태', '이전', '다음', '업로드', '파일 이름', '유형', '바이트', '업로더 ID', '다운로드', '읽지 않은 항목만', '읽지 않음', '읽음', '제목', '본문', '읽음으로 표시', '읽지 않음으로 표시'],
    'fr':['Ressource', 'Groupe', 'Laisser vide pour la racine', 'Monter', 'Descendre', 'Aucune modification', 'Date', 'ID de l’auteur', 'Anonyme', 'Cible', 'Statut', 'Précédent', 'Suivant', 'Téléverser', 'Nom du fichier', 'Type', 'Octets', 'ID du déposant', 'Télécharger', 'Non lus uniquement', 'Non lu', 'Lu', 'Titre', 'Contenu', 'Marquer comme lu', 'Marquer comme non lu'],
    'de':['Ressource', 'Gruppe', 'Für oberste Ebene leer lassen', 'Nach oben', 'Nach unten', 'Keine Änderungen', 'Zeit', 'Benutzer-ID', 'Anonym', 'Ziel', 'Status', 'Zurück', 'Weiter', 'Hochladen', 'Dateiname', 'Typ', 'Bytes', 'Uploader-ID', 'Herunterladen', 'Nur ungelesene', 'Ungelesen', 'Gelesen', 'Titel', 'Inhalt', 'Als gelesen markieren', 'Als ungelesen markieren'],
    'es':['Recurso', 'Grupo', 'Dejar vacío para el nivel superior', 'Subir', 'Bajar', 'Sin cambios', 'Hora', 'ID del autor', 'Anónimo', 'Destino', 'Estado', 'Anterior', 'Siguiente', 'Subir archivo', 'Nombre de archivo', 'Tipo', 'Bytes', 'ID de quien subió el archivo', 'Descargar', 'Solo no leídos', 'No leído', 'Leído', 'Título', 'Contenido', 'Marcar como leído', 'Marcar como no leído'],
    'pt':['Recurso', 'Grupo', 'Deixe vazio para o nível superior', 'Mover para cima', 'Mover para baixo', 'Sem alterações', 'Hora', 'ID do autor', 'Anónimo', 'Destino', 'Estado', 'Anterior', 'Seguinte', 'Carregar', 'Nome do ficheiro', 'Tipo', 'Bytes', 'ID de quem carregou', 'Transferir', 'Apenas não lidas', 'Não lida', 'Lida', 'Título', 'Conteúdo', 'Marcar como lida', 'Marcar como não lida'],
    'it':['Risorsa', 'Gruppo', 'Lascia vuoto per il livello principale', 'Sposta su', 'Sposta giù', 'Nessuna modifica', 'Ora', 'ID autore', 'Anonimo', 'Destinazione', 'Stato', 'Precedente', 'Successivo', 'Carica', 'Nome file', 'Tipo', 'Byte', 'ID autore del caricamento', 'Scarica', 'Solo non letti', 'Non letto', 'Letto', 'Titolo', 'Contenuto', 'Segna come letto', 'Segna come non letto'],
    'ru':['Ресурс', 'Группа', 'Оставьте пустым для верхнего уровня', 'Выше', 'Ниже', 'Нет изменений', 'Время', 'ID исполнителя', 'Аноним', 'Цель', 'Статус', 'Назад', 'Далее', 'Загрузить', 'Имя файла', 'Тип', 'Байты', 'ID загрузившего', 'Скачать', 'Только непрочитанные', 'Не прочитано', 'Прочитано', 'Заголовок', 'Текст', 'Отметить прочитанным', 'Отметить непрочитанным'],
    'ar':['المورد', 'المجموعة', 'اتركه فارغًا للمستوى الأعلى', 'نقل لأعلى', 'نقل لأسفل', 'لا تغييرات', 'الوقت', 'معرّف المنفّذ', 'مجهول', 'الهدف', 'الحالة', 'السابق', 'التالي', 'رفع ملف', 'اسم الملف', 'النوع', 'بايت', 'معرّف الرافع', 'تنزيل', 'غير المقروءة فقط', 'غير مقروءة', 'مقروءة', 'العنوان', 'النص', 'تحديد كمقروءة', 'تحديد كغير مقروءة'],
    'hi':['संसाधन', 'समूह', 'शीर्ष स्तर के लिए खाली छोड़ें', 'ऊपर ले जाएँ', 'नीचे ले जाएँ', 'कोई बदलाव नहीं', 'समय', 'कर्ता आईडी', 'अनाम', 'लक्ष्य', 'स्थिति', 'पिछला', 'अगला', 'अपलोड करें', 'फ़ाइल नाम', 'प्रकार', 'बाइट', 'अपलोडकर्ता आईडी', 'डाउनलोड करें', 'केवल अपठित', 'अपठित', 'पठित', 'शीर्षक', 'संदेश', 'पठित चिह्नित करें', 'अपठित चिह्नित करें'],
    'id':['Sumber daya', 'Grup', 'Kosongkan untuk tingkat teratas', 'Naik', 'Turun', 'Tidak ada perubahan', 'Waktu', 'ID pelaku', 'Anonim', 'Target', 'Status', 'Sebelumnya', 'Berikutnya', 'Unggah', 'Nama berkas', 'Jenis', 'Bita', 'ID pengunggah', 'Unduh', 'Hanya yang belum dibaca', 'Belum dibaca', 'Dibaca', 'Judul', 'Isi', 'Tandai sudah dibaca', 'Tandai belum dibaca'],
    'vi':['Tài nguyên', 'Nhóm', 'Để trống cho cấp cao nhất', 'Lên', 'Xuống', 'Không có thay đổi', 'Thời gian', 'ID người thao tác', 'Ẩn danh', 'Đối tượng', 'Trạng thái', 'Trước', 'Sau', 'Tải lên', 'Tên tệp', 'Loại', 'Byte', 'ID người tải lên', 'Tải xuống', 'Chỉ chưa đọc', 'Chưa đọc', 'Đã đọc', 'Tiêu đề', 'Nội dung', 'Đánh dấu đã đọc', 'Đánh dấu chưa đọc'],
    'th':['ทรัพยากร', 'กลุ่ม', 'เว้นว่างสำหรับระดับบนสุด', 'เลื่อนขึ้น', 'เลื่อนลง', 'ไม่มีการเปลี่ยนแปลง', 'เวลา', 'รหัสผู้ดำเนินการ', 'ไม่ระบุชื่อ', 'เป้าหมาย', 'สถานะ', 'ก่อนหน้า', 'ถัดไป', 'อัปโหลด', 'ชื่อไฟล์', 'ประเภท', 'ไบต์', 'รหัสผู้อัปโหลด', 'ดาวน์โหลด', 'เฉพาะที่ยังไม่อ่าน', 'ยังไม่อ่าน', 'อ่านแล้ว', 'ชื่อเรื่อง', 'เนื้อหา', 'ทำเครื่องหมายว่าอ่านแล้ว', 'ทำเครื่องหมายว่ายังไม่อ่าน'],
    'tr':['Kaynak', 'Grup', 'Üst düzey için boş bırakın', 'Yukarı taşı', 'Aşağı taşı', 'Değişiklik yok', 'Zaman', 'İşlemi yapanın kimliği', 'Anonim', 'Hedef', 'Durum', 'Önceki', 'Sonraki', 'Yükle', 'Dosya adı', 'Tür', 'Bayt', 'Yükleyen kimliği', 'İndir', 'Yalnızca okunmamışlar', 'Okunmadı', 'Okundu', 'Başlık', 'İçerik', 'Okundu olarak işaretle', 'Okunmadı olarak işaretle'],
    'nl':['Bron', 'Groep', 'Laat leeg voor het hoogste niveau', 'Omhoog', 'Omlaag', 'Geen wijzigingen', 'Tijd', 'Gebruikers-ID', 'Anoniem', 'Doel', 'Status', 'Vorige', 'Volgende', 'Uploaden', 'Bestandsnaam', 'Type', 'Bytes', 'Uploader-ID', 'Downloaden', 'Alleen ongelezen', 'Ongelezen', 'Gelezen', 'Titel', 'Inhoud', 'Markeren als gelezen', 'Markeren als ongelezen'],
}
const [resource,group,top,up,down,unchanged,time,actor,anonymous,target,status,previous,next,uploadFile,file,type,bytes,uploader,downloadFile,unreadOnly,unread,read,title,body,markRead,markUnread] = modules[language]
export const moduleText = {resource,group,top,up,down,unchanged,time,actor,anonymous,target,status,previous,next,uploadFile,file,type,bytes,uploader,downloadFile,unreadOnly,unread,read,title,body,markRead,markUnread}

const notices: Record<Language,[origin:string,profile:string,factor:string,limit:string,component:string]> = {
    en:['Sign-in must use the same origin as the admin panel.','Edit your profile in the application account settings.','Complete two-factor authentication on the application sign-in page.','Maximum file size: 5 MiB','Could not load component'],
    'zh-Hans':['登录地址必须与后台同源','请在应用的账号设置中修改个人资料。','请通过应用登录页完成双因素验证','附件不能超过 5 MiB','无法加载组件'],
    'zh-Hant':['登入網址必須與後台同源','請在應用程式的帳號設定中修改個人資料。','請在應用程式登入頁面完成雙因素驗證','附件不能超過 5 MiB','無法載入元件'],
    ja:['管理画面と同一オリジンでログインしてください。','アプリのアカウント設定でプロフィールを変更してください。','アプリのログイン画面で二要素認証を完了してください。','最大ファイルサイズ：5 MiB','コンポーネントを読み込めません'],
    ko:['관리 화면과 동일한 출처에서 로그인하세요.','앱의 계정 설정에서 프로필을 수정하세요.','앱 로그인 페이지에서 2단계 인증을 완료하세요.','최대 파일 크기: 5 MiB','구성 요소를 불러올 수 없습니다'],
    fr:['La connexion doit avoir la même origine que le panneau.','Modifiez votre profil dans les paramètres du compte de l’application.','Effectuez la double authentification sur la page de connexion de l’application.','Taille maximale : 5 MiB','Impossible de charger le composant'],
    de:['Die Anmeldung muss denselben Ursprung wie die Verwaltung haben.','Ändern Sie Ihr Profil in den Kontoeinstellungen der App.','Schließen Sie die Zwei-Faktor-Authentifizierung auf der Anmeldeseite der App ab.','Maximale Dateigröße: 5 MiB','Komponente konnte nicht geladen werden'],
    es:['El inicio de sesión debe tener el mismo origen que el panel.','Edite su perfil en los ajustes de cuenta de la aplicación.','Complete la autenticación de dos factores en la página de acceso de la aplicación.','Tamaño máximo: 5 MiB','No se pudo cargar el componente'],
    pt:['O início de sessão deve ter a mesma origem do painel.','Edite o perfil nas definições de conta da aplicação.','Conclua a autenticação de dois fatores na página de acesso da aplicação.','Tamanho máximo: 5 MiB','Não foi possível carregar o componente'],
    it:['L’accesso deve avere la stessa origine del pannello.','Modifica il profilo nelle impostazioni dell’account dell’app.','Completa l’autenticazione a due fattori nella pagina di accesso dell’app.','Dimensione massima: 5 MiB','Impossibile caricare il componente'],
    ru:['Адрес входа должен иметь тот же источник, что и панель.','Измените профиль в настройках аккаунта приложения.','Пройдите двухфакторную аутентификацию на странице входа приложения.','Максимальный размер файла: 5 MiB','Не удалось загрузить компонент'],
    ar:['يجب أن يكون لتسجيل الدخول ولوحة الإدارة نفس المصدر.','عدّل ملفك الشخصي في إعدادات حساب التطبيق.','أكمل المصادقة الثنائية في صفحة تسجيل الدخول إلى التطبيق.','الحد الأقصى لحجم الملف: 5 MiB','تعذر تحميل المكوّن'],
    hi:['लॉगिन और व्यवस्थापक पैनल का मूल एक होना चाहिए।','ऐप की खाता सेटिंग में प्रोफ़ाइल बदलें।','ऐप के लॉगिन पेज पर दो-कारक प्रमाणीकरण पूरा करें।','अधिकतम फ़ाइल आकार: 5 MiB','घटक लोड नहीं हुआ'],
    id:['Halaman masuk harus satu asal dengan panel admin.','Ubah profil di pengaturan akun aplikasi.','Selesaikan autentikasi dua faktor di halaman masuk aplikasi.','Ukuran maksimum: 5 MiB','Komponen gagal dimuat'],
    vi:['Trang đăng nhập phải cùng nguồn với trang quản trị.','Sửa hồ sơ trong cài đặt tài khoản ứng dụng.','Hoàn tất xác thực hai yếu tố trên trang đăng nhập ứng dụng.','Kích thước tối đa: 5 MiB','Không thể tải thành phần'],
    th:['หน้าเข้าสู่ระบบต้องมีต้นทางเดียวกับแผงผู้ดูแลระบบ','แก้ไขโปรไฟล์ในการตั้งค่าบัญชีของแอป','ยืนยันตัวตนสองขั้นตอนในหน้าเข้าสู่ระบบของแอป','ขนาดไฟล์สูงสุด 5 MiB','โหลดส่วนประกอบไม่ได้'],
    tr:['Giriş sayfası yönetim paneliyle aynı kaynaktan olmalıdır.','Profilinizi uygulamanın hesap ayarlarından düzenleyin.','Uygulamanın giriş sayfasında iki faktörlü doğrulamayı tamamlayın.','En büyük dosya boyutu: 5 MiB','Bileşen yüklenemedi'],
    nl:['Aanmelding en beheerpaneel moeten dezelfde oorsprong hebben.','Wijzig uw profiel in de accountinstellingen van de app.','Voltooi de tweestapsverificatie op de aanmeldpagina van de app.','Maximale bestandsgrootte: 5 MiB','Kan onderdeel niet laden'],
}
const [origin,profileSettings,factor,limit,component] = notices[language]
export const notice = {origin,profileSettings,factor,limit,component}

const editorLabels:Record<Language,[string,string,string,string,string]>={
    'zh-Hans':['保存并继续编辑','保存并新增','添加一行','暂无记录','加载更多'],
    'zh-Hant':['儲存並繼續編輯','儲存並新增','新增一列','尚無記錄','載入更多'],
    en:['Save and keep editing','Save and add another','Add row','No records','Load more'],
    ja:['保存して編集を続ける','保存して次を追加','行を追加','データなし','さらに読み込む'],
    ko:['저장 후 계속 편집','저장 후 새로 추가','행 추가','기록 없음','더 보기'],
    fr:['Enregistrer et continuer','Enregistrer et ajouter','Ajouter une ligne','Aucun résultat','Charger plus'],
    de:['Speichern und weiter bearbeiten','Speichern und neu anlegen','Zeile hinzufügen','Keine Einträge','Mehr laden'],
    es:['Guardar y seguir editando','Guardar y añadir otro','Añadir fila','Sin registros','Cargar más'],
    pt:['Guardar e continuar a editar','Guardar e adicionar outro','Adicionar linha','Sem registos','Carregar mais'],
    it:['Salva e continua a modificare','Salva e aggiungi altro','Aggiungi riga','Nessun dato','Carica altro'],
    ru:['Сохранить и продолжить','Сохранить и добавить ещё','Добавить строку','Нет записей','Загрузить ещё'],
    ar:['حفظ ومتابعة التحرير','حفظ وإضافة سجل آخر','إضافة صف','لا توجد سجلات','تحميل المزيد'],
    hi:['सहेजें और संपादन जारी रखें','सहेजें और अगला जोड़ें','पंक्ति जोड़ें','कोई रिकॉर्ड नहीं','और लोड करें'],
    id:['Simpan dan lanjutkan mengedit','Simpan dan tambah lagi','Tambah baris','Tidak ada data','Muat lagi'],
    vi:['Lưu và tiếp tục sửa','Lưu và thêm mới','Thêm dòng','Không có dữ liệu','Tải thêm'],
    th:['บันทึกและแก้ไขต่อ','บันทึกและเพิ่มใหม่','เพิ่มแถว','ไม่มีข้อมูล','โหลดเพิ่มเติม'],
    tr:['Kaydet ve düzenlemeye devam et','Kaydet ve yenisini ekle','Satır ekle','Kayıt yok','Daha fazla yükle'],
    nl:['Opslaan en verder bewerken','Opslaan en nog een toevoegen','Rij toevoegen','Geen gegevens','Meer laden'],
}
const [keepEditing,addNext,addRow,noRows,loadMore]=editorLabels[language]
const tablePicker:Record<Language,string>={
    en:'Choose from table','zh-Hans':'从表格选择','zh-Hant':'從表格選取',ja:'表から選択',ko:'표에서 선택',
    fr:'Choisir dans le tableau',de:'Aus Tabelle auswählen',es:'Elegir de la tabla',pt:'Escolher na tabela',
    it:'Scegli dalla tabella',ru:'Выбрать из таблицы',ar:'اختيار من الجدول',hi:'तालिका से चुनें',
    id:'Pilih dari tabel',vi:'Chọn từ bảng',th:'เลือกจากตาราง',tr:'Tablodan seç',nl:'Kies uit tabel'
}
export const editorText={tablePicker:tablePicker[language],keepEditing,addNext,addRow,noRows,loadMore}

const trashLabels:Record<Language,[string,string,string,string,string]>={
    'zh-Hans':['回收站','移入回收站','恢复记录','永久删除','永久删除后，记录和明细无法恢复。'],
    'zh-Hant':['資源回收筒','移至回收筒','還原紀錄','永久刪除','永久刪除後，紀錄和明細無法還原。'],
    en:['Trash','Move to trash','Restore record','Delete permanently','The record and its details cannot be recovered.'],
    ja:['ごみ箱','ごみ箱へ移動','復元','完全に削除','レコードと詳細は復元できません。'],
    ko:['휴지통','휴지통으로 이동','복원','영구 삭제','기록과 세부 정보를 복구할 수 없습니다.'],
    fr:['Corbeille','Mettre à la corbeille','Restaurer','Supprimer définitivement','La fiche et ses détails seront irrécupérables.'],
    de:['Papierkorb','In den Papierkorb','Wiederherstellen','Endgültig löschen','Eintrag und Details können nicht wiederhergestellt werden.'],
    es:['Papelera','Mover a la papelera','Restaurar','Eliminar definitivamente','El registro y sus detalles no se podrán recuperar.'],
    pt:['Lixo','Mover para o lixo','Restaurar','Eliminar definitivamente','O registo e os seus detalhes não poderão ser recuperados.'],
    it:['Cestino','Sposta nel cestino','Ripristina','Elimina definitivamente','I dati eliminati non sono recuperabili.'],
    ru:['Корзина','В корзину','Восстановить','Удалить навсегда','Запись и её данные нельзя будет восстановить.'],
    ar:['المهملات','نقل إلى المهملات','استعادة السجل','حذف نهائي','لن تتمكن من استعادة السجل وتفاصيله.'],
    hi:['ट्रैश','ट्रैश में ले जाएँ','बहाल करें','स्थायी रूप से हटाएँ','रिकॉर्ड और उसका विवरण वापस नहीं मिलेगा।'],
    id:['Sampah','Pindahkan ke sampah','Pulihkan','Hapus permanen','Catatan dan detail tidak dapat dipulihkan.'],
    vi:['Thùng rác','Chuyển vào thùng rác','Khôi phục','Xóa vĩnh viễn','Không thể khôi phục bản ghi và chi tiết.'],
    th:['ถังขยะ','ย้ายไปถังขยะ','กู้คืน','ลบถาวร','ไม่สามารถกู้คืนรายการและรายละเอียดได้'],
    tr:['Çöp kutusu','Çöpe taşı','Geri yükle','Kalıcı olarak sil','Kayıt ve ayrıntıları kurtarılamaz.'],
    nl:['Prullenbak','Naar prullenbak','Herstellen','Permanent verwijderen','De gegevens zijn niet te herstellen.'],
}
const [trash,discard,restore,purge,warning]=trashLabels[language]
export const trashText={trash,discard,restore,purge,warning}
