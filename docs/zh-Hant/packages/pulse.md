# Pulse

Pulse 收集應用程式效能指標，提供慢請求、慢 SQL、慢工作、外部 HTTP、例外、佇列、快取和使用者用量面板。

## 安裝 {#installation}

在應用程式 `Cargo.toml` 中啟用 `pulse` feature。透過 `./artisan` 執行時，將 `"pulse"` 加入 `[features].default` 並保留既有功能。套件探索自動載入 `PulseServiceProvider`；預設應用程式不需額外註冊擴充 Provider。

```sh
./artisan migrate
./artisan vendor:publish --tag=pulse-config
```

支援 PostgreSQL、MySQL、MariaDB 與 SQLite。Provider 註冊三張指標表的遷移，啟動時不查詢這些資料表。設定與範本歸屬套件；發佈的 Rust 設定須接入應用程式編譯型載入器並重新建置。既有檔案預設保留；命中設定快取後不重讀套件環境變數。

在 `testing` 環境停用 Pulse 後，會略過不受支援的儲存連線上的 Pulse 遷移。其他環境會回報該資料庫不受支援。受支援的連線在停用收集時仍會遷移。

多個應用程式共用同一個 MySQL 資料庫且都安裝 Pulse 和 Telescope 時，請在遷移前為各應用程式的儲存連線設定不同的短 `prefix`，並啟用 `prefix_indexes`。例如分別使用 `v_` 和 `l_`。前綴使 Telescope 的外鍵名稱互不衝突。Pulse 產生的彙總索引名稱已占用 61 個字元，MySQL 允許的索引名稱總長度為 64 個字元。 [MySQL 識別字長度限制](https://dev.mysql.com/doc/refman/8.4/en/identifier-length.html)

## 設定 {#configuration}

`PULSE_ENABLED` 控制收集。預設直接寫入資料庫；`PULSE_DB_CONNECTION` 選擇指標連線，`PULSE_STORAGE_KEEP` 預設為 `7 days`。`PULSE_INGEST_BUFFER` 預設 5000，超過時嘗試寫入；一般 HTTP、Artisan 與 Worker 生命週期結束時也會寫入。程序被強制終止或工作取消不保證寫入。

資料庫儲存在每次寫入時重新讀取 `pulse.storage.database.chunk`，在每次清理時重新讀取 `pulse.storage.trim.keep`。常駐程序更新應用程式設定後，下一次操作會使用新的批次大小或保留期。批次大小接受正整數及表示正整數的數字文字，例如 `"2"` 或 `"2e0"`。保留期設為 `null` 時使用七天的預設值。

應用程式也可透過設定指定 `pulse.enabled`。`false`、`null`、`0` 和 `"0"` 等值會關閉收集。經過授權的儀表板仍可顯示已儲存的指標。

需要非同步寫入指標時設定 `PULSE_INGEST_DRIVER=queue`，執行 `./artisan migrate` 和 `./artisan queue:work --queue=pulse`。`PULSE_QUEUE_CONNECTION` 選擇具名 Worker 連線，留空時使用 `QUEUE_CONNECTION`。指定連線時，把連線名稱作為 `queue:work` 的第一個參數。`PULSE_QUEUE` 可以修改佇列名稱。面板快取仍由 `PULSE_CACHE_DRIVER` 或應用程式預設快取設定決定。依佇列驅動的承載大小限制設定 `PULSE_INGEST_BUFFER`。

批次 UUID 與指標在同一資料庫交易中寫入，重複消費只累計一次。批次入列七天後到期。切換前先用原版本處理完 Redis 串流中尚未消費的資料，切換後由框架 Worker 消費已設定的佇列。

`PULSE_CACHE_DRIVER` 選擇原生快取 store，用於伺服器節流、檢查鎖及重新啟動通知。多個程序應共用快取連線與前綴；file 快取僅在共用相同檔案系統時跨程序生效。

每次檢查緩衝區時，Pulse 讀取目前的 `pulse.ingest.buffer` 設定。設定儲存庫接受非負整數及其數字文字，缺少或為空值時使用 5000。嘗試寫入非空批次後，讀取目前的 `pulse.ingest.trim.lottery` 抽樣設定，缺少或為空值時讀取 `pulse.ingest.trim_lottery`。

## 面板與授權 {#dashboard}

預設存取 `/pulse`。`PULSE_PATH` 與 `PULSE_DOMAIN` 自訂入口。本機環境允許存取，其他環境需要原生 `viewPulse` Gate 授權；同時設定應用程式認證與工作階段中介層。分享面板連結時可用 `period=6_hours`、`24_hours` 或 `7_days`。省略週期時顯示最近一小時。瀏覽器上一頁和下一頁會恢復對應週期。面板路徑下的 JSON 指標入口 `/api/metrics` 使用相同授權，接受這些週期、`1_hour` 及簡寫 `1h`、`6h`、`24h`、`7d`。

卡片的排序和用量選項會更新目前網址。如果開啟頁面時沒有該參數，切回預設選項後會移除參數。連結原有的明確參數會保留。

卡片首次進入可視範圍時獨立載入。已開啟的卡片每五秒一起重新整理。背景分頁的各卡片獨立略過 95% 的輪詢，離線時暫停自動重新整理。JSON 指標可用 `cards=servers,queues` 查詢指定卡片。時間範圍、卡片選擇或所請求卡片的參數為陣列或物件時，指標入口回傳 HTTP 400。

```rust
let gate = app.make::<openrust::auth::access::GateRegistry>().await?;
gate.define_guest("viewPulse", |user, _| Box::pin(async move {
    Ok(if user.is_some() {
        openrust::auth::access::Response::allow()
    } else {
        openrust::auth::access::Response::deny("Forbidden")
    })
}));
```

面板使用原生 HTML、JavaScript 與 JSON 介面。透過 `./artisan vendor:publish --tag=pulse-dashboard` 發佈範本；自訂範本保留 `<!-- PULSE_STYLES -->` 和 `<!-- PULSE_SCRIPTS -->` 可注入套件資源。`Pulse::with_css` 接受可信任的應用程式 CSS 路徑或 HTML，去重並追加；`css` 與 `js` 回傳資源 HTML。Rust 將上游多載的 CSS 設定入口表達為 `with_css`。

慢操作卡片預設按最慢耗時排列，可切換為按次數排序。例外預設按次數排列，可切換為按最近發生時間排序。用量顯示請求、慢請求或工作的前十名使用者。面板選擇儲存在頁面 URL。指標入口接受 `slow-requests=count`、`slow-queries=count`、`slow-jobs=count`、`slow-outgoing-requests=count`、`exceptions=latest` 和 `usage=requests|slow_requests|jobs`。

慢操作、例外和快取表格最多顯示 100 列。指標含有更多記錄時，面板顯示截斷提示。

慢操作、例外、用量、快取與佇列卡片會將查詢結果在 `pulse.cache` 中快取五秒。不同時間範圍、排序方式或用量類型分別快取。快取總計和逐鍵明細使用獨立快取項目。伺服器心跳與歷史曲線共用一個快取項目，依時間範圍和伺服器設定區分。 將游標移到卡片標題可查看查詢耗時和執行時間。快取卡片分別顯示總計與逐鍵明細的查詢時間。

佇列卡片顯示所選時間範圍內各佇列的峰值。取樣率大於零且小於一時，峰值估算帶 `~`，提示中可查看原始計數。卡片出現多個連線時，佇列名稱會顯示連線前綴。取樣率為零時顯示已有的原始計數。將游標移到資料點、輕觸資料點，或聚焦圖表後按方向鍵，可查看各時間點的計數。自動重新整理會保留仍在圖中的選取時間。

快取卡片顯示所選時段的命中、未命中和命中率，彙總包括 100 列明細以外的鍵。啟用取樣時，面板用 `~` 標記估算次數。JSON 指標的 `cache_totals` 傳回原始總量和取樣率。

慢速操作、例外和應用程式用量在記錄器取樣率大於零且小於一時顯示估算次數。提示中可查看取樣率和原始計數。JSON 指標透過 `sample_rates` 傳回目前的取樣率，卡片資料保留入庫計數。

伺服器卡片同時顯示最近一次快照和所選時段內的 CPU、記憶體平均歷史。距回報不足 30 秒時標為最近回報。可為 `pulse.dashboard.servers.ignore_after` 設定秒數或 `15 seconds`、`1 minute and 15 seconds` 等相對時長來隱藏過期快照，預設 `null` 會保留。預設按主機名稱升冪。`sort_direction` 可設為 `asc` 或 `desc`。`sort_by` 支援 `name`、`cpu_current`、`memory_current`、`memory_total`、`updated_at`、`recently_reported`、`cpu`、`memory` 和 `storage`。用 `storage.0.used` 等巢狀路徑可選擇特定讀數。數值主機名稱依數值排序。

## 記錄器 {#recorders}

`pulse.recorders` 按型別名稱設定 `CacheInteractions`、`Exceptions`、`Queues`、`SlowJobs`、`SlowOutgoingRequests`、`SlowQueries`、`SlowRequests`、`UserJobs`、`UserRequests` 和 `Servers`。將記錄器設為 `false`，或將其 `enabled` 選項設為 `false`、`0`、`"0"` 或空字串即可關閉。省略 `enabled` 或將其設為 `null` 時預設開啟。`sample_rate` 接受 0 至 1 的數值或數字字串。慢記錄的 `threshold` 以毫秒為單位，可使用數值或數字字串。`ignore` 接受 PHP 分隔符形式的 PCRE 模式。

`Queues`、`UserJobs` 和 `SlowJobs` 按工作顯示名稱比對 `ignore`。例如，透過 `Artisan::queue` 派送的工作會以命令名稱比對。`SlowJobs` 也用工作顯示名稱比對閾值規則及彙總慢工作。每次嘗試從 `JobProcessing` 開始計時，到第一個成功、失敗或例外後釋放事件為止。`sync` 連線不計入。

對於路由名稱以 `livewire.update` 結尾的請求，`SlowRequests` 和 `UserRequests` 使用 `components[0].snapshot` 的 JSON 字串中的 `memo.path`。數字和布林路徑依 PHP 規則轉換為字串。慢請求記錄的 `via` 欄位保留處理路由。快照為空、缺少 `memo.path` 或路徑為 null 時，依更新路由收集。JSON 無效、快照為非空物件或陣列、路徑為物件或陣列時，略過該次收集。Pulse 使用 HTTP 核心已有的請求快照，保持不透明請求本文的未讀取狀態。

這兩個記錄器會在終止中介軟體和延後回呼結束後讀取取樣率、忽略規則和閾值。在此期間修改已註冊記錄器的設定，會套用到同一次請求。Pulse 透過錯誤處理器回報記錄器的設定錯誤，其他記錄器仍可處理同一次請求。

應用將 `Queues` 和 `UserJobs` 放在同一個 `Recorders` 執行個體時，Pulse 分別回報各自的設定錯誤，設定有效的記錄器仍可收集同一筆入隊工作。

`SlowOutgoingRequests` 記錄原生 HTTP 用戶端的每次嘗試，包括失敗及重試。忽略與分組規則在移除 URL 使用者憑證之後執行。自訂傳輸可向 `SlowOutgoingRequests::record_outgoing` 提供絕對 URL 和毫秒耗時，沿用相同規則。

慢請求耗時包含回應終止中介層及延後執行的工作，錯誤回應也會計入。Pulse 保留認證已解析的身分。採集時也可讀取在本次請求的 Pulse 實例上透過 `remember_user` 保留的身分，包括延後工作提供的身分。工作階段守衛的登出事件為本次請求保留登出使用者的身分，後續請求各自解析身分。

`groups` 與按模式設定的 `threshold` 使用有序的 `[[pattern, value], ...]` 表達首次符合規則。例如 `[["/^orders:\\d+$/", "orders:*"]]`；物件形式按 JSON 物件的鍵順序比對。工作取樣以工作 UUID 保持生命週期一致。請求指標使用符合的路由，避免為每個動態 ID 建立指標鍵；外部 HTTP 移除 URL 使用者名稱與密碼。`u` 啟用 Unicode 字元類別。`r` 修飾符需要 PCRE2 10.43 或更新版本。

快取分組的位元組模式可能產生非法 UTF-8。佇列承載和 SQLite 保留原始位元組，Cache 卡片僅在顯示時使用替代字元。PostgreSQL 和嚴格模式 MySQL 在儲存時拒絕非法鍵，非嚴格模式 MySQL 按資料庫的文字規則轉換。

分組模式僅使用 `(*UTF)` 時，零寬比對後若從 UTF-8 碼點內部繼續，會傳回 PCRE2 起始位移錯誤。可新增 `u` 修飾符，讓取代依完整 Unicode 字元推進。

用 `Pulse::graph_bytes` 按原始位元組讀取圖表序列，即使顯示標籤相同也能分辨不同序列。文字版 `Pulse::graph` 要求鍵為有效 UTF-8。

用 `Pulse::set_bytes` 寫入帶原始位元組鍵的儀表值，用 `Pulse::values_bytes` 按原始位元組篩選。SQLite 保留無效 UTF-8 鍵並以資料庫 `Value::Bytes` 傳回。PostgreSQL 和 MySQL 依照欄位編碼與 SQL 模式處理。窮舉比對 `Item` 的自訂篩選器與儲存需要處理 `Item::ByteValue`。非同步收集模式下，自訂儲存需要原子實作 `Storage::store_batch`。

`SlowQueries` 和 `Exceptions` 的 `location` 明確依 PHP 規則判定為假時，來源位置會寫入空值。`false`、`null`、`0` 和 `"0"` 都會關閉位置採集。

`SlowQueries.max_query_length` 接受正整數或等值的數字字串。忽略規則比對完整 SQL，之後記錄器才截短入庫的 SQL。設為 `0` 可保留完整 SQL。

慢查詢 `location` 使用資料庫事件擷取的呼叫位置，Release 建置也可記錄。沒有可用位置時寫入空字串，關閉 `location` 時寫入空值。`Exceptions` 採集框架例外處理器回報的例外（含回報的工作失敗），也採集直接向 Pulse 回報的例外。呼叫 `Pulse::report_exception(error).await?` 可向 Pulse 提交 Rust 錯誤。在錯誤發生處使用 `SharedException::located(error)` 可擷取原始碼檔案與行號。監聽器可訂閱 `NativeExceptionReported::NAME` 讀取原始錯誤。已有型別名稱與位置時，可呼叫 `Pulse::report(class, location)`。僅將錯誤附加到應用程式日誌不會向 Pulse 回報。

`Servers` 預設每個實例 15 秒取樣一次，儲存 CPU、記憶體與磁碟快照；載入設定時預設讀取作業系統主機名稱，建立設定快取時會儲存該值。`PULSE_SERVER_NAME` 可覆寫主機名稱。`PULSE_SERVER_DIRECTORIES` 在 Unix 上使用冒號分隔目錄（`/data:/var/log`），在 Windows 上使用分號（`D:\data;E:\logs`）。`Servers::detect_cpu_using`、`detect_memory_using` 可替換偵測器。

## 自訂指標 {#custom-metrics}

在已啟動的請求、命令或工作中使用 Facade。指標在目前生命週期緩衝，設定與篩選器在應用程式內共用。

```rust
use openrust_pulse::facades::Pulse;

Pulse::record("orders", "completed", Some(120), None).await?
    .count().sum().max().avg();
Pulse::set("deployment", "version", "v1", None).await?;
Pulse::ingest().await?;
let totals = Pulse::aggregate_total(&["orders".into()], "sum", 3600).await?;
```

`record` 回傳 Entry，可選擇 `count`、`min`、`max`、`sum`、`avg`；`only_buckets` 僅寫入彙總。回傳 Entry 與緩衝項目共用彙總旗標，其他欄位遵循 Rust 值所有權，修改副本不會改寫緩衝項目。`set` 為相同型別與鍵保留最後傳入的值。四種時間範圍為 1 小時、6 小時、24 小時和 7 天，圖表填入 60 個時間點。

`filter` 篩選寫入項目；`ignore(future)` 進入時暫停收集，回呼內可用 `start_recording` 暫時恢復，回呼結束或取消時恢復進入前的狀態；`lazy` 延遲產生指標；`handle_exceptions_using` 接收寫入與記錄器錯誤。`flush` 捨棄目前緩衝，`ingest` 立即提交。查詢介面包含 `values`、`graph`、`aggregate`、`aggregate_types` 和 `aggregate_total`。後者接收型別切片並回傳各型別結果，空集合結果為 `None`。

實作 `recorders::Recorder` 的 `name`、`listens` 與非同步 `record`，在套件啟動後的應用程式 Provider 呼叫 `pulse.register(vec![recorder])`，即可監聽原生事件。使用 `recorders()` 檢視註冊實例。Rust 透過編譯型型別與明確事件名稱取代 PHP 類別反射；自訂 HTML 卡片透過發佈範本實現。

若要接入事件分派器以外的應用程式服務，可實作選用的 `Recorder::register(&Application)`。內建的 `SlowOutgoingRequests` 和 `Exceptions` 在明確註冊或透過 Pulse 設定註冊時，使用此入口接入 HTTP 用戶端和例外處理器。各 Recorder 使用建構時傳入的設定儲存庫。

## 使用者 {#users}

用量記錄讀取原生認證已解析的身分。先執行認證中介層或 `Auth::user(request).await?`；投遞佇列工作時可用 `remember_user` 明確關聯操作者。用量卡片顯示姓名和補充資訊，頭像按需載入。預設認證 Provider 提供姓名、電子郵件和頭像。找不到使用者時顯示 ID 和預留頭像。有電子郵件但沒有頭像時，Pulse 使用 Gravatar 雜湊。`Pulse::user` 自訂欄位，或在擴充啟動前綁定 `ResolvesUsers` 自訂使用者鍵與載入行為。Eloquent 認證 Provider 根據主鍵一次查詢多個使用者資料，通用 Provider 繼續按 ID 逐一載入。

## 命令 {#commands}

```sh
./artisan pulse:check
./artisan pulse:check --once
./artisan pulse:work
./artisan pulse:work --stop-when-empty
./artisan pulse:restart
./artisan pulse:clear --type=slow_request --type=slow_query --force
./artisan pulse:purge --force
```

`pulse:check` 將下一次檢查安排在本次檢查開始一秒後，伺服器記錄器按取樣週期工作。`VAPOR_SSM_PATH` 啟用 Vapor 時只檢查一次，`SharedBeat.instance` 為 `vapor`。其他環境下，每次執行命令使用一個 16 位英數字元執行個體識別碼，可加 `--once` 只檢查一次。`pulse:work` 定期清除過期指標，兩輪之間等待一秒。非同步寫入由框架 Worker 執行。`pulse:restart` 通知長期執行的兩類命令結束，由程序管理器重新啟動。`pulse:clear` 與 `pulse:purge` 清理指定型別或全部指標，正式環境需要確認或 `--force`。部署後使用 `./main artisan`。
