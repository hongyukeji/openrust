# Reverb

Redis 統計回覆缺失、無效或逾時時，介面會回傳 HTTP 503。帶有 `info` 的發布請求在統計失敗前可能已投遞事件，請勿直接重送。

簽章端點 `POST /apps/{app}/users/{user}/terminate_connections` 會中斷指定應用程式中該使用者的 Presence 連線和透過 `pusher:signin` 登入的連線，包括尚未訂閱頻道的連線。其他應用程式不受影響。

取消訂閱或中斷連線時，Redis 僅在訂閱識別碼仍相符時移除線上成員，避免延遲的清理請求誤刪新訂閱。

Redis 續租會核對訂閱識別碼。同一連線重新訂閱同一頻道後，舊續租請求的延遲結果不會中斷新訂閱。

Redis Presence 訂閱僅在收到最新訂閱請求的首次確認後生效。過期或重複確認不會重播成員快照。

同一連線使用新的有效簽章重新訂閱 Presence 頻道時，會替換成員資料。更新同一使用者的資料不會重複通知加入。

`Frame.data` 已改為 `serde_json::Value`。用戶端事件直接傳遞物件、陣列和 null。REST 發布及協定訊息的字串資料可用 `as_str()` 讀取。共用 Redis 的 Reverb 節點須同步升級。

WebSocket 訂閱頻道名稱含前綴最多 164 個字元。超長時，服務在授權前回傳 `pusher:subscription_error`，類型為 `InvalidChannelName`，狀態為 `4300`。

未知應用程式 Key 現在會完成 WebSocket 升級，不再回傳 HTTP 404。Reverb 在關閉連線前傳送 `pusher:error` 訊息：未知應用程式為 `4001`，來源不允許為 `4009`，連線數超限為 `4004`。

正常關閉時，Reverb 停止接收該連線的新出站訊息，嘗試依序送出已排入佇列的訊息後再關閉連線。寫入失敗或逾時會終止傳送。

多個連線同時寫入時，服務依可用 CPU 平行度排程傳送批次。通訊端等待寫入時會釋出傳送許可。

Reverb 依序寫入已就緒的訊息框架，每批最多 64 個，不等待湊滿。每批寫入逾時為 10 秒。

`reverb:start --debug` 記錄連線、訂閱、取消訂閱及訊息中繼資料。診斷佇列最多容納 1,024 筆記錄，滿時略過新日誌，不等待終端寫入。

至少設定一個應用程式。不同應用程式的 ID 和 Key 分別保持唯一，ID、Key 和 Secret 均不得為空或只有空白。啟動錯誤會指出設定問題，不顯示憑證值。

Unix 上獨立執行的 `reverb:start` 會嘗試將開啟檔案數的軟上限提高到硬上限，macOS 上提高的目標最多為 10,240。既有上限不會降低。託管服務沿用主程序設定。

請透過應用程式執行檔執行 `reverb:start`。擷取輸出的 Artisan 呼叫會回傳結束碼 1，不啟動服務。

## 安裝

在應用程式 `Cargo.toml` 的 `[features].default` 清單中加入 `reverb`，保留已有功能。此功能註冊 Reverb Provider、`reverb` 廣播驅動程式與 Artisan 命令。原始碼命令使用 `./artisan`。

套件本身提供預設伺服器設定，啟用 feature 不會產生 `config/reverb.rs`。需要應用覆寫時執行 `./artisan vendor:publish --tag=reverb-config`，在 `config/mod.rs` 的模組宣告與設定映射中分別加入 `mod reverb;` 與 `("reverb".to_owned(), reverb::load(env)?),`，然後重新建置。明確執行 `install:init --extensions=reverb` 會發布並登記此設定；重複初始化保留既有自訂，除非傳入 `--force`。

使用 `REVERB_APP_ID`、`REVERB_APP_KEY` 和 `REVERB_APP_SECRET` 設定監聽端與發佈端共用的憑證。用戶端使用公開金鑰及 WebSocket 位址，秘密金鑰保留在伺服器端。

## 執行服務

設定 `REVERB_ENABLED=true` 使用預設的內嵌模式。啟動應用程式時會繫結 HTTP 和 Reverb 兩個監聽器。`REVERB_SERVER_HOST`、`REVERB_SERVER_PORT` 與 `REVERB_SERVER_PATH` 設定 Reverb 監聽器。`REVERB_HOST`、`REVERB_PORT` 與 `REVERB_SCHEME` 設定廣播驅動程式的發佈目標。本機監聽器未設定 TLS時，使用 `REVERB_SCHEME=http`。

內嵌模式和 `reverb:start` 都可直接提供 HTTPS 和 WSS。用 `REVERB_SERVER_TLS_CERT` 指定 PEM 憑證鏈，用 `REVERB_SERVER_TLS_KEY` 指定私密金鑰檔案。憑證和私密金鑰在同一檔案時可省略後者。相對路徑以應用程式根目錄為起點。直接向該監聽器發佈時設定 `REVERB_SCHEME=https`。未設定憑證時監聽器使用 HTTP 和 WS。

