# 快取

快取工廠透過 `definition.name()` 讀取儲存名稱，透過 `definition.config()` 借用型別化設定。例如，替換內建記憶體驅動程式時可比對 `StoreConfig::Memory`。自訂驅動程式可用 `definition.settings::<Options>()?` 借用註冊時傳入的執行期參數。

具名儲存庫使用 `cache::store("redis")?.memo()`。控制代碼在讀取時使用目前的作用域，沒有作用域時直接讀取底層儲存。複製型別化鎖會保留擁有者權杖，副本可以續租或釋放鎖，但不能重複取得仍持有的鎖。偵錯輸出不包含權杖。

自訂快取工廠回傳應用程式錯誤時，用 `?` 傳遞錯誤會保留 HTTP 狀態碼和回應標頭，例如 `503` 和 `Retry-After: 30`。一般後端錯誤仍按內部錯誤處理。

`config::cache::Cache::default()` 預設使用記憶體，應用程式骨架未指定 `CACHE_STORE` 時使用資料庫。用 `cache.add_store("reports", RedisStore::new().connection("reports"))` 註冊 Redis 儲存區，鎖連線預設為 `default`。

用 `registrar.cache().add_store("reports", StoreConfig::custom("archive").settings(options))` 註冊行程內參數。工廠透過 `definition.settings::<Options>()?` 讀取原始 Rust 物件。這類參數無法序列化。需要設定快取時，改用 `json_settings(options)?` 和 `definition.json_settings::<Options>()?`。

向 `CacheManager::build` 傳入 `config::cache::DatabaseStore::new().without_pruning().into()` 可關閉自動清理，預設間隔為一小時。PostgreSQL、MySQL 和 MariaDB 的快取鎖不隨業務交易回滾；SQLite 的鎖加入同一連線上的交易。

同一請求或工作中，型別化 `cache::memo()?` 會記住命中與未命中。透過同一儲存區實例的任一型別化儲存庫寫入（包括 `cache::put`）會使對應鍵的記憶結果失效。清空儲存區會使該實例的所有記憶結果失效。

使用 `cache::manager()?.store("memory")?` 取得行程內的型別化儲存庫。`MemoryStore` 的複本共用值與鎖，清空快取值不會釋放有效鎖。預設儲存區不變。沿用舊值介面時，若 `name` 是 `String`，請使用 `manager.driver(Some(&name))` 或 `manager.store(Some(name.as_str()))`。

使用 `cache::manager()?.add_store("preview", cache::DiscardStore)` 在執行期間註冊或替換儲存區。已取得的儲存庫仍使用原後端。`store_names()` 依名稱排序列出設定和註冊的儲存區，不觸發初始化。`default_store_name()?` 回傳目前預設名稱，`default_store()?` 回傳對應的型別化儲存庫。

透過 `extend` 註冊的字串驅動程式收到的鍵和鎖名已帶有儲存區的 `prefix`，未設定時使用 `cache.prefix`，無須重複加入。共用後端時應使用不同前綴。`flush` 和 `prune` 不接收前綴，清理範圍由驅動程式決定。

`registrar.cache().extend` 接受回傳 `cache::Store` 的非同步工廠。此介面使用 JSON 字串交換資料，以 `Duration` 表示有效期限。動態分派可使用 `cache::ErasedStore`。既有的 `Value` 驅動程式或需要二進位值的驅動程式應匯入 `contracts::cache::Store` 並改用 `extend_value` 註冊。同步的 `CacheManager::extend` 介面不變。

設定 `CACHE_STORE=discard` 可捨棄寫入。讀取一律未命中，鎖不提供互斥保證。自訂驅動程式可用 `cache::add_to_integer("visits", "41", 1)` 執行帶溢位檢查的整數加法。非整數字串和溢位均回傳錯誤。

透過 `registrar.cache().extend("custom", async |app, definition| { ... })` 註冊儲存工廠。用 `definition.name()` 讀取儲存名稱，用 `definition.settings::<Settings>()?` 讀取執行期參數。首次非同步操作啟動初始化。即使該操作逾時，後續讀寫或加鎖仍會等待同一次初始化的結果。初始化錯誤回傳後，下一次操作可重試。

首次存取就需要標籤時，使用 `Cache::tags_async(&["orders"]).await?`。`cache:clear --tags` 也會等待驅動程式就緒。鎖的重試間隔可在首次阻塞等待前設定。

應用程式在 `booted` 回呼執行後檢查快取設定、預設儲存區、已設定的驅動程式和容錯移轉鏈。提供 `cache` 設定區段時，其值必須為物件。設定區段無效、預設儲存區未定義、驅動程式未註冊、容錯移轉清單為空、目標未定義或出現循環參照時，啟動會回傳 `StartupError::Cache`。自訂驅動程式名稱忽略 ASCII 大小寫，儲存區名稱仍區分大小寫。

## 型別化快取值 {#typed-cache-values}

用 `cache::store("redis")?` 選擇具名儲存區，用 `cache::memo()?` 在目前作用域內重用讀取結果。快取值無法解碼時，`get` 和 `pull` 回傳錯誤，`pull` 保留原值。`remember` 將解碼失敗視為未命中，只在回呼成功後寫入新值。

```rust
use openrust::{cache, time::ToSpan};

cache::put("reports:count", 42_u64, 5.minutes()).await?;
let count = cache::get::<u64>("reports:count").await?;
let counts = cache::many::<u64>(["reports:count", "reports:missing"]).await?;
let hits = cache::increment_or_add("reports:hits", 1, 5.minutes()).await?;
```

