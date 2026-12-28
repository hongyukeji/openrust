# Telescope 應用除錯

## 安裝與設定 {#configuration}

Telescope 將應用診斷資訊寫入獨立資料庫表，並提供需要授權的診斷面板。在應用 `Cargo.toml` 的 `[features].default` 中加入 `telescope`，保留既有功能，然後執行：

```sh
./artisan telescope:install
# 重新建置應用，載入發布的設定與 Provider。
./artisan migrate
```

安裝器發布 `config/telescope.rs`、`app/providers/telescope_service_provider.rs`，登記模組與 Provider。重複安裝保留現有檔案。套件探索負責註冊套件服務與遷移；Provider 啟動不會查詢 Telescope 資料表。

`TELESCOPE_ENABLED` 預設為 true；`TELESCOPE_PATH` 預設為 `telescope`；`TELESCOPE_DOMAIN` 可限制路由網域。`TELESCOPE_DRIVER` 預設為 `database`。儲存使用 `storage.database.connection` 與 `storage.database.chunk`（預設 1000）。套件遷移登記在預設連線；使用其他儲存連線時，須先在該連線登記 `TelescopeServiceProvider::migrations()` 再遷移。設定快取使用已儲存的快照；修改設定後重新啟動常駐程序。

`TELESCOPE_DOMAIN` 使用小寫主機名稱。Telescope 排除該主機的請求，受信任代理提供的主機名稱也會參與比對。比對時忽略連接埠。

每個 `watchers.<Name>Watcher.enabled` 開關對應 `TELESCOPE_<NAME>_WATCHER` 環境變數；複合名稱使用底線，例如 `TELESCOPE_CLIENT_REQUEST_WATCHER`。發布的設定包含各 Watcher 選項。`only_paths`、`ignore_paths`、`ignore_commands` 限制蒐集範圍。路徑比對先移除應用程式路徑兩端的斜線，再進行一次百分號解碼。根路徑用 `/` 比對。非空的 `only_paths` 優先於 `ignore_paths`。暫停狀態與監控標籤使用應用設定的快取。

設定儲存庫中的 `false`、`0`、`"0"` 和空字串可關閉全域蒐集或單一 Watcher 的 `enabled` 選項。全域值為 `null` 時關閉蒐集。Watcher 的 `enabled` 省略或為 `null` 時沿用預設開啟行為。

`install:init`、`install:full` 及其內部命令 `install:resources` 預設不蒐集，避免在資料庫與套件資源準備完成前存取診斷儲存。

## 授權與過濾 {#authorization}

存取 `/telescope` 或自訂路徑。安裝的應用 Provider 預設允許本機環境，其他環境在自訂授權回呼前拒絕存取。回呼應使用應用已驗證身分與權限。面板及所有 API 路由保留 `web` 與 Telescope `Authorize` 中介軟體；寫入操作使用框架請求偽造防護，接受同源 Fetch 中繼資料或有效工作階段 CSRF 權杖。

安裝的 Provider 在本機記錄全部診斷，其他環境預設保留可回報例外、失敗請求與工作、排程工作，以及包含監控標籤的紀錄。在應用 Provider 中使用 `Telescope::filter`、`filter_batch`、`tag` 自訂策略。回呼設定跨執行作用域共用；待寫紀錄按 HTTP 請求、Artisan 命令與佇列嘗試隔離。`without_recording(future).await` 抑制巢狀記錄，並在正常完成或取消後恢復原狀態。

請求密碼與授權標頭預設遮罩；安裝的 Provider 在非本機環境額外隱藏 CSRF 與 Cookie。`hide_request_parameters`、`hide_request_headers`、`hide_response_parameters` 可增加名稱，巢狀參數使用點路徑。啟用敏感業務蒐集前，應審查事件酬載、郵件與日誌內容。

請求參數的遮罩規則也適用於診斷記錄中的請求 URL、重新導向目標以及 `Location` 和 `Referer` 標頭。陣列查詢欄位省略索引時，符合的索引規則會遮罩該欄位路徑下的所有附加值。其他查詢值保留原有編碼與順序。

## Watcher 與記錄 {#watchers}

Watcher 涵蓋請求、查詢、例外、日誌、工作、批次、快取、HTTP 用戶端、命令、排程工作、郵件、通知、模型、事件、Gate、檢視、Redis 命令及 Dump。原生生命週期事件提供實際資料，待寫紀錄透過框架延遲回呼寫入；強制終止程序無法保證寫入。

請求記錄包含框架依可信代理設定解析的用戶端 IP，以及已載入的工作階段資料。可用 `hide_request_parameters` 遮罩請求輸入和工作階段中的敏感欄位。請求耗時以整毫秒記錄。PHP 配置器峰值沒有對應的原生單請求讀數。

