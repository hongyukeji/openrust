# HTTP 用戶端

## 傳送請求 {#making-requests}

應用程式處理器可使用 `openrust::support::facades` 中的 `Http`。`Http::get(url).await?` 回傳帶有狀態碼的回應。用 `status`、`successful` 或 `failed` 檢查狀態，`throw()` 將 4xx 或 5xx 轉為附帶回應的錯誤。`json::<T>()` 用於型別化解碼，`body()?` 按需回傳本文 `Bytes`；檔案讀取失敗回傳 `Error::ResponseBody`。

在待傳送請求或回應上呼叫 `ensure_successful()` 可要求狀態為 2xx。與 `throw()` 不同，它也會拒絕未跟隨的重新導向。可用 `error.response()` 查看回應。`error.is_permanent()` 將 408、409、429 以外的 4xx 視為永久拒絕。

`header(name)` 回傳 `Option<&str>`，讀取原始標頭值請改用 `header_value(name)`。`bytes()` 和 `text()` 讀取原始緩衝快照，不移動資源游標。`text()` 以替代字元表示無效 UTF-8。要讀取 `resource()` 改寫後的本文，請用 `body()?`。檔案和串流的快照在呼叫 `into_response().await?` 前為空。

原生請求建構失敗時回傳 `Error::Invalid(reason)`，保留第一個無效設定。只有嚴格模式攔截未匹配請求時 `reason.is_stray()` 才為真；已匹配的模擬回應序列耗盡時為假。

比對 `Error::Connection(error)`，使用 `error.url()` 和 `error.is_timeout()` 檢查目標網址及逾時狀態。連線診斷移除憑證、查詢參數和片段，`redact_url()` 還會隱藏路徑。外層 `error.is_timeout()` 可同時處理原生請求和 `RequestBuilder` 的逾時。

HTTP 狀態錯誤從 `Error::RequestFailed(response)` 遷移為 `Error::Status(response)`，也可用 `error.response()` 取得回應。原生請求的狀態錯誤可顯示緩衝本文的前 120 個字元，使用 `redact_payload()` 關閉摘要。格式化錯誤不會讀取檔案或消耗回應串流。

`response.json::<T>()` 解碼失敗時改為回傳 `Error::Decode`。用 `decode.status()` 和 `std::error::Error::source(&decode)` 取得狀態碼與原始 JSON 錯誤。原生請求的錯誤訊息預設顯示最多 120 個字元的本文摘要。敏感資料使用 `redact_payload()` 隱藏，路徑使用 `redact_url()` 隱藏。`InvalidJson` 僅用於編碼錯誤。

匯入 `openrust::http::client` 後可直接等候請求：`client::get(url).query([("page", 2)]).await?`。多個請求可共用 `client::base_url(origin).accept_json()`。`PendingRequest` 現指此原生建構器；`Factory::pending_request()` 和 `Http::pending_request()` 的明確型別改為 `RequestBuilder`。

傳送期間保留 `let http = client::fake().with("example.test/*", client::sequence().push(503).push(200)).prevent_stray_requests();`。`http.sent()` 包含連線失敗的嘗試，`http.recorded()` 只包含收到回應的請求。釋放模擬器後還原上一層。`client::Request` 現為唯讀快照，修改請求的中介軟體改用 `client::TransportRequest`。

模擬回呼接收完整請求以便比對。`redact_url()` 和 `redact_payload()` 套用於 `sent()` 和 `recorded()` 快照，不改變回呼輸入。模擬器放行真實串流請求時，成功回應的錄製副本不包含本文，讀取副本不會消耗呼叫端的串流。

`client::get` 使用應用程式容器中的 `Client`。如需獨立設定，可共用 `Client::new().user_agent("reports").base_url(origin)`。`before_sending` 在加入預設請求標頭前執行一次，`after_response` 接收每次回應，包含重試和模擬回應。用戶端複本共用連線，請求層級的傳輸設定使用獨立連線池。