記憶體、資料庫和 Redis 儲存區支援毫秒級有效期限，適用於型別化的 `put`、`put_many`、`add`、`remember`、`touch`、`increment_or_add` 新建的計數器以及 `flexible` 的兩個時限。

寫入資料庫快取或嘗試取得鎖時，框架會檢查是否需要背景清理。`DB_CACHE_PRUNE_EVERY` 以秒為單位，預設 `3600`。共用快取表和鎖表的程序透過租約協調清理。設為 `0` 可停用自動清理，仍可手動執行 `cache:prune`。

使用 Artisan 的 `cache:prune database` 或呼叫 `cache::store("database")?.prune().await?` 清理過期快取和鎖。命令省略儲存區名稱時使用預設儲存區。記憶體和資料庫儲存區即使沒有過期記錄也回傳 `true`。Redis 自行處理過期，回傳 `false`。

`cache::lock` 回傳 `TypedLock`。鎖被佔用時，`get` 跳過回呼並回傳 `None`。`block(...).get(...)` 等待取得鎖，在回呼結束後釋放。等待逾時回傳 `cache::LockTimeout`（HTTP 423）。直接呼叫 `block(...).await?` 後須自行釋放。用持有者權杖呼叫 `restore_lock` 還原鎖後，可用 `refresh_for` 指定續租時間。

鎖回呼在根交易提交期間被取消時，框架會等提交和提交後回呼結束再釋放鎖。等待不會自動續租，設定租期時要計入回呼和提交所需時間。

`lock.get_renewing(callback).await?` 每次使用新持有者，在輪詢回呼時每隔三分之一租期續租。競爭失敗回傳 `None`，續租失敗捨棄回呼 Future。它無法停止獨立工作或撤銷寫入。驅動須支援依持有者續租，回呼應避免阻塞。

保護業務寫入時，註冊 `openrust::cache::fence::FenceTable` 遷移。開啟業務交易前呼叫 `openrust::cache::fence::Fence::acquire(&db, "orders:33", ttl).await?`，只在取得 `Some(fence)` 後繼續。在相同連線的交易中先呼叫 `fence.guard(&mut tx).await?`，回傳 `false` 或出錯時回滾。檢查會鎖住代次列直到交易結束，請保持短交易。交易之間可用 `fence.refresh(ttl)` 續租，提交後呼叫 `fence.release().await?`。同一資源的代次遞增，不可刪除或回退紀錄。即使 Redis 切換，所有寫入端仍須使用相同的權威寫入資料庫。外部服務須自行檢查 `fence.generation()`。

```rust
let lock = cache::lock("reports:refresh", 30.seconds())?;
lock.block(2.seconds()).get(|| async {
    cache::forget("reports:total").await?;
    Ok(())
}).await?;
```

`cache::flexible` 在新鮮期內直接回傳快取。超過新鮮期但尚未過期時，先回傳快取並安排背景更新。兩個時限都從上次寫入算起。快取過期後，呼叫端等待回呼計算結果。原有 `Cache::flexible` 門面仍在應用程式終止階段更新。

背景更新會在回呼前後檢查底層儲存中的值和版本。任一項缺少或發生變化時，更新工作會放棄寫回。`memory`、`array`、`database` 和單機 Redis 驅動程式以原子操作執行最後一次比較與寫入。其他驅動程式（包括 Redis Cluster）在檢查與寫入之間仍可能發生並行改寫。

自訂字串儲存庫可實作 `Store::replace_pair`。僅在不支援該操作時回傳 `Ok(None)`。比對不符時回傳 `Ok(Some(false))`，更新工作會停止，不再嘗試一般寫入。

```rust
let total = cache::flexible("reports:total", 5.seconds(), 30.seconds(), || async {
    Ok(cache::get::<u64>("reports:count").await?.unwrap_or_default())
}).await?;
```

鍵不存在時，`increment` 和 `decrement` 回傳 `None`。`increment_or_add` 只在建立時設定有效期限。有效期限為零且鍵不存在時，回傳傳入的增量，不建立鍵。

## 設定

在 `config/cache.rs` 透過 `CACHE_STORE` 選擇預設儲存。`array` 使用應用程式記憶體，`file` 使用本機處理程序可共用的目錄，`database` 使用共用的 PostgreSQL、MySQL 或 SQLite 資料庫。

