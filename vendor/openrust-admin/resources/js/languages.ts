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

type Labels = [email:string,password:string,signIn:string,signOut:string,verify:string,code:string,recovery:string,
    retry:string,denied:string,home:string,profile:string,dark:string,light:string,overview:string,refresh:string,monitoring:string]
const labels: Record<Language,Labels> = {
    en:['Email','Password','Sign in','Sign out','Verify','One-time code','Recovery code','Retry','This account cannot access the admin panel.','Dashboard','Profile','Dark mode','Light mode','Overview','Refresh','Monitoring'],
    'zh-Hans':['邮箱','密码','登录','退出登录','验证','动态验证码','恢复码','重试','当前账号没有后台访问权限','工作台','个人中心','深色模式','浅色模式','数据概览','刷新统计','运行监控'],
    'zh-Hant':['電子郵件','密碼','登入','登出','驗證','動態驗證碼','復原碼','重試','目前帳號沒有後台存取權限','工作台','個人資料','深色模式','淺色模式','資料概覽','重新整理統計','執行監控'],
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
export const text = {email,password,signIn,signOut,verify,code,recovery,retry,denied,home,profile,dark,light,overview,refresh,monitoring}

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
export function menuLabel(resource:string,label:string) {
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
export const sheetText = {download,upload,choose,headers,size,rows}
