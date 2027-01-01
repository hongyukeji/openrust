# 中介軟體

應用程式的 Web 群組在 `bootstrap/app.rs` 中透過 `web.append(default_middleware)` 註冊預設中介軟體。它定義在 `app/http/middleware/mod.rs`，預設將請求交給下一層。

擴充套件透過 `registrar.middleware()` 註冊中介軟體。應用程式在建構時執行 `with_middleware`，因此回呼可以擷取 `Rc`。HTTP 核心組裝中介軟體堆疊時，先按註冊順序套用套件宣告，再套用應用程式對全域、`web` 和 `api` 堆疊的設定。例如，`middleware.remove::<Audit>()` 可以移除套件直接註冊的 `Audit`。回呼執行時無法檢查服務提供者在後續啟動階段才加入的成員。

在 `bootstrap/app.rs` 的 `with_middleware` 閉包中設定全域中介軟體，使用 `append` 加到末端，或用 `prepend` 加到前端。用 `RouteGroup::middleware` 為路由群組設定中介軟體，用 `Route::middleware` 為單一路由設定中介軟體。

全域中介軟體包覆路由比對流程，也能讀取 404 和 405 回應。符合路由後，先執行外層路由群組的中介軟體，再執行內層路由群組和單一路由的中介軟體。每一層都可以呼叫 `next.run(request).await` 繼續執行並讀取傳回的回應，也可以直接傳回回應，略過其餘中介軟體和路由處理器。

## 產生中介軟體 {#generating-middleware}

```sh
./artisan make:middleware Admin/EnsureTenant
```

指令會建立 `app/http/middleware/admin/ensure_tenant.rs` 並宣告對應的 Rust 模組。產生的中介軟體預設將請求交給下一層。啟用時，可將執行個體掛載至路由或路由群組，也可在 `with_middleware` 中呼叫 `middleware.append(std::sync::Arc::new(crate::app::http::middleware::admin::ensure_tenant::EnsureTenant))`。

預設保留現有原始檔。傳入 `--force` 才會覆寫。需要自訂樣板時，執行 `./artisan stub:publish` 後編輯 `stubs/middleware.rs.stub`。

## 以非同步函式編寫中介軟體 {#function-middleware}

按值中介層可在 `Request` 前擷取 `openrust::http::RequestId`。擷取器優先使用應用程式已設定的識別碼，其次讀取請求標頭，缺少或無效時產生新識別碼。啟用 `inertia` 後，使用 `openrust::inertia::Inertia` 要求請求帶有 Inertia 狀態，或用 `Option<Inertia>` 允許狀態缺失。

在 `StartSession` 之後，按值 `#[middleware]` 函式可在 `Request` 前宣告 `openrust::session::Session`。在 `next.run(request).await` 前後使用這個控制代碼取代 `request.session()`。下游執行時獨占工作階段儲存區。未啟動工作階段時擷取失敗。

按值傳入 `Request` 時，`#[middleware]` 會產生與函式同名的型別。註冊 `pass_through` 時不加括號。`Next` 後的設定參數成為元組欄位。`Request` 前的參數使用 Axum 的 `FromRequestParts<()>` 擷取，失敗時直接回傳拒絕回應，不呼叫下游。回傳值可用 `Response` 或 `openrust::Result<Response>`。

```rust
use openrust::http::{Next, Request, Response, middleware};

#[middleware]
async fn pass_through(request: Request, next: Next) -> openrust::Result<Response> {
    Ok(next.run(request).await)
}
```

`make:middleware` 產生 `openrust::http::Middleware` 實作。其 `async fn handle(&self, request: Request, next: Next) -> openrust::Result<Response>` 可以將 `next` 傳給接收 `Next` 的輔助函式。保留借用請求的實作時，匯入 `openrust::contracts::http::Middleware`，將 `Next<'a>` 改為 `openrust::http::BorrowedNext<'a>`。

使用 `#[middleware]` 將函式轉成型別化的中介軟體工廠。在 `&mut Request` 和 `BorrowedNext` 之前宣告路由擷取項目及服務依賴，在其後宣告設定值。產生的工廠建立中介軟體值，每次請求會複製設定值。函式可傳回 `Response` 或 `Result<Response, HttpError>`。

```rust
use openrust::{
    http::{HttpError, BorrowedNext, Request, Response, StatusCode, abort, middleware},
    routing::{Params, Router, RoutingError},
};

#[derive(serde::Deserialize)]
struct Article {
    id: u64,
}

#[middleware]
async fn match_parity(
    Params(article): Params<Article>,
    request: &mut Request,
    next: BorrowedNext<'_>,
    expected: u64,
) -> Result<Response, HttpError> {
    if article.id % 2 != expected {
        return Err(abort(StatusCode::NOT_FOUND, "找不到文章", Default::default()));
    }
    Ok(next.run(request).await)
}

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/articles/{id}", || "Article")
        .middleware(match_parity(0));
    Ok(())
}
```