工作階段資料可使用[工作階段快取](../the-basics/session.md#session-cache)。`session` 儲存庫需要有效的 HTTP 工作階段，不支援標籤和快取鎖。

## 資料庫快取資料表 {#database-cache-tables}

對設定的資料庫執行 `./artisan migrate`，套用隨附的 `cache` 和 `cache_locks` 遷移。若缺少該遷移，可用 `make:cache-table` 或別名 `cache:table` 產生。執行產生的 Rust 遷移前須重新建置應用程式。

```sh
./artisan make:cache-table
cargo build
./artisan migrate
```

`cache` 和 `cache_locks` 的 `expiration` 欄位使用 `BIGINT` 儲存 Unix 毫秒，永久紀錄保留十年。升級前停止舊程序，等待使用中的租約結束，清理可捨棄的舊秒級紀錄。自訂表的整數欄位須擴為 `BIGINT`。不要讓仍使用秒的程序共用這些表。

## Memcached {#memcached}

設定 `CACHE_STORE=memcached` 啟用 Memcached。預設位址為 `127.0.0.1:11211`，可用 `MEMCACHED_HOST` 和 `MEMCACHED_PORT` 修改。伺服器啟用 SASL PLAIN 時，一併設定 `MEMCACHED_USERNAME` 和 `MEMCACHED_PASSWORD`。 在 Unix 上，可將 `MEMCACHED_HOST` 設為通訊端的絕對路徑，並設定 `MEMCACHED_PORT=0`。

```dotenv
CACHE_STORE=memcached
MEMCACHED_HOST=127.0.0.1
MEMCACHED_PORT=11211
```

在 `config/cache.rs` 的 `cache.stores.memcached.servers` 設定多個節點。每個節點填寫 `host`、`port` 和選用的正數 `weight`（預設 100）。共用快取的應用程式程序應採用相同的節點及權重。`options` 支援 `connect_timeout_ms`、`timeout_ms`、`max_connections` 和 `max_item_bytes`。設定相同且使用同一個 `MEMCACHED_PERSISTENT_ID` 的儲存庫，會在應用程式中共用連線集區。

快取值使用 OpenRust 編碼。計數器不存在時會回傳 `CacheError::MissingCounter`，遞減最低到零。支援標籤失效與驗證擁有者的鎖定。Memcached 記憶體吃緊時可能淘汰項目，包含鎖定的擁有者記錄。`./artisan cache:clear memcached` 會清空所有已設定節點的資料，涵蓋所有快取前綴。需要限制清除範圍時，可使用專用節點。

## DynamoDB {#dynamodb}

設定 `CACHE_STORE=dynamodb`，並建立以字串欄位 `key` 為分割區索引鍵的 DynamoDB 資料表。預設表名為 `cache`。為數值欄位 `expires_at` 啟用 DynamoDB TTL，服務端即可回收過期資料列。快取讀取會檢查到期時間，即使 DynamoDB 尚未刪除該列。

用 `DYNAMODB_CACHE_TABLE` 指定表名，以 `AWS_DEFAULT_REGION` 指定區域。可以設定 `AWS_ACCESS_KEY_ID`、`AWS_SECRET_ACCESS_KEY` 和選用的 `AWS_SESSION_TOKEN`，也可使用 AWS SDK 憑證鏈。DynamoDB Local 等自訂端點使用 `DYNAMODB_ENDPOINT`。

`config/cache.rs` 中的 `attributes` 支援自訂 `key`、`value` 和 `expiration` 欄位名稱。分割區索引鍵和 TTL 設定需要與資料表一致。快取儲存區使用 JSON、位元組和 DynamoDB 原生數值儲存快取值。`forever` 與省略 TTL 的原子 `add` 會將到期時間設在五年後。

此驅動程式支援驗證擁有者的鎖定。省略租期或設定為零時使用 24 小時。快取標籤和整表清除不可用。可透過 `./artisan cache:forget <key> dynamodb` 刪除單一項目。

## 磁碟快取 {#storage-cache}

透過 `CACHE_STORE=storage` 將快取記錄寫入已設定的檔案系統磁碟。`CACHE_STORAGE_DISK` 指定磁碟，省略時使用應用程式預設磁碟。`CACHE_STORAGE_PATH` 是相對於該磁碟的快取目錄。

```dotenv
CACHE_STORE=storage
CACHE_STORAGE_DISK=local
CACHE_STORAGE_PATH=framework/cache/items
```

本機磁碟與 S3 共用相同的快取介面。到期或無法讀取的記錄視為未命中，後續寫入可以覆蓋到期檔案，清除也可刪除這些檔案。讀取後修改並寫回的操作沒有跨程序原子性。此驅動程式沒有鎖與標籤。

`./artisan cache:clear storage` 會清除快取目錄中所有前綴的檔案。快取路徑為空時，會清除所選磁碟內的檔案。磁碟同時保存一般檔案時，請使用專用快取目錄。

## 空快取儲存 {#null-store}

設定 `CACHE_STORE=null` 即可選擇 `null` 儲存，也可在單次操作用 `Cache::store(Some("null"))` 指定。應用程式未設定預設儲存時，快取管理器也會使用 `null`。讀取一律未命中，寫入及修改 TTL 回傳 `false`，計數回傳 `CacheError::MissingCounter`。刪除、清除項目與清鎖會回傳成功。兩個同名鎖控制代碼都能取得鎖，`null` 儲存沒有互斥能力。

```sh
./artisan cache:forget reports/latest null
./artisan cache:clear null --tags=reports
./artisan cache:clear null --locks
```

## 快取用法

用 `Cache::store(Some("file"))` 選擇具名儲存，也可直接呼叫門面使用預設儲存。快取值支援 JSON 和位元組。正數 `Ttl::Seconds` 設定有效期，`None` 表示永久儲存。傳給 `put` 的 TTL 為零或負數時會刪除該項。`add` 原子插入缺少的項目，`touch` 延長或調整有效期，`pull` 原子讀取並移除。

門面的 `put`、`put_many`、`add`、`touch`、`remember` 和 `flexible` 支援 `10.minutes()` 等原生時間區間。正的不足一秒的時長向上取整至快取儲存的秒級精度。具名儲存庫透過 `Some(Ttl::from(10.minutes()))` 接收相同的時長。

陣列、檔案及資料庫儲存使用應用程式測試時鐘計算快取值的到期時間與鎖租期。應用程式測試可用 `app.travel(...)` 推進時鐘，無需等待真實時間。Redis 和 Memcached 由各自的伺服器時鐘控制到期，阻塞等待鎖使用實際經過的時間。

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache, time::ToSpan};