用 `REVERB_APP_ALLOWED_ORIGINS` 設定逗號分隔的主機名稱模式，例如 `example.com,*.example.com`。預設值為 `*`。`REVERB_APP_MAX_CHANNELS_PER_CONNECTION` 預設允許每個連線訂閱 1000 個不同頻道。超額新訂閱傳回 `pusher:subscription_error`（4300），取消訂閱釋放名額。

設定 `REVERB_APP_RATE_LIMITING_ENABLED=true` 限制每個連線收到的文字和二進位 JSON 訊框。`REVERB_APP_RATE_LIMIT_MAX_ATTEMPTS` 和 `REVERB_APP_RATE_LIMIT_DECAY_SECONDS` 預設均為 60。超限傳回錯誤 4301，設定 `REVERB_APP_RATE_LIMIT_TERMINATE=true` 還會中斷連線。

連線靜默 `REVERB_APP_PING_INTERVAL` 秒後，伺服器傳送心跳。再過一個間隔仍無回應時，伺服器傳送錯誤 4201 並關閉連線。使用 WebSocket 控制訊框的用戶端會收到控制訊框 Ping。`REVERB_APP_ACTIVITY_TIMEOUT` 在交握時告知用戶端。

需要獨立程序時，設定 `REVERB_MODE=standalone` 並透過 Artisan 啟動：

```sh
./artisan reverb:start --host=127.0.0.1 --port=8080
./artisan reverb:restart
```

`reverb:start --hostname=edge.example.com` 會在綁定位址旁顯示用戶端連線的主機名稱，預設讀取 `REVERB_HOST`。實際綁定由 `--host` 和 `--port` 決定。使用 `--debug` 在終端機顯示連線、協定事件和發布診斷。

重新啟動命令會將訊號寫入應用程式快取。同一部主機可使用 `CACHE_STORE=file` 共用訊號。獨立程序收到訊號後會關閉監聽器和連線，可由程序管理器再次啟動。內嵌程序隨應用程式關閉及重新啟動。

## 廣播與擴展 {#broadcasting-and-scaling}

設定 `BROADCAST_CONNECTION=reverb`，依[廣播文件](../digging-deeper/broadcasting.md)啟用私人與在線頻道授權。Pusher 通訊協定用戶端連線至設定前綴下的 `/app/{key}`。正式環境可在應用程式的 `allowed_origins` 設定受信任的主機名稱，由反向代理終止 TLS。

將設定的 Reverb 前綴轉送至 Reverb 監聽器，保留請求路徑、查詢字串和 WebSocket 升級。頻道授權與使用者驗證路由轉送至應用程式 HTTP 監聽器。廣播驅動程式透過 TLS 代理發佈時，設定 `REVERB_SCHEME=https`。

`reverb` 和 `pusher` 連線透過 HTTPS 發布時，預設校驗憑證及主機名稱。使用私有 CA 時，在 `config/broadcasting.rs` 對應連線的 `client_options.verify` 中設定 PEM CA 憑證包的絕對路徑：

```rust
serde_json::json!({
    "client_options": { "verify": "/etc/openrust/reverb-ca.pem" }
})
```

該憑證包取代此連線的預設信任根，伺服器憑證鏈和主機名稱仍須相符。憑證包無法讀取、無效或為空時，解析連線立即失敗。省略 `verify` 或設為 `true` 使用平台信任；`false` 關閉憑證校驗，僅適合隔離的本機除錯。此設定尚未提供其他 Guzzle 用戶端選項。

單一執行個體未設定 Redis 位址時可直接處理本機廣播。部署多個執行個體時，各節點使用同一個 `REDIS_URL`，或設定 `REDIS_HOST` 與相關連線參數，Reverb 會自動啟用跨節點轉送。明確設定 `REVERB_SCALING_ENABLED` 可以覆寫自動選擇。同一應用程式的節點共用應用程式憑證與擴展頻道，並使用相同版本的 OpenRust Reverb。多個應用程式共用擴展頻道時須使用不同的應用程式 ID。

`REDIS_TIMEOUT` 以秒為單位設定 Redis 連線及命令逾時。在線成員操作最多等待兩秒，叢集統計最多等待十秒收集節點回覆。設定更短的 `REDIS_TIMEOUT` 時，這兩類操作也受該值限制。

訂閱在線頻道時，用戶端會收到全域成員清單和人數。同一使用者建立多個連線仍只計一人，其他訂閱者只會看到該使用者首次加入與最後一次離開。Redis 可用時，節點正常結束會移除其連線。節點異常結束後，仍有訂閱者的節點大約每 2 秒檢查一次，清理已逾 10 秒租期的連線。新訂閱傳回成員清單前也會清理過期連線。