`body_file(path, mime)` 串流傳送檔案，預設以檔案大小設定 `Content-Length`，空檔案為 `0`。使用 `form(fields).attach("report", Attachment::from_path(path))` 上傳多部分表單。相對路徑依應用程式根目錄解析。請在串流請求及其重試結束前保持檔案內容不變。啟用測試模擬時，用戶端只緩衝一次每個檔案，錄製和所有獲准存取網路的嘗試共用這些位元組。附件不能與 JSON 或原始本文混用。`configure_transport` 設定目前請求的 reqwest 用戶端，僅存取網路時建立，重試時重用。

用 `attach("report", &upload)` 轉送收到的 `UploadedFile`。附件保留用戶端檔名，優先使用偵測到的內容類型，否則依檔名推斷。暫存檔會保留到持有它的附件全數釋放，原生用戶端會從該檔案串流傳送。

原生用戶端的傳輸設定或多部分附件的媒體類型無效時會回傳 `Error::Invalid`。可透過 `InvalidRequest` 的 `std::error::Error::source` 讀取底層建構錯誤。

空 `POST`、`PUT` 或 `PATCH` 預設傳送 `Content-Length: 0`，包含未設定本文、空的原始本文及空表單。

`response.url()` 傳回重新導向後的最終請求網址，模擬回應和錯誤回應也適用。網址可能含敏感查詢參數。`redact_url()` 將事件和錄製記錄中的網址限制為網站來源，不改變呼叫端收到的回應。

匯入 `openrust::http::client::Backoff` 和 `openrust::time::ToSpan`，使用 `.retry(4, Backoff::exponential(200.milliseconds())).total_timeout(5.seconds())` 限制所有嘗試與等待的總耗時。429、503 回應可用 `Retry-After` 延長等待。單次逾時與總逾時都停用時，`Retry-After` 指定的時間須在設定的退避時間內。重試超出預算時，用戶端保留最後一次結果。模擬回應不實際等待，但照常扣減預算。

用 `Http::accept_json()?` 或 `Http::pending_request()?` 建立可設定的請求。POST、PUT、PATCH 和 DELETE 資料以借用方式傳入，預設編碼為 JSON。用 `as_form`、`with_body` 或 `attach` 更換編碼。`with_query_parameters` 設定編碼後的查詢參數，省略時保留 URL 內的查詢字串。逾時使用 `Duration`，可用 `max_response_bytes` 限制回應緩衝。預設連線設定下，同一應用程式共用連線池。

使用 `pin_destination(url, addresses)?` 可將請求固定到已驗證位址及指定協定、主機和連接埠。解析只使用提供的位址，Host 和 TLS 仍使用 URL 中的主機名稱。HTTP 傳輸層拒絕中介軟體改換來源或覆蓋 Host。固定請求停用重新導向及 Unix socket。呼叫前由應用依網路策略驗證位址。

請求和回應回呼使用 Rust 型別。透過請求建構器明確選擇傳輸設定，可用 Rust 函式或擴充 trait 重複使用具名設定。

### Digest 驗證 {#digest-authentication}

使用 `with_basic_auth` 設定 Basic 憑證，使用 `with_token` 設定 Bearer 權杖。使用 `with_digest_auth` 回應原始來源的 Digest 挑戰。Digest 會重播已緩衝的請求，伺服器回報 nonce 過期時可再嘗試一次。只有最終回應進入 `after_response`。下例使用本機 `GET /digest`，該端點使用範例憑證並傳回內文 `authenticated`。

呼叫端需要區分連線建立失敗時，可在目前請求上呼叫 `distinguish_connection_setup_failure()`。傳輸層在首次送出前回報的連線建立失敗會傳回 `Error::ConnectionNotEstablished`。已送出後斷線、回應本文錯誤和結果不明的逾時沿用原有錯誤類型。

```rust
use openrust::support::facades::Http;

let origin = std::env::var("HTTP_CLIENT_EXAMPLE_ORIGIN")?;
let response = Http::with_digest_auth("example-user", "example-password")?
    .get(&format!("{origin}/digest"))
    .await?
    .throw()?;
assert_eq!(response.body()?.as_ref(), b"authenticated");
```

## 重試與測試 {#retries-and-testing}

只有發生可重試的失敗且仍有剩餘嘗試次數時，才會呼叫 `retry_when`。原生 `PendingRequest` 還會傳入從 1 開始計數的失敗嘗試序號。

