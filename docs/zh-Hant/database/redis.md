# Redis

將快取、工作階段或佇列切換到 Redis 前啟用 `redis`。Horizon 依賴 Redis。記錄 Redis 命令使用 `telescope,redis`，跨節點廣播使用 `reverb,redis`。單節點 Reverb 可獨立執行。

在應用程式作用域中呼叫 `openrust::redis::manager()`，或將 `config::redis::Redis` 傳給 `RedisManager::new(&settings)`。`default_connection()` 和 `connection("reports")` 回傳型別化連線，設定錯誤在解析對應名稱時回傳。設定儲存庫和底層連線呼叫請遷移至 `RedisManager::from_repository(repository)`、`raw_connection(Some("reports"))` 和 `purge_raw(None)`。

型別化連線和叢集節點的 URL 不得為空。型別化管理器可使用 `client`、`options` 和 `clusters` 作為連線名稱。匯出至 `database.redis` 或透過 Facade 註冊時，這些名稱仍為保留欄位。

## 設定

在 `config/database.rs` 的 `database.redis` 下定義連線。應用程式提供 `default` 和 `cache` 連線。透過 `REDIS_HOST`、`REDIS_PORT`、`REDIS_USERNAME` 和 `REDIS_PASSWORD` 設定端點及憑證。兩個連線預設共用 `REDIS_DB` 指定的邏輯資料庫，未設定時使用資料庫 0。可用 `REDIS_CACHE_DB` 為快取資料指定獨立的邏輯資料庫。執行 `cache:clear redis` 會清空快取邏輯資料庫的所有鍵，包括同庫的其他用途鍵。

可透過 `REDIS_URL` 設定端點。URL 內的資料庫編號優先於設定的編號。若要讓兩個連線使用同一 Redis 執行個體的不同邏輯資料庫，請省略 URL 中的資料庫路徑。

### Sentinel 主節點探索 {#sentinel}

用戶端並行查詢設定的哨兵，要求超過半數的位址確認同一主節點。請設定三個獨立哨兵，避免同一執行個體使用多個別名。設定兩個時兩者都必須回應；設定三個時容許一個無回應。探索逾時或未達多數時拒絕建立新連線。多數確認無法取代業務寫入的代次檢查，也不會中斷已送出的命令。

同時設定 `REDIS_SENTINEL_SERVICE=orders` 與 `REDIS_SENTINEL_URLS=redis://s1:26379,redis://s2:26379,redis://s3:26379`，讓預設與快取連線自動探索主節點。哨兵憑證分別放入哨兵 URL，資料節點沿用原連線的憑證、邏輯資料庫與 TLS 模式。僅為指定連線啟用時可用 `ConnectionConfig::sentinel("redis://data/4", "orders", ["redis://s1:26379"])`。應用程式須能連線至哨兵回傳的位址。此模式不支援自訂 TLS 憑證檔案。

共用連線最多快取探索結果一秒，位址變更後更換連線。建立阻塞連線、訂閱或重新訂閱時也會探索主節點。探索失敗不會退回靜態主機。容錯移轉仍可能遺失已確認的非同步複寫寫入，訂閱中斷期間的訊息不會補送。結果不明的寫入須依業務鍵核對。

可用 `openrust::config::redis::Redis::from_env(env)?.into_value()?` 建立 `database.redis`。與骨架不同，型別化設定預設讓 `default` 使用資料庫 0，`cache` 使用資料庫 1。URL 中的資料庫編號對兩者生效，明確呼叫 `.database(2)` 可覆寫 URL。連線與回應逾時預設為 1 秒和 5 秒。

執行時可透過 `Redis::add_connection` 註冊具名連線。替換或移除定義不會使已取得的連線失效。`purge` 只清除快取的連線，保留定義。

```rust
use openrust::{config::redis::ConnectionConfig, redis::Redis};
use std::time::Duration;

Redis::add_connection(
    "reports",
    ConnectionConfig::new("redis://127.0.0.1:6379")
        .database(2)
        .response_timeout(Duration::from_secs(10)),
)?;
let reports = Redis::connection(Some("reports"))?;
Redis::remove_connection("reports")?;
```

### 型別化連線 {#typed-connections}