Redis Pub/Sub 跨節點投遞已簽署的 HTTP 發佈和已授權的用戶端事件。用戶端事件只傳送給同一應用程式、同一頻道的其他訂閱連線，排除傳送者的連線。節點失去 Redis 訂閱時會關閉本節點的在線頻道連線，由用戶端在恢復後重新連線並訂閱。事件盡力投遞，斷線期間錯過的事件不會補送。

節點與 Redis 斷開時，向該節點發起的簽章使用者事件發佈回傳 HTTP `503`。健康節點仍可向自己的訂閱者投遞。它的成功回應只確認 Redis 已受理，連線在隔離節點上的使用者可能錯過該事件。

## Pusher HTTP API 與快取頻道 {#pusher-http-api}

向 `POST /apps/{id}/events` 或 `POST /apps/{id}/batch_events` 傳送簽章請求。批次請求的 `batch` 陣列依序投遞，每項包含事件名稱、頻道、JSON 編碼的 `data`，以及選用的 `socket_id` 和 `info`。伺服器先驗證整批資料，再投遞事件。兩個端點都可以回傳所要求的頻道統計。

請求本文不是 JSON 物件時傳回 HTTP 400。欄位驗證失敗時傳回 HTTP 422，JSON 物件以欄位名稱為鍵、錯誤訊息陣列為值。例如 `batch.1.data` 表示第二筆事件的 `data`。驗證失敗時整批都不會發佈。

使用簽章 GET 請求查詢 `/apps/{id}/connections`、`/apps/{id}/channels`、`/apps/{id}/channels/{channel}` 或 `/apps/{id}/channels/{channel}/users`。頻道清單可用 `filter_by_prefix` 篩選，透過 `info` 選擇 `subscription_count`、`user_count` 或 `cache` 等欄位。啟用 Redis 擴充後，監聽器等待所有收到統計請求的節點回覆，並移除重複的在線頻道使用者 ID。缺少回覆時傳回 HTTP 503。如果發佈請求含有 `info`，統計逾時時事件可能已經送達，重試發佈可能重複投遞。

`/apps/{id}/connections` 只統計至少有一個有效訂閱的連線，同一連線只計一次。未訂閱的連線仍占用連線名額。查詢頻道成員時，頻道不存在傳回 HTTP 404，非在線頻道傳回 HTTP 400，回應本文均為 `{}`。

簽章 REST 請求的 `auth_timestamp` 與伺服器時間相差不得超過 600 秒。傳送已簽章的 `POST /apps/{id}/users/{user}/terminate_connections`，關閉目前應用程式中以該使用者身分登入的連線，以及以該成員身分訂閱在線頻道的連線。已登入的連線即使沒有訂閱也會中斷。啟用 Redis 擴充時，傳回 `{}` 表示終止指令已發佈，各節點隨後關閉符合條件的連線。

帶有 `cache-`、`private-cache-` 或 `presence-cache-` 前綴的頻道，在訂閱成功後重播最近一次事件。快取為空時傳送 `pusher:cache_miss`。頻道授權依然適用。遵循 Reverb 的快取生命週期，各監聽器在有本機訂閱者時保留快取，最後一位本機訂閱者離開後清除。

## 瀏覽器用戶端 {#echo-client}

安裝 `pusher-js`。將 `wsPath` 設為伺服器前綴，根路徑用 `""`。正式環境請啟用 TLS。

```js
import Pusher from "pusher-js"

const client = new Pusher("your-public-app-key", {
  cluster: "local",
  wsHost: window.location.hostname,
  wsPort: 8080,
  wsPath: "/socket",
  forceTLS: false,
  enabledTransports: ["ws"],
  channelAuthorization: {
    endpoint: "/broadcasting/auth",
    transport: "ajax",
    headersProvider: () => ({
      "X-CSRF-TOKEN": document.querySelector('meta[name="csrf-token"]').content,
    }),
  },
})

client.subscribe("news").bind("article.updated", event => console.log(event))
client.subscribe("private-orders.42")
client.subscribe("presence-rooms.42")
```

私有和在線頻道需要工作階段、CSRF 中繼標籤和頻道守衛。用戶端重新連線後會重新訂閱。

## Pusher Channels {#pusher-channels}

`reverb` Cargo 特性也會註冊 `pusher` 廣播驅動。設定 `BROADCAST_CONNECTION=pusher`、`PUSHER_APP_ID`、`PUSHER_APP_KEY`、`PUSHER_APP_SECRET` 和 `PUSHER_APP_CLUSTER`。預設發布端點為 `https://api-{cluster}.pusher.com:443`。連接相容 Pusher 的測試端點時，可覆寫 `PUSHER_HOST`、`PUSHER_PORT` 和 `PUSHER_SCHEME`。

使用託管 Pusher Channels 時，傳入公開金鑰與叢集，移除本機主機與連接埠設定。