`retry` 接收總嘗試次數。HTTP 失敗預設將最後一份回應作為錯誤回傳。`throw_on_retry_failure(false)` 直接回傳該回應，傳輸失敗仍回傳錯誤。一次性請求本文需要為每次獨立傳送重新提供。`Factory::new` 可獨立使用，並隔離 fake 和請求記錄。用 `prevent_stray_requests(true)` 讓未比對的測試請求在建立連線前失敗。

```rust
use http::{HeaderMap, StatusCode};
use openrust::http::client::{Factory, Response};
use serde_json::{Value, json};
use std::time::Duration;

let factory = Factory::new()?;
factory.fake_sequence("example.test/catalog")
    .push(Ok(Response::new(StatusCode::SERVICE_UNAVAILABLE, HeaderMap::new(), Vec::new())))
    .push(Response::from_json(StatusCode::OK, &json!({"items": ["rust"]})));
factory.prevent_stray_requests(true);

let response = factory.pending_request()
    .accept_json()
    .retry(2, Duration::ZERO)
    .get("https://example.test/catalog")
    .await?
    .throw()?;
assert_eq!(response.json::<Value>()?["items"][0], "rust");
factory.assert_sent_count(2);
```

用 `pool` 設定非零並行上限，或用 `NonZeroUsize::MAX` 同時啟動所有請求。結果依完成順序排列。`pool_ordered` 同時啟動所有請求，並依註冊順序傳回每項結果。用 `r#as` 為請求命名，或用 `new_request` 分配字串形式的下一個數字鍵。

### URI 範本、重試回呼和 URL 放行 {#uri-templates-retry-and-allowance}

用 `with_url_parameters` 在傳送請求前展開 RFC 6570 運算式。JSON 映射可傳入字串、數字、布林值、清單或關聯物件。空值會省略對應變數。查詢物件使用展開修飾符時，巢狀欄位採用方括號鍵。前綴長度依 Unicode 字元計算。重複呼叫時，同名參數採用最後一次設定。傳送含有字面大括號的 URL 時，可以省略範本參數。

呼叫 `retry_when_request` 檢查失敗並修改待重播的請求，例如在 401 後替換授權標頭。傳回 `Ok(true)` 繼續重試、`Ok(false)` 停止，或傳回錯誤以中止。修改會保留到後續嘗試。

啟用 `prevent_stray_requests(true)` 後，可用 `allow_stray_requests` 替換允許傳送實際請求的 URL 模式。符合條件的 fake 優先，每一跳重新導向都會檢查。

將 `HTTP_CLIENT_EXAMPLE_ORIGIN` 設為本機服務。該服務對範例 URL 傳回 401，收到 `x-replay: ready` 標頭後傳回內文 `retried`。

```rust
use openrust::{http::client::Error, support::facades::Http};
use serde_json::json;
use std::time::Duration;

let origin = std::env::var("HTTP_CLIENT_EXAMPLE_ORIGIN")?;
Http::prevent_stray_requests(true)?;
Http::allow_stray_requests([format!("{origin}/retry/*")])?;

let parameters = [
    ("origin".to_owned(), json!(origin)),
    ("item".to_owned(), json!("item/id")),
    ("tag".to_owned(), json!("x y")),
].into_iter().collect();

let response = Http::with_url_parameters(parameters)?
    .retry(2, Duration::ZERO)
    .retry_when_request(|error, next| {
        if matches!(error, Error::Status(response) if response.unauthorized()) {
            next.headers_mut().insert("x-replay", "ready".parse().expect("valid header"));
            return Ok(true);
        }
        Ok(false)
    })
    .get("{+origin}/retry/{item}{?tag}")
    .await?;
assert_eq!(response.body()?.as_ref(), b"retried");
assert!(matches!(Http::get(&format!("{origin}/blocked")).await, Err(Error::StrayRequest)));
```

## 批次和事件 {#batches-and-events}

用 `Http::batch` 註冊請求，再呼叫 `send().await`。用 `concurrency` 設定同時執行的請求上限。`before` 在第一個請求前執行，`progress` 接收 2xx 回應，`catch` 接收 4xx、5xx 回應或單項錯誤。3xx 回應只增加已完成計數。沒有失敗時執行 `then`，`finally` 一律依註冊順序接收結果。