可用 `ignore_http_methods` 依方法名稱排除請求，比對時忽略大小寫。也可用 `ignore_status_codes` 依回應狀態碼排除。用 `TELESCOPE_RESPONSE_SIZE_LIMIT` 設定入站請求觀察器的 `size_limit`。它接受 `1.5` 等有限非負數，預設值為 `64`。觀察器將緩衝文字或 JSON 的字元數除以 1,000，取整數後與上限比較。設為 `1.5` 時最多保留 1,999 個字元。

直接在任一 HTTP 觀察器的選項中設定 `size_limit` 時，`false` 使用零上限，`true` 允許記錄任意長度的緩衝文字或 JSON。入站按完整千字元向下取整，出站保留小數。選項省略或設為 `null` 時使用預設值。

兩個 HTTP 觀察器都忽略字母大小寫辨識 `text/plain`，也適用於 `Content-Type` 的引號參數含非 ASCII 位元組的情形。

Blade 回應的請求記錄包含實際範本路徑和明確繫結資料，包括組合器寫入的值。檢視物件使用唯讀投影。可用 `data.token` 等回應參數路徑遮罩繫結資料。

請求診斷也記錄已讀取的純文字及已解析的 multipart 上傳資訊。上傳資訊包含用戶端檔名與十進位 KB 大小。

`openrust_telescope::watchers` 下的 18 類公開結構均實作 `Watcher`。應用 Provider 可使用 `new(options)` 建構並呼叫 `register(app).await?`；獨立註冊前先關閉對應預設設定項，避免重複監聽。套件 Provider 也使用同一入口。`QueryWatcher` 支援 `slow`，`EventWatcher` 支援 `ignore` 模式。預設忽略框架事件；在解析的服務上呼叫 `telescope.ignore_framework_events.store(false, std::sync::atomic::Ordering::Release)` 可開啟，設定僅在目前應用內共用。

`QueryWatcher` 的 `slow` 閾值以毫秒計，接受 `"100"` 等數字文字。設為 `null` 時關閉自動 `slow` 標記。

應用事件可實作 `Event::properties()` 提供 JSON 診斷快照；Rust 不會反射任意結構欄位。事件監聽器名稱來自實際的派送器註冊。模型載入計數使用原生 Eloquent 生命週期。郵件保留原始 mailable 與佇列旗標。地址欄位記錄電子郵件地址到名稱的對應，缺少地址時記錄空 JSON 陣列。預覽使用瀏覽器沙箱，下載提供擷取的 MIME 郵件。

排程工作詳情優先顯示工作的明確時區，其次顯示 `app.schedule_timezone`，缺少該設定時顯示應用程式時區。明確設為 `null` 時，未指定時區的工作在診斷中保留空值。透過 `schedule:run` 或 `schedule:finish` 執行的工作會出現在排程記錄中。手動 `schedule:test` 由 CommandWatcher 記錄。