預設連線的快捷指令（如 `redis::set`、`redis::get`、`redis::hset`、`redis::lpush`、`redis::sadd` 和 `redis::zadd`）與 Facade 一樣自動加入鍵前綴。使用 `redis::exists` 和 `redis::del` 時，即使傳入多個鍵，也無需手動加入前綴。

`connection.eval()` 按原樣使用鍵。用戶端先執行 `EVALSHA`，僅在回傳 `NOSCRIPT` 時執行 `SCRIPT LOAD` 並重試。Redis 帳號需要這兩條指令的權限。

`redis::connection("reports")` 和 `redis::default_connection()` 與 Facade 共用連線管理器。原生指令、管線與交易按原樣使用鍵，需要前綴時請明確加入。

```rust
use openrust::redis;

let connection = redis::default_connection()?;
let count: i64 = connection.command("INCR").arg("reports:views").await?;
let (views, ttl): (i64, i64) = connection.transaction(|batch| {
    batch.cmd("GET").arg("reports:views");
    batch.cmd("TTL").arg("reports:views");
}).await?;
```

用 `pipeline` 批次執行指令，用 `transaction` 原子執行一組指令。單機連線的 `subscribe` 和 `psubscribe` 回傳訊息串流。`publish` 原樣傳送字串，其他值序列化為 JSON。透過 `text()` 或 `json::<T>()` 讀取訊息。

### 叢集 {#clusters}

在 `config/database.rs` 的 `database.redis.clusters` 中定義具名的種子節點清單。同名直連和叢集同時存在時，優先使用直連。`options.cluster` 使用 `redis` 選取原生 Redis Cluster。叢集使用資料庫 0，並透過種子節點探索其他節點。

```json
{
  "clusters": {
    "sharded": [
      { "host": "127.0.0.1", "port": 7000 },
      { "url": "redis://127.0.0.1:7001/0" }
    ]
  }
}
```

透過 `Redis::connection(Some("sharded"))` 選取叢集。原生命令接受 Redis 參數。需要多個鍵位於同一槽位時，使用共同的雜湊標籤，例如 `{reports}`。

```rust
use openrust::{redis::RedisResult, support::facades::Redis};

pub async fn cluster_report() -> RedisResult<Option<Vec<u8>>> {
    let connection = Redis::connection(Some("sharded"))?;
    connection.set("{reports}:latest", b"ready").await?;
    connection.get("{reports}:latest").await
}
```

Redis 回傳 `MOVED` 或 `ASK` 時，Redis 用戶端會為內建單鍵操作跟隨重新導向，包括快取鎖。重新導向次數由第一個種子節點的 `max_retries` 限制，設為零時直接回傳重新導向錯誤。連線中斷時 Redis 可能已執行指令，框架會回傳錯誤並讓後續請求重新連線。主節點切換後，後續請求可以找到新的主節點。其他帶鍵的原始指令收到重新導向時，框架用 Redis 的 `COMMAND GETKEYS` 核對全部鍵，確認均屬於目標槽後才跟隨。此機制需要授權 `COMMAND GETKEYS`。核對失敗時回傳原始重新導向錯誤。跨槽指令的部分分片可能已執行，應用程式應按部分成功處理。佇列 Worker 透過 `connect_timeout` 限制單機或叢集專用連線的建立時間。每次阻塞等待由 Worker 單獨限時，不受 `response_timeout` 限制。遷移槽期間，同槽指令涉及的鍵分處兩個節點時，Redis 可能回傳 `TRYAGAIN`，快取標籤的原子操作也適用。

啟用 TLS 時，所有種子都使用 `rediss://`，並將簽發憑證的 CA 加入程序信任庫。用戶端連線至探索到的節點和跟隨重新導向時都會驗證憑證。Redis 回傳空主機名稱時，框架沿用實際回應節點的主機名稱或 IP，並使用重新導向指定的連接埠。

使用私有 CA 或用戶端憑證時，在 `database.redis.options.tls` 中設定 PEM 檔案路徑。`ca` 為選填，用戶端驗證需要同時設定 `cert` 和 `key`。檔案適用於 `rediss://` 單節點連線，以及第一個種子使用 `rediss://` 的叢集。TLS 叢集的每個種子都應使用 `rediss://`。

## 與 Redis 互動

在應用程式作用域內使用 `Redis` 門面。`Redis::get` 回傳可選的位元組值，`Redis::set` 寫入位元組，兩者都會套用 `REDIS_PREFIX`。用 `Redis::connection(Some("cache"))` 選擇其他連線。