在待傳送請求上呼叫 `throw()` 或 `throw_if`，可將符合條件的最終 4xx、5xx 回應轉成單項錯誤。`defer()?` 消費持有自有資料的批次，將它排在目前的 HTTP 請求、Artisan 命令或佇列任務結束時執行。預設在任務成功後執行。若要在任務失敗後也執行，可對延後回呼呼叫 `always()`。

執行下例時，將 `HTTP_CLIENT_EXAMPLE_ORIGIN` 設為本機服務位址，讓 `GET /ok` 傳回 200、`GET /missing` 傳回 404。

```rust
use std::num::NonZeroUsize;
use openrust::support::facades::Http;

let origin = std::env::var("HTTP_CLIENT_EXAMPLE_ORIGIN")?;
let ok = format!("{origin}/ok");
let missing = format!("{origin}/missing");
let pool = Http::pool(NonZeroUsize::MIN, |pool| {
    pool.new_request(|request| request.get(&ok))
        .r#as("missing", |request| request.get(&missing));
}).await?;
assert!(pool["0"].as_ref().is_ok_and(|response| response.ok()));
assert!(pool["missing"].as_ref().is_ok_and(|response| response.not_found()));

let batch = Http::batch(|batch| {
    batch
        .r#as("ok", |request| request.get(&ok))
        .r#as("missing", |request| request.throw().get(&missing))
        .finally(|counts, results| {
            assert_eq!(counts.failed_requests, 1);
            assert_eq!(results.keys().map(String::as_str).collect::<Vec<_>>(), ["ok", "missing"]);
        });
})?;
let results = batch.send().await;
assert!(results["missing"].is_err());
```

### 送出請求事件 {#outgoing-request-events}

從 `openrust::http::client::events` 匯入 `RequestSending`、`ResponseReceived` 和 `ConnectionFailed` 以註冊監聽。應用程式工廠使用所屬應用程式的派發器。獨立工廠可透過 `with_dispatcher` 指定派發器。用 `with_attributes` 附加本機中繼資料，監聽器可從請求快照讀取，這些資料留在用戶端。

每次向上游傳送請求前，`RequestSending` 先於單項請求的 `before_sending` 回呼派發。收到最終回應時，`ResponseReceived` 在 `after_response` 之前派發，4xx 和 5xx 也會觸發。`ConnectionFailed` 帶有實際嘗試傳送的請求以及型別化的連線或逾時錯誤。重試會重複這個事件序列。被測試攔截的意外請求只派發 `RequestSending`。

URL 的憑證、路徑、查詢或片段含有機密時，呼叫 `RequestBuilder::redact_url()`。HTTP 用戶端事件和請求記錄只保留目的來源，網路傳送和 Fake 比對仍使用完整請求 URL。敏感的請求和回應資料可另用 `redact_payload()` 處理。Slack 通知管道會為傳入的 Webhook 啟用 URL 遮蔽。

執行下例時，在本機服務加入 `GET /redirect`，使它以 302 重新導向至 `/missing`。將 `HTTP_CLIENT_EXAMPLE_FAILURE` 設為拒絕連線的本機端點 URL。

```rust
use openrust::http::client::{Error, events::{ConnectionFailed, RequestSending, ResponseReceived}};
use openrust::support::facades::{Event, Http};

let origin = std::env::var("HTTP_CLIENT_EXAMPLE_ORIGIN")?;
let unavailable = std::env::var("HTTP_CLIENT_EXAMPLE_FAILURE")?;
let sending = r"OpenRust\Http\Client\Events\RequestSending";
let received = r"OpenRust\Http\Client\Events\ResponseReceived";
let failed = r"OpenRust\Http\Client\Events\ConnectionFailed";
let events = Event::fake(&[sending, received, failed])?;

assert!(Http::get(&format!("{origin}/redirect")).await?.not_found());
assert!(matches!(Http::get(&unavailable).await, Err(Error::Connection(_))));
let outgoing = events.dispatched(sending);
assert_eq!(outgoing.len(), 3);
assert_eq!(outgoing[1].downcast_ref::<RequestSending>().unwrap().request.url.path(), "/missing");
let replies = events.dispatched(received);
assert_eq!(replies.len(), 1);
assert!(replies[0].downcast_ref::<ResponseReceived>().unwrap().response.not_found());
let failures = events.dispatched(failed);
assert_eq!(failures.len(), 1);
assert_eq!(failures[0].downcast_ref::<ConnectionFailed>().unwrap().request.url.as_str(), unavailable);
```