pub async fn cache_report() -> CacheResult<bool> {
    Cache::put("reports:latest", &Value::from("ready"), 10.minutes()).await
}
```

`cache:forget` 移除一個快取項目。`cache:clear` 清空所選資料儲存，包括共用同一資料表的所有前綴。鎖使用獨立命名空間。檔案及資料庫快取使用 OpenRust 編碼。

```sh
./artisan cache:forget reports/latest file
./artisan cache:clear file
```

### 讀取快取項目 {#retrieving-items-from-the-cache}

`get_or(key, default)` 接受預設值，`get_or_else(key, resolve)` 接受非同步後援閉包。鍵缺少或快取值為 JSON `null` 時使用預設值，命中時略過後援。後端錯誤仍回傳給呼叫端，後援計算的結果只回傳給呼叫端。

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn report_title() -> CacheResult<Value> {
    Cache::get_or_else("reports:title", || async { Ok(Value::from("Untitled")) }).await
}
```

### 型別化讀取 {#typed-cache-reads}

用 `string`、`integer`、`float`、`boolean` 和 `array` 直接讀取，不必傳預設值參數。需要預設值時用 `_or`，例如 `integer_or("reports:limit", 10)`；非同步延遲計算用 `_or_else`。缺少的鍵與快取中的 JSON `null` 使用預設值，命中時不執行預設回呼。快取值型別不符時仍傳回 `CacheError::InvalidType`，不會被預設值掩蓋。數字讀取保留快取本身的有效數字字串轉換，`array` 接受 JSON 陣列和物件。

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn report_limit() -> CacheResult<i64> {
    Cache::integer_or("reports:limit", 10).await
}
```

Redis 保留新寫入的數字字串及其原始寫法。既有整數項目可繼續按整數讀取。增減數字字串時會使用 Redis 指令碼把項目轉成整數，並保留到期時間。

### 批次操作 {#cache-batch-operations}

`get_multiple(keys)` 依輸入順序傳回可選值映射；`get_multiple_or(keys, default)` 用統一預設值填補缺少的鍵與 null。`many_or` 接收逐鍵預設值，`many_or_else` 依鍵延遲計算。每批只讀取一次後端。`set` 和 `set_multiple` 寫入，`delete` 和 `delete_multiple` 移除，`clear` 清空所選儲存庫。批次刪除遇到缺少的鍵會繼續，並在任一鍵缺少時傳回 `false`。

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn report_state() -> CacheResult<Value> {
    let entries = Cache::many_or(&[
        ("reports:title", Value::from("Untitled")),
        ("reports:limit", Value::from(10)),
    ]).await?;
    Ok(entries["reports:title"].clone())
}
```

### 讀取並回填 {#retrieve-store}

`remember` 回傳快取值，未命中時執行計算並寫入快取。`remember_with_warmth` 回傳 `(value, warm)`，命中非空值時 `warm` 為 `true`。`remember_with_warmth_for` 在未命中時根據計算結果設定 TTL。`remember_forever` 和別名 `sear` 將計算結果寫入快取且不設定到期時間。

```rust
use openrust::{cache::{CacheResult, Ttl, Value}, support::facades::Cache};

pub async fn load_report() -> CacheResult<(Value, bool)> {
    Cache::remember_with_warmth("reports:latest", Some(Ttl::Seconds(60)), async {
        Ok(Value::from("ready"))
    }).await
}
```

### 到期後背景更新 {#swr}

`flexible(key, [fresh, expires], resolve)` 接收從同一次寫入開始計時的兩個秒數。在 `fresh` 之前直接讀取快取。在 `fresh` 和 `expires` 之間先回傳舊值，再於成功的回應、命令或工作結束後更新。快取未命中或已到期時，先計算再回傳。

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn refresh_report() -> CacheResult<Value> {
    Cache::flexible("reports:summary", [5, 10], || async {
        Ok(Value::from("ready"))
    }).await
}
```

背景更新使用快取原子鎖。如果其他呼叫端已更新同一代快取，等待執行的更新會略過計算。更新失敗時，舊值可以繼續使用到原定到期時間。`flexible_with` 接受兩個 `Ttl` 和 `FlexibleOptions`，可設定鎖租期、擁有者權杖或失敗後仍更新的 `always_defer`。在應用程式生命週期之外直接呼叫儲存庫時，可讀取舊值直到到期。背景計算需要擷取擁有所有權的值，以便在請求處理函式回傳後執行。

### 取回並刪除 {#retrieve-delete}

`pull_or(key, default)` 和 `pull_or_else(key, resolve)` 支援預設值。兩者先執行儲存庫的原子 `pull`，項目缺少或值為 `null` 時再使用預設值。兩個呼叫同時取回同一非空項目時，只有一個能取得該值。

## 快取記憶化 {#cache-memoization}

用 `Cache::memo(None)` 選擇預設儲存庫，或用 `Cache::memo(Some("redis"))` 選擇具名儲存庫。首次查詢會存取後端，同一 HTTP 請求或佇列工作內的重複查詢會重用命中及未命中結果。透過記憶化儲存庫修改項目會先清除對應的記憶體結果，再寫入後端。一般儲存庫的寫入在記憶體結果失效後或下一個請求、工作中可見。 在框架管理的生命週期之外，每次呼叫都會建立獨立的記憶化儲存庫。從已結束的生命週期保留的儲存庫會直接讀取後端。

```rust
use openrust::{
    cache::{CacheResult, Value},
    contracts::cache::Repository as _,
    support::facades::Cache,
};