排程工作資料包含透過 `user("account")` 設定的帳號。未設定帳號時，JSON 值為 `null`。帳號的執行方式見[工作排程](../digging-deeper/scheduling.md#background-tasks)。

使用 `openrust::support::dump(&value).await?` 記錄 Debug 傾印。蒐集需要啟用面板傾印監看或設定 `TELESCOPE_DUMP_WATCHER_ALWAYS=true`。此方法不攔截 `dbg!`、`println!` 或同步集合傾印方法。請求輸入記錄使用已解碼資料，不讀取尚未消費的本文串流。Redis 觀察涵蓋透過 `Connection::query_command` 成功執行的命令；管線與專用阻塞傳輸不在此觀察路徑內。

Dumps 面板開啟時每兩秒檢查新記錄。需要從其他程序蒐集時，請選擇可共用的快取儲存庫。

其他清單開啟時也會檢查新記錄。發現新記錄後可點選 **Load new entries**，或啟用 **Auto load entries** 自動重新整理。瀏覽器會記住這項設定。

普通清單在每頁依族群雜湊合併記錄。指定族群雜湊篩選後會逐筆顯示相符記錄。工作清單一律逐筆顯示，並在原列更新待處理工作的狀態。

QueryWatcher 可記錄 `Connection::server_version()` 和 `Connection::thread_count()` 所執行 SQL 的應用呼叫位置。模型工廠直接插入、單筆與批次建立的 SQL 也可記錄呼叫位置，包括傳入父模型、使用自訂狀態及靜默建立的入口。延遲寫入使用 `lazy` 或 `lazy_with_parent` 建立回呼時的呼叫位置。

Eloquent 的 `value`、`sole_value`、`value_or_fail` 以及宣告式查詢的 `value_column` 將實際執行的 SQL 歸到建立 Future 的呼叫行。

集合的 `fresh_with`、借用模型的 `related_model_at` 與 `morph_model`，以及建構器的 `eager_load_relations`，同樣在實際查詢時記錄對應的應用程式呼叫位置。

萬用字元關聯篩選查詢已儲存的多型類型時，Telescope 會記錄呼叫探索入口的應用程式程式碼行，例如 `where_has_morph_all` 或 `with_where_relation_path_all`。

`exists_or`、`doesnt_exist_or` 和 `update_or_insert` 系列的條件檢查及寫入歸到外層呼叫行。回呼中發起的新查詢保留其自身位置。

查詢建構器的產生主鍵、依子查詢插入、衝突更新和批次增減也可記錄呼叫位置。在支援的資料庫上，帶回傳欄位的插入及 PostgreSQL 的 `UPDATE FROM` 使用同樣的來源。

執行環境未提供可靠位置時，來源位置與堆疊影格保持空值。Gate 項目使用 Rust 授權入口擷取的最近合格呼叫位置。同一應用程式內巢狀授權時，可回到外層授權的呼叫位置。`ignore_packages` 排除相依套件來源，包括自訂 `CARGO_HOME` 下的 Cargo 登錄檔和 Git checkout。`ignore_paths` 依編譯器實際記錄的路徑子字串篩選。如果發布重映射移除了相依套件目錄結構，可用 `ignore_paths` 設定獨立的重映射相依前綴。沒有通過篩選的呼叫來源時，仍會記錄授權結果，檔案和行號留空。Query 項目會使用已擷取的最近一處合格資料庫呼叫位置。一次分頁呼叫觸發的計數、頁面資料和預先載入查詢都可指向同一行應用程式碼。Eloquent 寫入也可記錄應用程式的呼叫位置，包括靜默寫入和交易內寫入。直接關聯查找、批次讀取和游標也可記錄應用程式的呼叫位置。首次延遲載入、模型與集合的明確關聯載入及關聯計數可記錄應用程式呼叫位置。關聯建立、靜默儲存、批次寫入和先讀後寫操作產生的 SQL 可歸到應用程式呼叫行。一次多對多中介表操作產生的讀取和寫入可歸到同一行。Schema 的建表、改表和目錄查詢也可歸到應用程式呼叫位置。透過外鍵限制包裝器執行的回呼查詢會保留回呼內的呼叫行。已擷取的應用呼叫位置全部遭篩除時，查詢不會寫入。入口尚未提供應用呼叫位置的查詢仍可記錄，檔案和行號留空。不透明 Rust 回呼無法提供檢視 composer 名稱。伺服器記錄已緩衝的 JSON／文字回應，套用回應參數遮罩及字元長度限制；不讀取不透明本文或串流，標示為 `Not Captured`。處理器／控制器名稱與實際路由中介軟體型別來自路由器。HTTP 用戶端會記錄傳給 `as_multipart()` 的欄位，以及透過 `attach_body()` 或 `attach_file()` 附加的檔名、十進位 KB 大小和標頭。`attach()` 將原生 `Part::text` 和可解碼為 UTF-8 的 `Part::bytes` 記錄為欄位值。其他位元組及串流部件記錄檔名、已知大小和設定標頭。附件串流由傳輸層讀取，未知長度顯示為 `null`。同名欄位保留首次出現的位置，值取最後一個部件。欄位名稱從 `0` 開始按順序連續編號時，診斷記錄為 JSON 陣列。面板提供清單、過濾、詳情、監控標籤與記錄控制，未重現上游 Vue 介面或頭像功能。

需要重複名稱或為部件個別設定標頭時，可向 `as_multipart().post()` 傳入有序的描述項清單。每項包含 `name` 和 `contents`，內容支援字串、數字或布林值，且不能為 `null`。部件也可指定 `filename` 和 `headers`。multipart 物件可以混用一般欄位和描述項。透過 `attach()` 登記的部件在傳入的資料之後傳送。 傳送浮點欄位時採用上游預設的 14 位有效數字，診斷中保留原始數值。非空欄位預設帶有部件層級的 `Content-Length`，呼叫端可以明確指定。

請求中介軟體把 multipart 改為其他媒體類型時，成功診斷使用原部件描述，並遮罩設定的敏感部件標頭。原清單為空時，可解碼改寫後的 JSON 或表單。連線失敗時，診斷依據實際傳送的媒體類型及緩衝本文。

`Collection::related_models` 或 `Collection::morph_models` 載入缺少的關聯時，查詢可歸到開啟批次的呼叫行。重用已載入關聯時不會新增查詢。

應用程式從非同步包裝器發起查詢或授權時，可使用 `Db::with_caller(run_queries()).await` 或 `gate.with_caller(run_checks()).await` 登記呼叫行作為備用來源。其中 `gate` 是目前應用程式的授權實例。包裝器內較近且符合篩選條件的位置優先。範圍僅涵蓋該 Future 的輪詢，另外啟動的工作須在自身入口登記。

明確的路由解析器呼叫 `HasMany::resolve_route_binding` 時，Query Watcher 可將查詢歸到該行。一對一、多型一對一和穿越一對一關聯的 `is` 與 `is_not` 若執行 SQL，也會記錄應用程式的呼叫行。

透過 `with_join_row` 使用型別化多對多關聯時，Query Watcher 將 `sync` 和 `toggle` 執行的 SQL 歸到各自的應用程式呼叫行。

匯入 `openrust::database::DatabaseCursorExt` 後，呼叫 `cursor.try_next_with_source().await?` 可將 SQL 歸到讀取下一項的呼叫行。使用標準串流介面消費時，記錄可用的游標建立位置。

出站診斷會記錄 JSON 或表單欄位，也可記錄 GET 網址中傳入的查詢參數。表單欄位保留原始純量型別，同名欄位在診斷中顯示最後一項。建構器的查詢選項仍用於實際傳送的 URL。原始參數為空時，診斷可依請求中介軟體改寫後的內容類型解碼已緩衝的 JSON 或表單本文。重試回呼變更實際傳送的本文時，診斷仍會保留非空的原始參數。從原始 JSON 本文解碼時，空物件和鍵名從 `0` 開始按順序連續的物件顯示為陣列。透過用戶端傳入的結構化 JSON 會保留巢狀物件的形狀。

發生重新導向後，回應診斷顯示最終網址，並保留首次呼叫的 GET、JSON 或表單輸入。後續請求的 `Host` 由目標網址重新產生，診斷顯示記錄時的主機和連接埠。連線失敗會使用例外攜帶的請求，只解碼媒體類型受支援的緩衝本文。

## 查詢與命令 {#commands}

```sh
./artisan telescope:list request --limit=20
./artisan telescope:list exception --tag=production --json
./artisan telescope:show latest:exception --full
./artisan telescope:show latest --type=query,log --json
./artisan telescope:pause
./artisan telescope:resume
./artisan telescope:prune --hours=48 --keep-exceptions
./artisan telescope:clear
```

`list` 接受 `--tag`、`--batch`、`--family` 與 `--before` 序號游標。`show` 接受 UUID、無歧義 UUID 前綴、`latest` 或 `latest:{type}`。可用 `--type` 篩選同批次記錄。批次摘要顯示查詢總耗時、慢查詢、重複查詢群組和快取命中率。請求詳情顯示已記錄的控制器、中介層與使用者資訊。例外與失敗工作詳情顯示已記錄的錯誤訊息與呼叫堆疊。詳情依項目類型顯示欄位，查詢 SQL 和日誌訊息完整顯示。本文區塊和批次欄位依顯示寬度截斷，`--full` 可展開。JSON 始終保留擷取內容。清單顯示每筆記錄的相對時間。詳情同時顯示相對時間及記錄的 UTC 時間戳記。啟用 ANSI 輸出時，清單和詳情以顏色區分狀態、嚴重程度及查詢標記。

`--before` 使用十進位序號，`--batch` 使用介面顯示的 UUID。兩個篩選條件均由儲存資料庫依自身規則比較。

清單將空篩選值或單獨的 `0` 視為未指定。逗號分隔的標籤清單仍可包含 `0`。游標文字 `00` 會篩選序號小於零的項目。超過帶號 64 位元整數上限的純數字 `--limit` 使用該上限。

`prune` 以應用時鐘計算截止時間，預設保留 24 小時。`--hours=0.5` 將截止時間設在目前時間之前 30 分鐘。負數將截止時間移到未來。`--keep-exceptions` 保留例外紀錄。`clear` 刪除全部 Telescope 紀錄、標籤與監控列。保留策略由應用排程器執行。`telescope:publish` 發布設定，`--force` 覆寫該檔案。獨立程式碼可用 `EntriesRepository` 實作建立 `Telescope` 並明確呼叫 `store().await`；應用 Provider 可在首次解析 Telescope 前替換此契約。Provider 可為 `telescope:clear` 個別繫結 `ClearableRepository`，並為 `telescope:prune` 個別繫結 `PrunableRepository`。兩個命令預設使用已設定的 `EntriesRepository`。