## 全域中介軟體與傳輸耗時 {#global-middleware-and-timing}

在應用程式 Provider 中使用 `Http::global_middleware` 包裹每一跳出站請求；獨立用戶端可用 `Factory::global_middleware`。回呼接收擁有所有權的請求和續體 `next`，傳回 `Box::pin(async move { ... })`；`next.run(request).await` 傳回回應或包含逾時在內的傳輸錯誤。中介軟體按註冊順序進入、反序傳回，重新導向和重試都會再次經過。註冊作用於隨後建立的 RequestBuilder，同一 Factory 的複本共用註冊，應用程式之間隔離。

`global_request_middleware` 透過 `&mut Request` 修改請求並傳回 `Result<()>`；`global_response_middleware` 將 `Response` 映射為 `Result<Response>`。單個 RequestBuilder 使用 `with_middleware`、`with_request_middleware`、`with_response_middleware`；既有 `before_sending` 與 `after_response` 仍可使用。

```rust
use openrust::http::client::Http;

Http::global_middleware(|request, next| Box::pin(async move {
    let response = next.run(request).await?;
    let seconds = response.handler_stats().get("total_time").copied();
    // Use `seconds` with the application's metrics collector.
    Ok(response)
}))?;
```

`Response::handler_stats()` 的 `total_time` 以秒記錄最後一次網路傳輸及緩衝本文讀取的耗時，不包含重試間隔，也不是全部重新導向或嘗試的總時長。`response.transfer_stats.as_ref().map(|stats| stats.get_transfer_time())` 提供相同耗時。fake 回應的傳輸時間為0且沒有網路 handler stats；未呼叫傳輸的中介軟體自建回應不具有傳輸統計。reqwest 不提供 cURL 分階段統計，因此不偽造 DNS、連線和 TLS 耗時。脫敏回應事件保留計時，不額外暴露本文或憑據。

## 請求選項

`replace_headers` 僅取代傳入的同名請求標頭，保留其他標頭與多值。`with_header`、`content_type`、`as_multipart`、`max_redirects` 沿用原請求建構鏈。

用戶端會跟隨帶有效 HTTP(S) `Location` 的 3xx 回應。300–303 會清除本文，保留 GET、HEAD 與 OPTIONS，其餘方法改為 GET。304–399 保留請求方法，並要求本文可重送。每次跳轉都會清除上一個請求的 `Referer` 標頭。

`sink(path)` 在網路傳輸中逐塊寫入檔案，回應保留檔案控制代碼，不常駐完整本文；也可將 `std::fs::File` 移交給 `sink(file)`。RequestBuilder、Factory 和 Http Facade 均提供入口。路徑首次寫入時建立或截斷；檔案資源從目前游標寫入，不截斷，傳輸完成後回到開頭。成功的空回應也會建立或清空路徑檔案。每次重試與重新導向重新處理目標路徑；未收到本文便連線失敗時保留舊檔案。

`response.resource()?` 回傳實作 `Read`、`Write` 和 `Seek` 的資源，與回應複本共用本文及游標；Rust 資源直接操作共用游標，不模擬 PHP 包裝資源的預讀緩衝。`body()?` 每次從開頭讀取完整本文，`json::<T>()?` 同樣需要完整本文；呼叫這兩個方法或啟用會讀取本文的觀察器（例如 Telescope）仍會配置本文記憶體。`close()?` 關閉共用本文，後續讀取、寫入和定位回傳錯誤。

下載仍受 `max_response_bytes` 與逾時限制。寫入失敗回傳 `Error::Sink`；斷線、逾時、取消或超限保留已寫入的部分檔案，不保證原子取代，也不自動刪除。fake 請求把原有緩衝本文寫入目標，回應繼續保留 fake 本文。