pub async fn report() -> CacheResult<Option<Value>> {
    let cache = Cache::memo(Some("redis"))?;
    let _ = cache.get("reports/latest").await?;
    Cache::memo(Some("redis"))?.get("reports/latest").await
}
```

在支援標籤的儲存上，可用 `Cache::memo(Some("redis"))?.tags(&["reports", "daily"])?`。同一生命週期內，完全相同的有序標籤清單會共用命中和未命中，改變順序或重複項目會選取其他標籤群組。透過記憶化標籤儲存庫寫入會使對應鍵失效。呼叫標籤儲存庫的 `flush()` 會清空後端所選標籤，並使該儲存的所有標籤群組快照失效。呼叫 `clear()` 會清空整個儲存，包括一般快取值。呼叫 `flush_memoized()` 只清除所選標籤群組的記憶化結果。

在 Redis 上，`flush_stale().await?` 會轉送給所選標籤，清理到期索引參照，並保留有效值及記憶化結果。透過獨立的一般 Redis 儲存庫清空標籤後，本生命週期仍可讀取已記憶化的舊結果，直到記憶化檢視使它們失效。

## cache 輔助工具 {#the-cache-helper}

`cache!()` 或 `openrust::support::cache()` 取得目前應用程式的快取管理員。呼叫 `.store(None)?` 取得預設儲存庫。`cache!(key).await?` 回傳 `Option<Value>`，`cache!(key, default).await?` 支援預設值。

寫入形式接受至少一組鍵值和 `Option<Ttl>`。此函式只寫入第一項。需要寫入全部項目時使用 `Cache::put_many`。

```rust
use openrust::{cache, cache::{CacheResult, Ttl, Value}};

pub async fn report() -> CacheResult<Value> {
    cache!({ "reports:latest" => Value::from("ready") }, Some(Ttl::Seconds(60))).await?;
    cache!("reports:latest", Value::from("pending")).await
}
```

## 儲存庫設定 {#cache-repository-settings}

`get_name`、`get_store` 和 `get_event_dispatcher` 分別讀取已設定的儲存庫名稱、底層儲存空間和事件分派器。具名儲存庫停用快取事件後仍可讀取名稱。建立標籤儲存庫時，會繼承來源儲存庫的名稱、事件分派器和預設有效時間。

`put_with_default` 使用 `get_default_cache_time`，初始為 3600 秒，`None` 表示永久。明確的 `put(key, value, None)` 也永久儲存。`Cache::set_default_cache_time`、`set_store` 和 `set_event_dispatcher` 修改實際共用的預設儲存庫，既有控制代碼也能觀察變化；具名儲存庫上的同名方法修改該儲存庫。複製會複製設定並共用後端。`get_store` 傳回擁有所有權的 `Arc`，替換後端後，先前取得的後端仍有效。實作 `Store` 時，`get_prefix` 傳回 `Cow<str>`，讓配接器安全跟隨後端變化。

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn cache_report() -> CacheResult<bool> {
    let repository = Cache::store(Some("redis"))?;
    repository.set_default_cache_time(Some(60));
    let reports = repository.tags(&["reports"])?;
    reports.put_with_default("latest", &Value::from("ready")).await
}
```

## 管理器與擴充 {#cache-manager-extensions}

`get_default_driver` 和 `set_default_driver` 讀取或修改目前應用的預設選擇。`store(Some("name"))` 重用已解析儲存庫，`resolve("name")` 建立新實例。`build(config)` 隨需建構儲存，`repository(store, config)` 包裝自訂後端。`forget_driver(None)` 忘記目前預設實例，`forget_drivers(&["first", "second"])` 接收清單，`purge` 移除所選實例；既有控制代碼仍有效。

`extend` 註冊自訂驅動建立器。巨集綁定實際選中的儲存庫，同一應用管理器下的具名、標籤和記憶化儲存庫共用巨集註冊表，應用之間隔離。`mixin` 接收具名 `CacheMacro` 回呼和替換開關；`has_macro`、`flush_macros` 和 `macro_call` 分別檢查、清空和呼叫。未知巨集傳回 `CacheError::UnknownMacro`。

```rust
use openrust::{cache::CacheResult, support::facades::Cache};

pub async fn register_report_macro() -> CacheResult<()> {
    Cache::r#macro("report", |repository, _| Box::pin(async move {
        repository.get_or("reports:title", "Untitled".into()).await
    }))?;
    let _title = Cache::macro_call("report", vec![]).await?;
    Ok(())
}
```

新儲存庫在建立時取得事件分派器。修改應用的分派器綁定後，用 `refresh_event_dispatcher` 更新已解析儲存庫；`set_event_dispatcher` 明確修改預設儲存庫。`set_application` 只改變後續解析使用的應用，不丟棄既有儲存庫和建立器；正在解析的操作保留原應用。嵌入多個應用時應明確控制此生命週期操作。

`lock_with_owner` 接收明確的擁有者權杖，`restore_lock` 用該權杖還原所有權。記憶化包裝器使用獨立的 3600 秒預設時長，不帶儲存庫名稱和外層分派器；實際後端存取與事件仍由被包裝儲存庫處理。

## 快取標籤 {#cache-tags}