```rust
use openrust::{redis::RedisResult, support::facades::Redis};

pub async fn redis_report() -> RedisResult<Option<Vec<u8>>> {
    Redis::set("reports/latest", b"ready").await?;
    Redis::get("reports/latest").await
}
```

使用 `redis::set_ex` 或 `redis::expire` 傳入原生時間區間。正的亞秒時長向上取整。模組函式 `redis::ttl` 回傳 `redis::client::IntegerReplyOrNoOp`：有過期時間的鍵回傳 `IntegerReply(seconds)`，永久鍵回傳 `ExistsButNotRelevant`，不存在的鍵回傳 `NotExists`。需要整數結果時使用 Facade 的 `Redis::ttl`，分別回傳剩餘秒數、`-1` 或 `-2`。

```rust
use openrust::{redis, time::ToSpan};

redis::set_ex("reports/latest", b"ready", 5.minutes()).await?;
redis::expire("reports/latest", 30.seconds()).await?;
let remaining = redis::ttl("reports/latest").await?;
```

使用 `command` 執行原始 Redis 命令。需要套用設定的鍵前綴時，透過門面 `Redis::default_connection()?.key("name")` 建立鍵，再當作命令參數傳入。Pub/Sub 使用獨立連線。對 `redis::default_connection()` 或 `redis::connection(name)` 傳回的型別化連線呼叫 `subscribe` 或 `psubscribe`，再用 `next` 讀取訊息。

單機訂閱斷線後最多用 30 秒恢復原頻道或模式訂閱。重試間隔從 100 毫秒開始倍增，最長為 5 秒。Redis 不會補發斷線期間的訊息。恢復失敗時，訊息串流結束。

單機共用連線超過 5 秒未收到回覆，再次使用前會先發送 `PING`。連線中斷時，`GET` 等指定讀取指令可重試一次。單一指令遭 `READONLY` 明確拒絕後，可更換連線重試一次。逾時或寫入後遺失回覆不會觸發重播。管線和交易不會自動重播。

命令連線中斷後，連線管理器會為後續請求重新連線。結果尚未確認的命令可能回傳錯誤，應用程式應只重試可安全重複的操作。連線重試次數與延遲上下限透過 `REDIS_MAX_RETRIES`、`REDIS_BACKOFF_BASE` 和 `REDIS_BACKOFF_CAP` 設定。

啟用 `redis` 目標的偵錯記錄後，每條指令或每個管線記錄一次，耗時包含內部重試。記錄包含連線名稱、指令、指令數量、耗時毫秒數，失敗時附標準化錯誤碼，不記錄指令參數和伺服器錯誤原文。

## Redis 快取

設定 `CACHE_STORE=redis` 可選擇 Redis 作為預設快取。`REDIS_CACHE_CONNECTION` 指定資料連線，`REDIS_CACHE_LOCK_CONNECTION` 指定鎖連線，預設分別為 `cache` 和 `default`。到期及鎖操作請參閱[快取](../digging-deeper/cache.md)。

將 `REDIS_CACHE_CONNECTION` 或 `REDIS_CACHE_LOCK_CONNECTION` 設定為叢集名稱，可將快取值或個別鎖放在叢集上。跨槽批次讀取維持輸入順序，批次寫入逐項路由。`cache:clear` 清空所有主節點。叢集也支援快取標籤。清除與修剪用法見[快取標籤](../digging-deeper/cache.md#cache-tags)。收到明確的槽重新導向時，快取批次讀取會逐鍵查詢。

僅清除鎖支援獨立的 Redis 邏輯資料庫或獨立的 Redis Cluster。Redis 會清空整個鎖後端。快取連線與鎖連線須指向不同的邏輯資料庫或叢集。涉及叢集時，需允許 `CLUSTER INFO`、`CLUSTER NODES`，直連的一端另需允許 `INFO CLUSTER`，以便框架在清除前辨識指向同一叢集的別名。

## 連線重建與擴充

`RedisManager::purge(name)` 清除連線快取，現有控制代碼仍可使用。`extend(client, creator)` 註冊的工廠接收連線設定和鍵前綴，可解析其他具名連線。同一管理器內出現循環相依時回傳 `RedisError::InvalidConfiguration`。初始化期間替換設定，舊結果不會寫入新快取。未知用戶端不會回退至預設驅動。
