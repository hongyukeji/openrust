import { language } from './languages'

const labels:Record<typeof language,[string,string,string,string,string,string,string,string]>={
    'zh-Hans':['收藏','取消收藏','最近访问','清空记录','关闭右侧','标签栏','面包屑','全屏'],
    'zh-Hant':['收藏','取消收藏','最近瀏覽','清除記錄','關閉右側','分頁列','麵包屑','全螢幕'],
    en:['Favorites','Remove from favorites','Recently visited','Clear history','Close tabs to the right','Tab bar','Breadcrumbs','Full screen'],
    ja:['お気に入り','お気に入りから削除','最近のページ','履歴を消去','右側を閉じる','タブバー','パンくずリスト','全画面'],
    ko:['즐겨찾기','즐겨찾기 해제','최근 방문','기록 지우기','오른쪽 탭 닫기','탭 표시줄','탐색 경로','전체 화면'],
    fr:['Favoris','Retirer des favoris','Pages récentes','Effacer l’historique','Fermer à droite','Barre d’onglets','Fil d’Ariane','Plein écran'],
    de:['Favoriten','Aus Favoriten entfernen','Zuletzt besucht','Verlauf löschen','Rechte Tabs schließen','Tableiste','Brotkrumennavigation','Vollbild'],
    es:['Favoritos','Quitar de favoritos','Visitas recientes','Borrar historial','Cerrar a la derecha','Barra de pestañas','Ruta de navegación','Pantalla completa'],
    pt:['Favoritos','Remover dos favoritos','Visitas recentes','Limpar histórico','Fechar à direita','Barra de abas','Caminho','Ecrã inteiro'],
    it:['Preferiti','Rimuovi dai preferiti','Visite recenti','Cancella cronologia','Chiudi a destra','Barra delle schede','Percorso','Schermo intero'],
    ru:['Избранное','Убрать из избранного','Недавние страницы','Очистить историю','Закрыть справа','Панель вкладок','Путь','Во весь экран'],
    ar:['المفضلة','إزالة من المفضلة','الزيارات الأخيرة','مسح السجل','إغلاق علامات التبويب على اليسار','شريط التبويب','مسار التنقل','ملء الشاشة'],
    hi:['पसंदीदा','पसंदीदा से हटाएँ','हाल के पेज','इतिहास मिटाएँ','दाईं ओर के टैब बंद करें','टैब बार','नेविगेशन पथ','पूर्ण स्क्रीन'],
    id:['Favorit','Hapus dari favorit','Terakhir dikunjungi','Hapus riwayat','Tutup tab di kanan','Bilah tab','Jalur navigasi','Layar penuh'],
    vi:['Yêu thích','Bỏ yêu thích','Truy cập gần đây','Xóa lịch sử','Đóng bên phải','Thanh thẻ','Đường dẫn','Toàn màn hình'],
    th:['รายการโปรด','ลบออกจากรายการโปรด','เข้าชมล่าสุด','ล้างประวัติ','ปิดแท็บด้านขวา','แถบแท็บ','เส้นทาง','เต็มหน้าจอ'],
    tr:['Favoriler','Favorilerden kaldır','Son ziyaretler','Geçmişi temizle','Sağdakileri kapat','Sekme çubuğu','Gezinti yolu','Tam ekran'],
    nl:['Favorieten','Uit favorieten verwijderen','Onlangs bezocht','Geschiedenis wissen','Rechts sluiten','Tabbladbalk','Navigatiepad','Volledig scherm'],
}
const [favorites,remove,recent,clear,closeRight,tabs,crumbs,fullscreen]=labels[language]
export const shortcuts={favorites,remove,recent,clear,closeRight,tabs,crumbs,fullscreen}