使用 `Cache::tags` 操作預設儲存，或透過 `Cache::store(Some("array"))?.tags(...)` 指定儲存。`array`、`redis`、`failover` 和 `null` 接受標籤。目前直接選擇其他儲存時會回傳不支援標籤的錯誤。

```rust
use openrust::{
    cache::{CacheError, Ttl, Value},
    contracts::cache::Repository as _,
    support::facades::Cache,
};

async fn store_report() -> Result<bool, CacheError> {
    Cache::tags(&["reports", "daily"])?
        .put("latest", &Value::from("ready"), Some(Ttl::Seconds(60)))
        .await
}
```

讀取時傳入完全相同的標籤順序，包括重複項目。呼叫 `Cache::tags(&["daily"])?.flush().await?` 可使所有帶有 `daily` 標籤的項目失效。一般鍵及僅含無關標籤的項目會保留。標籤透過切換世代失效。`array` 和 `failover` 的舊項目無法再依標籤讀取，依原 TTL 到期。直接選擇 Redis 儲存時，還會分批刪除舊世代的實際鍵。Redis 在同一指令碼內寫入項目並更新索引，清理舊世代期間仍可寫入新世代。

呼叫 `Cache::tags(&["daily"])?.flush_stale().await?` 可清理指定 Redis 標籤的到期參照。它保留有效快取值和其他標籤索引。傳入空清單時不存取 Redis。

執行 `./artisan cache:prune-stale-tags redis` 可清理整個儲存。兩種方式都以 Redis 伺服器時間與有序集合記錄的到期時間判斷參照是否到期，也會移除值鍵已不存在的參照。清理只修改索引，快取值與仍存在的永久項目參照均會保留。可指定儲存名稱，或省略以使用預設儲存。

指定 `array` 等內建非 Redis 儲存時，命令會直接成功結束。例如，即使預設快取儲存是 Redis，執行 `./artisan cache:prune-stale-tags array` 也會保留 Redis 標籤索引。

在 Redis Cluster 中，儲存層級的清理也會在負責該儲存標籤插槽的主節點尋找標籤索引。若 Redis 淘汰了索引登記集合，清理可重新發現仍存在的索引、移除過期參照並保留有效值。若待回收世代的索引與登記都已遺失，清理也會移除對應的待回收記錄。清理也會移除格式無效的待回收世代識別碼。命令在同一插槽內每批最多檢查 128 個待回收世代。仍有有效索引參照的世代會保留，讓後續按標籤清空時可以繼續處理。

在 Redis Cluster 中，`flush_stale()` 會尋找所選標籤各世代仍存在的索引，也會移除這些標籤中已無索引參照或格式無效的待回收記錄，包括索引已被淘汰的世代。所選標籤的索引遺失後，即使沒有待回收記錄，也會移除殘留的索引登記。能確定歸屬所選標籤的異常登記也會移除，其指向的 Redis 鍵會保留。無法識別標籤歸屬的異常登記可透過儲存層級命令清理。仍有有效參照的待回收世代會保留，供後續按標籤清空時繼續處理。

即使標籤索引的登記已遺失，索引鍵型別異常也會使清理失敗。清理範圍內的待回收集合型別異常時，清理也會失敗。命令以狀態碼 1 結束，恢復正確的鍵型別後可重新清理。

Redis Cluster 插槽遷移期間，清理批次涉及缺少的鍵，或同一批次的鍵分布於不同節點時，Redis 可能回傳 `TRYAGAIN`。此時 `flush_stale()` 回傳錯誤，`cache:prune-stale-tags` 以狀態碼 1 結束。插槽遷移完成後可重試同一清理。已完成的批次會保留結果，重試時會略過已移除的參照。

如果 Redis Cluster 中的標籤清空中斷，可再次執行 `./artisan cache:clear redis --tags=artists`，繼續刪除舊世代的值。重試時會分批清理已退役的世代，並移除格式無效的世代識別碼。如果 Redis 鍵型別異常，命令會以狀態碼 1 結束。恢復正確的鍵型別後即可重試。

在 Redis Cluster 上，框架依連線前綴和儲存前綴為標籤命名空間選擇一個雜湊槽，讓值與標籤索引可透過 Lua 原子更新。當 `forget` 或 `pull` 移除某個標籤索引的最後一個成員時，同一次原子更新也會移除該索引的登記。按標籤清空和到期清理都分批掃描標籤索引。遇到格式錯誤或指向目前儲存標籤命名空間之外的參照時，只移除索引參照，保留其指向的鍵。到期清理也會移除無效的索引登記。如果標籤清空中斷並留下待回收的舊世代，到期清理會在該世代的索引清空時移除對應記錄。一般快取鍵繼續按叢集規則分片。單槽成為瓶頸時，可使用不同儲存或前綴分散標籤快取負載。

## 原子鎖

用 `Cache::lock` 建立鎖的控制代碼。`get` 嘗試一次，`block` 在限定時間內等待。持有者可釋放或更新有效的鎖。跨處理程序釋放時，用持有者權杖呼叫 `Cache::restore_lock`。使用有限租期可在處理程序提前結束後復原。

### 跨處理程序檔案鎖 {#managing-locks-across-processes}

同一主機上的檔案快取會透過本機檔案系統上的同一快取目錄協調多個處理程序。在 Windows 上，可把取得鎖的處理程序權杖傳給釋放端的 `Cache::restore_lock`。兩個應用程式應使用相同的鎖目錄與快取前綴。