函式式與 Trait 中介軟體共用請求、例外回應和下游處理。可透過 `without_middleware_type::<MatchParity>()` 依型別排除範例中介軟體。

## 預設語言中介軟體 {#locale-middleware}

框架自動裝配 `openrust::http::middleware::SetLocale`，在安全 Web 路由的 Cookie 解密和佇列之後、一般 Web Session 之前執行；無狀態 API 不讀取偏好 Cookie。儲存、關閉、執行順序與回呼見[自動與固定語言](../digging-deeper/localization.md#locale-preference)和[自訂語言選擇](../digging-deeper/localization.md#custom-locale-selection)。[URL 選擇](../digging-deeper/localization.md#locale-query)與[`app.locale_header`](../digging-deeper/localization.md#locale-header)可獨立設定或關閉。預設候選在啟動時從[應用程式翻譯資源](../digging-deeper/localization.md#available-locales)發現，明確候選清單優先。

## 命名群組與優先順序

在 `with_middleware` 中透過 `middleware.web` 或 `middleware.api` 設定預設群組。`append` 和 `prepend` 新增項目。`remove::<M>()` 移除型別為 `M` 的直接中介軟體項目，包括已註冊別名。`replace` 在同型別項目的第一個位置完成替換，目標不存在時群組維持原樣。操作依呼叫順序執行。

`contains::<M>()`、`names()` 和 `is_empty()` 可在設定過程中檢查群組成員，回傳可解析的直接中介軟體型別。Web 預設群組包含工作階段堆疊，應用程式設定工作階段驅動後啟用。

在 `with_middleware` 中用 `group` 註冊命名群組，用 `alias` 註冊單一執行個體。群組成員可以是 `MiddlewareEntry::Instance`，也可以用 `MiddlewareEntry::named` 參照另一個群組或別名。透過 `middleware_name` 將群組名稱或別名附加到路由或路由群組。名稱不存在或參照形成循環時，應用程式會在開始監聽前啟動失敗。

用 `priority` 傳入依執行順序排列的具體中介軟體型別 ID，例如 `TypeId::of::<Authenticate>()`。框架先展開群組，再將順序顛倒的高優先項目移到它前面遇到的低優先項目之前。未列入優先順序的項目保留彼此的相對順序。同一個執行個體經多次參照時只執行一次。優先順序作用於路由中介軟體鏈。全域中介軟體依設定順序在路由鏈外層執行。

`Authenticate::via::<G>()` 預設沿用 `Authenticate` 的優先順序，在限流前確認請求身分。若要單獨調整某個守衛的順序，請在 `priority` 中指定 `TypeId::of::<openrust::auth::AuthenticateVia<G>>()`。

在路由或路由群組上用 `without_middleware("name")` 排除指定的別名或群組。排除也適用於透過巢狀群組引用的同一實例。全域中介軟體仍會執行。

## 可終止中介軟體

實作 `TerminableMiddleware`，在 HTTP 傳輸層釋放回應本文後取得請求和回應的中繼資料。在 `with_middleware` 中用 `append_terminable`、`prepend_terminable` 或 `alias_terminable` 註冊。向群組加入具體實例時用 `MiddlewareEntry::terminable`。

核心先按解析後的順序呼叫相符路由的終止回呼，再呼叫全域回呼。請求處理與終止階段使用同一個已註冊實例。傳輸層消費串流本文期間，終止回呼會等待。用戶端斷線且傳輸層釋放本文時也會執行回呼。

直接呼叫 `Kernel::handle` 的應用應在傳輸結束後，用請求和回應組件呼叫 `Kernel::terminate`。內建 HTTP 服務會自動處理。

正常關閉時，內建 HTTP 伺服器停止接受新連線，等待既有連線和終止回呼結束後再退出。

## 預設 Web 和 API 群組

設定工作階段驅動程式後，預設 `web` 群組依序執行 `EncryptCookies`、`AddQueuedCookiesToResponse`、`StartSession`、`ShareErrorsFromSession`、`PreventRequestForgery` 和 `SubstituteBindings`。預設 `api` 群組執行 `SubstituteBindings`。

### API 請求限流

預設 `api` 群組不啟用限流。先按[路由限流](routing.md#定義限流器)在服務提供者的 `boot` 方法中註冊具名策略，再在 `with_middleware` 中啟用：

```rust
.with_middleware(|middleware, _| {
    middleware.throttle_api(Some("api"), false);
})
```

參數須明確傳入：`Some("api")` 選擇 `api` 策略，`false` 保持目前後端。傳入其他名稱可選擇對應策略，傳入 `None` 可關閉預設 API 群組內的限流。多次呼叫時使用最後指定的策略；此方法不會代替應用程式註冊策略。

第二個參數傳入 `true` 時會呼叫 `throttle_with_redis()`，將 API 及其他路由的 `throttle` 別名統一切換為 Redis。後續傳入 `false` 不會撤銷該切換。

預設 API 群組依次執行 `stateful_api()` 啟用的有狀態工作階段中間件、限流中間件和 `SubstituteBindings`。透過 `group("api", ...)` 明確替換群組時，以自訂群組為準，不受 `throttle_api` 呼叫順序影響。

## 向現有群組追加 {#append-existing-group}

在路由註冊階段，包括 Provider 的 `load_routes_from` 回呼中，使用 `Route::push_middleware_to_group` 向既有群組追加，不取代原生 Cookie、Session 或優先級裝配。不存在的群組會建立；同名項目或同一實例不會重複追加。分組回呼已持有路由器時使用 `Router::push_middleware_to_group`；註冊錯誤正常回傳。群組排除與解析後的路由中繼資料也包含這些項目。

```rust
use openrust::{routing::MiddlewareEntry, support::facades::Route};

Route::push_middleware_to_group("web", MiddlewareEntry::named("auth.session"))?;
```

## 修改應用中介層堆疊 {#edit-application-middleware}

用 `middleware.trust_only_hosts(["shop.example.com", "*.partner.test"])` 指定字面主機清單。比對忽略大小寫和連接埠。`*.partner.test` 只接受子網域，不包含 `partner.test` 本身。空清單拒絕所有主機。預設 `TrustHosts` 使用 `APP_URL` 的主機及其子網域。`local` 和 `testing` 環境略過主機檢查。正規表示式清單仍使用 `trust_hosts(patterns, subdomains)`。

全域中介層 `openrust::http::middleware::SecurityHeaders` 在回應缺少對應標頭時補上 `X-Frame-Options: SAMEORIGIN` 和 `X-Content-Type-Options: nosniff`，包括錯誤回應。應用程式明確設定的 `X-Frame-Options: DENY` 等值優先。要僅在 Web 群組啟用，可用 `middleware.remove::<SecurityHeaders>().web(|web| { web.prepend(SecurityHeaders); });`。

在 `with_middleware` 中呼叫 `MiddlewareConfig::remove::<M>()` 或 `replace(...)`，可修改全域、Web 和 API 堆疊中的相符項目。在 `web` 或 `api` 回呼中呼叫同名方法即可單獨修改一組。替換項目會插入每個堆疊的第一個相符位置，其餘相符項目會被移除。`contains` 和 `remove` 都可透過 Tower 層型別或 `Layer<L>` 比對。若要變更自訂命名群組的內容，請修改其註冊。

使用 `insert_before::<M>(...)` 和 `insert_after::<M>(...)`，可在全域堆疊指定型別的前後插入中介層。使用 `replace_global::<M>((first, second))` 按元組順序替換指定型別。指定型別缺席時略過修改。若要圍繞一組替換項目插入，先呼叫 `replace_global`，再依相同型別插入。多次向前插入時最新項目排在最前，多次向後插入時最新項目排在最後。

`TrimStrings::except` 保留預設密碼欄位例外，並加入指定路徑。對現有實例使用 `trim.extend_exceptions(paths)` 追加例外。裁剪只移除首尾的 Unicode 空白字元和 NUL 字元。

```rust
use openrust::{
    http::middleware::{ConvertEmptyStringsToNull, TrimStrings},
    http::MiddlewareConfig,
};

fn configure(middleware: &mut MiddlewareConfig) {
    let trim = TrimStrings::except(["reference"]);
    middleware.replace(trim).remove::<ConvertEmptyStringsToNull>();
}
```

## HTTP 方法覆寫 {#spoof-methods}

全域 `SpoofMethods` 中介層允許 POST 表單在路由比對前選擇 PUT、PATCH 或 DELETE。表單可使用隱藏欄位 `_method`，用戶端也可傳送 `X-HTTP-Method-Override`。該標頭含有文字值時優先使用，原始傳輸方法仍可透過 `get_real_method()` 讀取。

```html
<form method="post" action="/reports/1">
    <input type="hidden" name="_method" value="PATCH">
</form>
```

multipart 表單須把 `_method` 放在第一個檔案欄位前。未宣告長度或超過全域緩衝額度的 URL 編碼表單，可透過標頭或查詢參數指定覆寫方法。應用程式需要自訂策略時，請使用 `MethodOverride::new`。

## Tower 層 {#tower-layers}

使用 `MiddlewareGroup::apply_to_router(router)` 在 Axum 比對路由前執行中介層，未命中的請求也會經過該群組。獨立群組請直接傳入實例；未解析的名稱及未初始化的有狀態 API 中介層會在組裝時觸發 panic。原生 Tower 中介層可實作 `openrust::http::Around`，以 `AroundLayer` 包裝，透過 `call_next(next, request).await` 轉送請求。

重用已設定的 Web 或 API 群組時，預設成員和編輯順序都會保留。一般路由在應用程式組裝時解析名稱；獨立路由使用呼叫時已有的設定遞迴展開巢狀群組，遇到循環參照會拒絕組裝。

用 `openrust::http::layer` 包裝服務錯誤型別為 `Infallible` 的 Tower 層，可套用至單一路由、路由群組、資源動作或全域中介層堆疊。在 `with_middleware` 中透過 `prepend` 或 `append` 註冊全域層。全域層也處理路由錯誤回應，GET 和 HEAD 健康探測會略過全域堆疊。Tower 層傳遞原生 HTTP 請求時，處理器會在目前應用中執行。可用 `without_middleware_type` 按層型別排除繼承的路由層。

Tower 層可在收到回應後再次呼叫內層服務，例如使用 `RetryLayer`。重試策略會為每次重放提供新的本文。全域層和路由層也可平行呼叫內層服務。每次呼叫使用獨立的請求與工作階段狀態，該層選定的回應會將這次呼叫的狀態和佇列 Cookie 帶回外層中介軟體。選定分支的工作階段寫入與失效操作會在該層傳回回應時生效。啟用工作階段阻塞時，同一個進站請求內使用相同工作階段的分支共用鎖，鎖在選定分支寫回結束後釋放。

檔案回應交給 Tower 層前已準備好位元組範圍等回應標頭，檔案無法使用時交給層的是已轉譯的錯誤回應。串流回應仍會分塊提供本文。

```rust
use openrust::{
    foundation::configuration::ApplicationBuilder,
    http::{Body, layer},
    routing::{Router, RoutingError},
};
use tower::util::MapRequestLayer;

fn stamp(mut request: http::Request<Body>) -> http::Request<Body> {
    request.headers_mut().insert("x-app", "notes".parse().unwrap());
    request
}

fn routes(route: &mut Router) -> Result<(), RoutingError> {
    route.get("/status", || async { "Up" })
        .middleware(layer(MapRequestLayer::new(stamp)));
    Ok(())
}

fn configure_global(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_middleware(|middleware, _| {
        middleware.prepend(layer(MapRequestLayer::new(stamp)));
    })
}
```

## 請求本文位元組上限 {#request-body-limits}

`LimitBody` 限制一般本文的位元組數，以及 multipart 文字欄位的合計位元組數。`LimitUploads` 限制整個 multipart 本文，包含檔案及分隔邊界。路由設定優先，其次是路由群組和全域中介層。宣告長度超限時，在執行路由中介層前傳回 HTTP 413。沒有宣告長度的本文會在讀取時檢查。

JSON 物件鍵和陣列索引各自連同上層路徑累計計入鍵名預算，上限為有效 `LimitBody` 的十倍。超限傳回 HTTP 413。`LimitBody::none()` 同時關閉鍵名預算。`TrimStrings` 和 `ConvertEmptyStringsToNull` 轉換 JSON 時沿用同一路由策略。

```rust
use openrust::{
    http::{Method, middleware::{LimitBody, LimitUploads}},
    support::facades::Route,
};

Route::match_with(&[Method::POST], "/reports/import", import_report, |route| {
    route.middleware(LimitBody::megabytes(10));
    route.middleware(LimitUploads::megabytes(16));
    Ok(())
})?;
```

兩個型別都可用 `bytes(..)` 精確設定長度，或用 `none()` 取消該上限。全域設定在中介層設定中透過 `Arc::new(...)` 附加。一般本文預設 2 MiB，multipart 本文預設 16 MiB，由本機磁碟註冊的簽署上傳也使用上傳額度。明確設定 `APP_REQUEST_BODY_LIMIT` 可按位元組調整應用程式預設值。

## 處理器逾時 {#handler-timeouts}

處理器預設有 30 秒傳回回應。超過時限時，框架捨棄處理器 future、報告 `TimedOut` 例外並傳回 HTTP 503。計時從處理器開始，已傳回的串流回應可以繼續傳送。

使用 `Timeout::after` 設定時限。路由設定優先，其次是路由群組和全域中介層。需要無限等待的路由可以使用 `Timeout::none()`。

```rust
use openrust::{http::middleware::Timeout, support::facades::Route, time::ToSpan};

Route::get_with("/reports/export", export_report, |route| {
    route.middleware(Timeout::after(2.minutes()));
    Ok(())
})?;
```

例外報告回呼可使用 `TimedOut::after()` 取得設定的標準函式庫時長。全域逾時透過應用程式中介層設定附加 `Arc::new(Timeout::after(duration))`。