`with_user_agent("CatalogClient/1.0")` 設定 `User-Agent`，取代既有的同名標頭，並移除首尾 ASCII 空格、定位、換行、歸位、NUL 和垂直定位字元；Unicode 空格保留。參數為 Rust 字串，無效標頭值會在送出請求前傳回 `InvalidRequest`。RequestBuilder、Factory 和 Http Facade 都提供這個入口。

```rust
let response = Http::with_user_agent("CatalogClient/1.0")?.get(url).await?;
let response = Http::without_verifying()?.get(test_https_url).await?;
```

TLS 預設透過 rustls 使用 AWS-LC。TLS 1.3 優先協商混合群組 `X25519MLKEM768`。伺服器僅提供傳統群組時可協商 `X25519`。應用程式可以在建立 HTTP 用戶端前安裝自己的 rustls 提供者。

TLS 驗證預設開啟。`without_verifying()` 僅為目前建構的請求關閉憑證鏈與主機名稱驗證，不變更共享 Factory 或之後的預設請求；也可與 `connect_timeout` 組合。此入口用於明確接受不受信任憑證的受控端點。目前傳輸未整合 NTLM 驗證交握，尚未提供 `withNtlmAuth`；不能以 Basic、Digest 或直接組合 Authorization 標頭取代。

## Multipart 欄位值

`as_multipart().post(data)` 接受由純量欄位組成的物件。布林值按 PHP 方式編碼為 `1` 或空字串，null 編碼為空字串。巢狀物件或陣列傳回 `InvalidRequest`；檔案使用 `attach`。該入口不接收 Guzzle 全部 multipart 選項。

使用 `attach_file(name, path).await?` 附加一般檔案，自動設定檔名、大小和媒體類型。每次嘗試均從同一已開啟檔案串流讀取。所有部件皆為緩衝資料或一般檔案時，multipart 請求在 307、308 重新導向及重試中沿用原本文與 boundary。設定重試後，含一次性串流部件的請求會傳回 `UnreplayableRequest`。

## 串流讀取回應 {#streaming-a-response}

在待送出請求上呼叫 `stream()`，再用 `into_stream()` 消費成功回應。回應標頭就緒後請求即返回，讀取本文時仍受請求逾時和回應位元組上限約束。捨棄串流會取消尚未讀完的傳輸。

串流回應可用 `chunks()` 讀取位元組區塊，`events()` 讀取伺服器傳送事件，或 `into_response().await?` 緩衝完整本文。`timeout` 現限制每次等待下一個區塊的時間，不再限制整條串流的時長；位元組上限仍按完整本文計算。`events()` 略過註解及末尾不完整的事件，每筆事件提供 `name()`、`id()`、`data()` 和 `json::<T>()`。

```rust
use futures_util::StreamExt;
use openrust::http::client::Http;

let response = Http::pending_request()?.stream().get(url).await?.throw()?;
let mut chunks = response.into_stream()?;
while let Some(chunk) = chunks.next().await {
    consume(chunk?);
}
```

網路串流只能消費一次。透過 `Http::pending_request()` 送出的請求會緩衝非成功回應的本文。原生用戶端使用 `ensure_successful().stream()` 時，拒絕回應會保留狀態及最多 8 KiB 的本文開頭。讀取逾時或失敗時，錯誤仍可提供狀態和已收到的位元組。同一個請求可選擇 `stream()` 或 `sink()`。

## 出站 WebSocket 連線 {#outbound-websocket}

呼叫 `RequestBuilder::connect_websocket`，傳入 URL 和 `http::client::WebSocketConfig`。HTTP/1.1 握手沿用 HTTP 用戶端的驗證、中介軟體、目標位址規則和 TLS 設定。用戶端驗證伺服器握手，並停用重新導向及重試。請求逾時僅涵蓋握手。在 `WebSocketConfig` 中設定訊息和訊框大小限制，收發時限由應用程式控制。目前不協商 WebSocket 子協定和擴充。

```rust
use openrust::http::client::{Http, WebSocketConfig};

let config = WebSocketConfig::default()
    .max_frame_size(Some(64 * 1024))
    .max_message_size(Some(256 * 1024));
let socket = Http::with_token(service_token)?
    .connect_websocket("wss://service.example/control", config)
    .await?;
```