### 鎖定狀態與重試間隔 {#lock-status}

`is_locked().await?` 查詢後端是否持有鎖。`is_owned_by(token).await?` 比對指定權杖，`is_owned_by_current_process().await?` 比對目前控制代碼的權杖。`is_owned_by(None).await?` 檢查是否沒有擁有者。狀態查詢不會取得鎖或續期。`null` 儲存庫始終回報未鎖定，擁有者查詢使用目前控制代碼的權杖。

`between_blocked_attempts_sleep_for(milliseconds)` 設定傳回之控制代碼的 `block` 和 `block_with` 重試間隔，預設為 250 毫秒。間隔為 0 時，每次重試前會讓出 Tokio 執行權。

鎖租期、重試間隔與等待時長支援原生時間區間。`block_for` 等待取得鎖，持鎖執行回呼的 `block_with` 接收相同的時間參數。還原的控制代碼可透過 `refresh_for(10.seconds())` 延長仍有效的鎖租期。直接傳入的租期必須為正數。既有選用 `Duration` 介面仍支援驅動程式預設租期。

```rust
use openrust::{cache::CacheResult, support::facades::Cache, time::ToSpan};

pub async fn ready_for_report() -> CacheResult<bool> {
    let mut lock = Cache::lock("report", 10.seconds())?
        .between_attempts(25.milliseconds())?;
    lock.block_for(2.seconds()).await?;
    let owned = lock.is_owned_by_current_process().await;
    lock.release().await?;
    owned
}
```

### 持鎖執行回呼 {#lock-callbacks}

用 `get_with` 嘗試一次，或用 `block_with` 等待。兩者接管鎖的控制代碼，在回呼傳回時釋放鎖，包含回呼出錯的情況。鎖被占用時，`get_with` 傳回 `None`。等待逾時則由 `block_with` 傳回 `CacheError::LockTimeout`。取得失敗時均不會呼叫回呼。

```rust
use std::time::Duration;

use openrust::{
    cache::{CacheResult, Ttl, Value},
    support::facades::Cache,
};

pub async fn cache_report() -> CacheResult<Option<bool>> {
    Cache::lock("report", Some(Duration::from_secs(10)))?
        .get_with(|| async {
            Cache::put("reports/latest", &Value::from("ready"), Some(Ttl::Seconds(60))).await
        })
        .await
}
```

Future 被取消或回呼 panic 時，Tokio 會排程清理。執行階段結束而無法清理時，有限租期可讓鎖到期。

### 並行限制 {#concurrency-limiting}

`Cache::without_overlapping(key, callback).await?` 對同一個鍵一次只執行一個回呼，最多等待 10 秒。`without_overlapping_with(key, callback, lock_for, wait_for, owner)` 以秒指定租期和等待時間，並接受選用的擁有者權杖。租期為零時使用驅動程式的預設值。無法取得鎖時回傳 `CacheError::LockTimeout`。

使用 `Cache::funnel` 允許多個回呼並行執行。各應用程式執行個體須使用同一個共用鎖儲存空間、快取前綴、限制器名稱和並行上限。租期應涵蓋回呼的執行時間，到期後其他呼叫端可以取得該名額。`null` 儲存庫允許所有呼叫通過。

```rust
use openrust::{cache::CacheResult, support::facades::Cache};

pub async fn generate_report() -> CacheResult<&'static str> {
    Cache::funnel("reports:generate:")?
        .limit(3)
        .release_after(60)
        .block(10)
        .then_with(|| async { Ok("generated") }, |_| async { Ok("busy") })
        .await
}
```

用 `limit` 設定並行名額。租期預設 60 秒，等待預設 3 秒，`sleep(milliseconds)` 預設 250 毫秒。`block(0)` 只掃描一次名額。`then(callback)` 回傳 `CacheError::LimiterTimeout`，`then_with(callback, fallback)` 可在回呼中處理該錯誤。可用 `Cache::store(Some("redis"))?.funnel(name)?` 選取具名儲存庫。缺少原子鎖能力的儲存庫回傳 `CacheError::LocksUnsupported`。

### 清除快取鎖 {#clearing-cache-locks}

使用 `Cache::flush_locks().await?` 清除預設儲存的鎖，或用 `Cache::store(Some("database"))?.flush_locks().await?` 指定儲存。Artisan 也可以指定儲存名稱。

```sh
./artisan cache:clear database --locks
./artisan cache:clear redis --tags=reports,daily
```

清鎖命令會清除所選鎖儲存內的所有鎖，包括共用相同後端的其他前綴。陣列和檔案儲存分別保存鎖與一般項目。資料庫需要獨立的鎖資料表。Redis 會清空整個專用鎖資料庫。同一 Redis 執行個體應使用不同的邏輯資料庫編號。不同入口設定相同編號時，快取儲存區會先核對 Redis 執行個體識別碼，連線需允許 `INFO SERVER`。

僅清除鎖支援獨立的 Redis 邏輯資料庫或獨立的 Redis Cluster。Redis 會清空整個鎖後端。快取連線與鎖連線須指向不同的邏輯資料庫或叢集。涉及叢集時，需允許 `CLUSTER INFO`、`CLUSTER NODES`，直連的一端另需允許 `INFO CLUSTER`，以便框架在清除前辨識指向同一叢集的別名。 [Redis 叢集設定](../database/redis.md)

`--tags` 會清除符合標籤的項目。同時使用非空的 `--tags` 與 `--locks` 會失敗。

## Redis 儲存

設定 `CACHE_STORE=redis`，使用 [Redis 連線](../database/redis.md)儲存快取。原子取出使用 Redis `GETDEL`，此操作需要 Redis 6.2 或更新版本。

`cache:clear redis` 清空快取儲存所用的整個邏輯資料庫，包括同一資料庫內其他前綴的鍵。使用獨立邏輯資料庫的鎖連線仍保留其鎖。

## 快取容錯移轉 {#cache-failover}

字串儲存庫傳回無效 JSON 時不會觸發容錯移轉。型別化儲存庫的 `has` 仍傳回鍵存在，`get`、`many` 和 `pull` 傳回解碼錯誤並保留原值。`remember` 可在回呼成功後取代原值。

容錯移轉儲存庫保留建立時已解析的成員實例。用 `add_store` 替換成員後，原儲存庫的讀寫和鎖仍使用舊實例。要啟用新成員，呼叫 `manager.forget_driver(Some("failover"))?` 後重新解析容錯移轉鏈。切換前應先完成在舊後端持鎖的工作。

設定 `CACHE_STORE=failover` 可將 `failover` 設為預設快取儲存。`config/cache.rs` 中該驅動程式的 `stores` 清單決定嘗試順序。應用程式預設先嘗試 `database`，再嘗試 `array`。需要優先使用 Redis 時，可設定為 `["redis", "database", "array"]`。

儲存區發生故障後會略過 10 秒，冷卻結束後由首個請求重試。最後一個儲存區不受冷卻限制。快取未命中、回傳 `false` 或值型別錯誤不會觸發切換。所有儲存區均失敗時回傳最後一個錯誤。主要儲存區恢復後，備援儲存區中的寫入可能無法讀取。

在應用程式事件分派器中監聽 `openrust::cache::events::CacheFailedOver`，可得知新發生的儲存錯誤。事件包含 `store_name` 和 `exception` 錯誤訊息。同一儲存連續回傳錯誤只會產生一次事件，經過一次該儲存未回傳錯誤的操作後，再次回傳錯誤才會重新觸發。鎖的建立、還原、續期、釋放與清理只使用第一個儲存區，即使它正在冷卻也不會切換。

```rust
use openrust::{
    cache::{CacheManager, CacheResult, Value},
    contracts::cache::Repository as _,
};

pub async fn cache_status(manager: &CacheManager) -> CacheResult<Option<Value>> {
    manager.store(Some("failover"))?.get("status").await
}
```

## 新增自訂快取驅動程式 {#adding-custom-cache-drivers}

為後端實作 `openrust::contracts::cache::Store`，在服務提供者的 `boot` 階段註冊驅動程式，並確保註冊早於首次解析儲存。下例使用獨立記憶體儲存示範註冊方式。

```rust
use std::sync::Arc;

use openrust::{cache::ArrayStore, support::facades::Cache};

Cache::extend("project", |manager, config| {
    manager.repository(Arc::new(ArrayStore::new()), config)
})?;
```

在 `config/cache.rs` 中將具名儲存的 `driver` 設為 `project`。工廠會收到快取管理器和完整儲存設定。透過 `manager.get_container()` 取得應用程式服務，透過 `manager.repository(..., config)` 保留儲存名稱與事件設定。儲存解析為同步操作，回呼負責建立後端，非同步 I/O 放在個別快取操作中。

具名儲存庫會在首次存取時建立，後續繼續沿用。替換工廠後，可呼叫 `Cache::forget_driver(Some("reports"))?` 或 `Cache::purge(Some("reports"))?`，下次解析就會使用新工廠。`Cache::build(config)?` 會依指定設定即時建立獨立儲存庫。

## 快取事件 {#cache-events}

透過應用程式事件分派器監聽 `CacheHit::NAME`、`KeyWritten::NAME` 和 `CacheLocksFlushed::NAME` 等事件。`openrust::cache::events` 中的事件帶有所選儲存名稱。讀寫事件提供呼叫端傳入的鍵和適用的有序標籤。批次讀取先分派 `RetrievingManyKeys`，再逐一分派命中或未命中事件。

在 `config/cache.rs` 的個別儲存設定加上 `events: false` 可停用該儲存庫的事件。容錯移轉儲存庫預設停用，底層各儲存仍依自身設定分派。記憶化儲存庫存取底層時會分派事件，命中記憶化快照的重複讀取沒有額外事件。

同步監聽器失敗時，操作會回傳錯誤。寫入前的監聽器失敗會阻止寫入，寫入後的監聽器失敗會保留已寫入的值。原子 `pull` 的讀取及刪除前置事件均在儲存操作前分派。

測試快取命中時，先寫入 `reports/latest`，再透過已啟動的 `TestApp` 讀取並確認：

```rust
use openrust::{cache::events::CacheHit, contracts::cache::Repository as _};

let events = app.fake_events(&[CacheHit::NAME]).await?;
let _ = cache.get("reports/latest").await?;
events.assert_dispatched(CacheHit::NAME);
```


## 查詢與恢復鎖

`Lock` 契約提供 `current_owner()` 查詢後端 owner，不取得鎖；`force_release()` 強制釋放鎖，不檢查目前控制代碼的 owner。`LockProvider::restore_lock(name, owner)` 使用保存的 owner 識別重建控制代碼。trait 物件也可直接呼叫這些方法；恢復控制代碼不會取得鎖或續租。
