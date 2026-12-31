# 錯誤處理

明確回傳業務 JSON 錯誤的範例見[業務回應](./responses.md#business-responses)。

## 應用程式錯誤 {#application-errors}

處理器涉及多種失敗類型時，可以用 `openrust::Result<T>` 統一回傳值。`?` 保留原始錯誤，`ErrorContext` 新增診斷資訊。關閉除錯時，非預期的伺服器錯誤不會向用戶端顯示這些資訊。

```rust
use openrust::{ErrorContext, Result, abort_with};

async fn read_report_status() -> Result<String> {
    let status = tokio::fs::read_to_string("resources/report-status.txt")
        .await
        .context("could not read the report status")?;
    Ok(status)
}

async fn report_paused() -> Result<String> {
    Err(abort_with(503, "Report is paused").with_header("retry-after", "30"))
}
```

需要向使用者顯示具體提示時，使用 `abort_with`。`with_header` 附加的回應標頭在最終回應鉤子之前處理，自訂轉譯器可以為同名回應標頭設定自己的值。回傳 `HttpError` 的中介層可用 `?` 傳播 `Error`。

在可以失敗的處理器中使用 `abort!` 立即回傳。巨集接受狀態碼和選用提示，提示可以使用 Rust 格式化參數。

```rust
use openrust::{Result, abort};

async fn queue_report() -> Result<String> {
    let report = 42;
    abort!(409, "Report {report} is already queued");
}
```

### 依錯誤類型設定狀態碼 {#status-by-error-type}

在 `bootstrap/app.rs` 的 `with_exceptions` 中使用 `status::<E>`，為轉換後的應用程式錯誤設定 HTTP 狀態碼。最後註冊的符合項目優先於衍生狀態。由 `Error::new` 或 `abort` 指定的狀態優先權最高。在回應邊界之外，`Error::status()` 仍回傳明確狀態、衍生狀態或預設的 500。

```rust
use std::{error::Error as StdError, fmt};

use openrust::{Result, foundation::configuration::Exceptions};

#[derive(Debug)]
struct ReportArchived;

impl fmt::Display for ReportArchived {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("The report has been archived.")
    }
}

impl StdError for ReportArchived {}

pub(crate) fn configure_report_errors(exceptions: &mut Exceptions) {
    exceptions.status::<ReportArchived>(410);
}

async fn archived_report() -> Result<String> {
    Err(ReportArchived.into())
}
```

### 明確報告 {#explicit-report}

在復原分支呼叫 `openrust::report(error)`，讓錯誤進入應用程式的報告管線，同時繼續操作。明確的 404 等預期 HTTP 結果與回傳的錯誤使用相同的報告規則。

```rust
use openrust::{Error, report};

pub(crate) fn recover_report() -> &'static str {
    report(Error::msg("report tutorial fallback"));
    "continued"
}
```

報告通常在呼叫處完成。套用快取限流的報告在應用程式終止階段存取快取並完成，保留呼叫處的上下文。應用程式作用域以外的報告寫入標準錯誤。

測試 Fake 同樣記錄可復原的報告。即使 Fake 設定了非同步報告重新拋出，`report(error)` 也會繼續目前的呼叫。

### HTTP 請求中的 panic {#http-panics}

除錯回應中的 Cargo 相依套件位置從套件目錄或 Git 簽出目錄開始顯示。型別化回報回呼可讀取完整的原始碼路徑。

處理器或中介層的 panic 展開到 HTTP 核心時，核心將其轉換成可報告的 `openrust::errors::Panic`，並回傳 500。除錯模式下，協商出的 JSON 回應會顯示可用的 panic 位置。正式環境的回應隱藏診斷訊息和原始碼位置。透過型別化報告回呼可讀取原始碼位置。

```rust
use openrust::{
    errors::Panic,
    foundation::configuration::{Exceptions, ReportDecision},
};

pub(crate) fn configure_panic_reporting(exceptions: &mut Exceptions) {
    exceptions.report::<Panic>(|panic| {
        if let Some(location) = panic.location() {
            eprintln!("{}:{}", location.file, location.line);
        }
        ReportDecision::Continue
    });
}
```

在 `bootstrap/app.rs` 中透過 `with_exceptions` 註冊此函式。例外呈現器或最終回應回呼發生 panic 時，核心報告該 panic 並送出內建回應。除錯模式下，即使請求接受 HTML，此回退也會回傳 JSON。回應標頭送出後發生的 panic 按[串流回應生命週期](./responses.md)處理。

## 登記應用與套件的例外處理 {#native-error-registration}

在 `bootstrap/app.rs` 中將函式傳給 `with_errors`。回呼在服務提供者註冊完成後收到最終設定。套件可在 `Application::register_services` 內透過 `registrar.errors()` 登記預設處理。延遲 Provider 載入後，其規則才參與例外處理。應用設定的狀態與呈現器仍優先，套件回應回呼先於應用回應回呼執行。

```rust
use openrust::{
    contracts::config::Repository,
    errors::Errors,
    http::Request,
};

pub(crate) fn configure_order_errors(errors: &mut Errors, config: &dyn Repository) {
    if config.get("app.env").and_then(|env| env.as_str().map(str::to_owned)).as_deref()
        == Some("testing")
    {
        errors
            .status::<std::io::Error>(503)
            .render(|_: &std::io::Error, _: &Request, status| {
                Some((status, "Order service unavailable"))
            });
    }

    errors
        .respond(|response, _, _| response.with_header("cache-control", "no-store"))
        .dont_flash(["billing.reference"]);
}
```

呈現器收到錯誤、請求和解析後的狀態。最後註冊的符合項目優先，回傳 `None` 時繼續嘗試更早的項目。最終回應回呼依註冊順序執行，每個回呼接收上一個回傳的回應。`report::<E>` 觀察符合條件的伺服器錯誤，`report_all` 接收可供檢查的應用 `Error`。`dont_flash` 排除的欄位會從驗證失敗及明確呼叫 `RedirectResponse::with_input` 的舊輸入中移除。

## 除錯伺服器錯誤 {#debug-server-errors}

設定 `APP_DEBUG=true` 後，伺服器錯誤的預設 JSON 回應包含錯誤型別、原因鏈及可用的檔案和行號。使用 API 回應封套時也會附帶這些欄位。瀏覽器診斷頁顯示例外、原始碼位置、可讀取的應用程式原始碼片段，以及請求和路由資訊。

診斷頁省略驗證標頭、Cookie、標記為敏感的標頭值及原始查詢字串。路由標記為敏感時，診斷頁使用路由範本並隱藏參數值。應用程式日誌仍接收例外報告。

正式環境使用 `APP_DEBUG=false`。未處理的伺服器錯誤會使用正式錯誤頁或通用 JSON 訊息。透過 `abort_with` 指定的公開訊息仍會回傳給用戶端。

## 傳播領域錯誤

對無須額外上下文的固定錯誤轉換，使用 `?`。例如在回傳 `HttpError` 的控制器或中介軟體中，可直接傳播組態讀取錯誤：

```rust
use openrust::{http::HttpError, support::facades::Config};

fn locale_form_field() -> Result<String, HttpError> {
    Ok(Config::string("app.locale_form_field")?)
}
```

組態、容器、翻譯、視圖、資料庫、日誌、Redis、Hash、JSON 序列化、I/O 與非同步工作排程錯誤進入 HTTP 邊界後保留原始來源，預設歸入 `Internal`。回應狀態為 500，由現有例外處理流程負責報告、偵錯顯示與正式環境脫敏。資料庫錯誤的預設轉換不會將 `ModelNotFound` 改為 404；回傳模型結果的路由仍按自己的既有規則處理。

圖片領域錯誤以及 `openrust-horizon`、`openrust-pulse`、`openrust-pennant` 的錯誤同樣預設轉換為 `Internal`，保留領域來源，不自動展開內嵌錯誤改變狀態碼。

底層模組繼續回傳自身領域錯誤。容器解析失敗可直接傳播到組態、翻譯、視圖、資料庫、快取、佇列、事件、日誌等對應的領域結果；認證中的資料庫、快取、Hash、Session、組態和容器錯誤保留為 `AuthError::Backend`。不要為了使用 `?` 讓通用元件依賴 HTTP。

`?` 只轉換目前回傳邊界的錯誤，不會自動逐層呼叫多個 `From`。回傳運算式需要時使用 `Ok(operation()?)`，或在回傳型別明確時使用 `map_err(Into::into)`。閉包有多個可能的錯誤型別時，明確宣告其 `Result` 型別。

保留需要路徑、操作名稱、請求或階段上下文的 `map_err`，以及狀態碼分類、復原、重試和脫敏邏輯。檔案系統、驗證、集合偵錯與認證已有專用 HTTP 轉換；強制包裝為 `Internal` 的呼叫不能在未核對語義時直接改成 `?`。

## 報告例外

在 `bootstrap/app.rs` 的 `with_exceptions` 閉包中設定報告。使用 `report::<E>` 比對例外型別或其來源。回呼依註冊順序執行，`ReportDecision::Stop` 停止後續回呼和預設報告。

透過相同的 `with_exceptions` 回呼設定[佇列工作依例外停止重試](../digging-deeper/queues.md#stopping-retries-by-exception)。

可報告的例外預設以 `Level::Error` 寫入應用程式設定的日誌管道。HTTP 報告記錄狀態碼，預設訊息省略來源詳情。Artisan 保留 stderr 輸出和結束狀態。用 `level::<E>` 設定層級，用 `context` 附加記錄欄位。公開的 [Context](../digging-deeper/context.md) 欄位作為獨立中繼資料寫入。

### 忽略例外

預設忽略 HTTP 400、403、404 和 405。用 `dont_report::<E>` 忽略相符型別，`dont_report_when` 依條件忽略，`stop_ignoring::<HttpError>` 恢復這些 HTTP 錯誤的報告。忽略規則只影響報告，回應仍依原流程轉譯。

### 例外實例去重

啟用 `dont_report_duplicates` 後，用 `SharedException` 包裝需要共用身分的例外。複製保留同一身分。可以明確呼叫 `Application::report`，也可將共用例外作為 `HttpError::Internal` 的來源傳回。訊息相同的獨立例外仍可分別報告。

```rust
use openrust::{
    contracts::debug::SharedException,
    foundation::Application,
    log::Level,
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = Application::configure_at(std::env::current_dir()?)
        .with_exceptions(|exceptions| {
            exceptions
                .level::<std::io::Error>(Level::Warning)
                .dont_report_duplicates();
        })
        .try_create()?;
    app.boot().await?;
    let error = SharedException::new(std::io::Error::other("Job failed"));
    app.report(&error).await?;
    app.report(&error.clone()).await?;
    Ok(())
}
```

## 限流例外報告

在 `with_exceptions` 中透過 `throttle::<E>` 註冊策略。第一個符合且回傳策略的回呼生效。`ReportThrottle::Lottery(Lottery::odds(1, 100)?)` 用於取樣，`ReportThrottle::Limit` 用於固定視窗配額，`ReportThrottle::Unlimited` 允許直接報告。

將下方的 `configure` 傳給 `with_exceptions`，每分鐘最多報告兩次 I/O 例外。

```rust
use openrust::{
    cache::rate_limiting::Limit,
    foundation::configuration::{Exceptions, ReportThrottle},
};

fn configure(exceptions: &mut Exceptions) {
    exceptions.throttle::<std::io::Error>(|_| {
        Some(ReportThrottle::Limit(Limit::per_minute(2).by("transport")))
    });
}
```

省略 `by` 時依註冊的 Rust 例外類型計數。使用相同明確金鑰的策略在設定的限流快取中共用配額。快取操作失敗時繼續報告。限流在報告回呼和寫入記錄前執行，HTTP 狀態與本文、Artisan 的標準錯誤及結束碼仍依原有流程處理。

`Application::report` 是非同步方法，明確報告與 HTTP、Artisan 共用以快取為基礎的限流策略。

## 轉譯例外

用 `render::<E>` 根據錯誤和請求傳回 HTTP 回應。傳回 `None` 時繼續嘗試後續回呼，最後回退至預設 JSON 或 HTML 轉譯。用 `respond` 調整最終例外回應，自訂和預設回應都會經過它。這兩個回呼僅用於 HTTP。

### 自訂例外回應

預設 HTML 回應可在 `resources/views/errors` 下加入 UTF-8 視圖。例外資料、發布與回退順序見[自訂錯誤頁](#custom-http-error-pages)。JSON 回應使用獨立轉譯流程。

```rust
use openrust::{
    contracts::http::Kernel as _,
    foundation::{Application, http::Kernel},
    http::{Body, HttpError, Request, Response, StatusCode},
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Application::configure_at(std::env::current_dir()?)
        .with_exceptions(|exceptions| {
            exceptions
                .render::<HttpError>(|error, request| {
                    if matches!(error, HttpError::NotFound) && request.uri().path() == "/example" {
                        Some(Response::new((StatusCode::NOT_FOUND, Body::from("Example not found"))))
                    } else {
                        None
                    }
                })
                .respond(|mut response, _, _| {
                    response.parts_mut().headers.insert("x-error", "handled".parse().unwrap());
                    response
                });
        })
        .try_create()?;

    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await?;
    let (parts, ()) = http::Request::get("/example").body(())?.into_parts();
    let mut request = Request::from_parts(parts, Body::empty());
    let response = kernel.handle(&mut request).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(response.headers()["x-error"], "handled");
    Ok(())
}
```

## 將例外轉譯為 JSON

預設處理器將 API 路由及生效 API 前綴下的例外呈現為 [`ApiResult`](./responses.md#business-responses)。其他路由依請求對 JSON 的偏好選擇回應。明確註冊的 `should_render_json_when` 回呼決定所有路由的回應格式。回傳 `false` 選擇 HTML，使用 `request.is_api_request() || request.expects_json()` 則保留預設的 API 行為。

正式環境設為 `APP_DEBUG=false`。通用 500 的預設 JSON 訊息為 `Server Error`，預設 HTML 頁面省略例外來源。偵錯模式下，內建伺服器錯誤回應包含有數量及長度上限的來源訊息，輸出為 HTML 時會逸出。自訂回呼負責控制所傳回的回應內容。

例如，存取不存在的 API 路由會傳回 `404` 和包含 `message` 欄位的 JSON。存取不存在的 Web 路由會傳回 HTML `404`，如果請求的 `Accept` 優先選擇 JSON 媒體類型，則傳回 JSON。

## 路由不存在

應用的 `with_exceptions` 策略對最終生效的 API 路徑或期望 JSON 的請求回傳 JSON，其他缺失路由回傳 HTML。回應格式改變，404 狀態保持。缺失靜態檔案也使用此策略；HEAD 保留狀態和內容類型，本文為空。

路徑規則比對生效前綴下的路徑，例如前綴 `/v1/internal` 下的 `/v1/internal/users`。前綴為空時，已比對的 API 路由仍回傳 JSON 例外回應。未比對的路徑依請求對 JSON 的偏好選擇回應。

```sh
curl -i http://localhost:8000/missing
curl -i http://localhost:8000/api/missing
curl -i -H 'Accept: application/json' http://localhost:8000/missing
```

## HTTP 例外 {#http-exceptions}

在路由處理器或中介層傳回 `Err(abort(status, message, headers))`，即可中止處理並呈現 HTTP 例外。例外處理器保留狀態碼和回應標頭，並依請求選擇 HTML 或 JSON。訊息應適合直接傳回用戶端。非預期的內部錯誤仍遵循正式環境的去識別策略。

```rust
use openrust::http::{HeaderMap, HttpError, Response, StatusCode, abort};

async fn maintenance() -> Result<Response, HttpError> {
    let mut headers = HeaderMap::new();
    headers.insert("retry-after", "60".parse().unwrap());
    Err(abort(StatusCode::SERVICE_UNAVAILABLE, "Maintenance", headers))
}
```

## 自訂 HTTP 錯誤頁 {#custom-http-error-pages}

加入 `resources/views/errors/404.blade.html` 自訂對應狀態頁，也支援一般 `404.html`。Blade 接收真實例外實例 `$exception` 和獨立的空 `$errors` 錯誤包，另保留 `$status`、`$message`。

```blade
<h2>{{ $exception->getMessage() }}</h2>
<code>{{ $exception->getStatusCode() }}</code>
```

物件亦公開 `getHeaders()`、`getPrevious()`（最多 32 層來源）。Blade 跳脫輸出仍會跳脫文字；亦支援原生名稱 `get_message`、`get_status_code`、`get_headers`、`get_previous`。HTTP 邊界保留原錯誤的所有權供本次轉譯使用，並行請求與取消不會共用例外。底層僅借用不透明錯誤的轉譯呼叫無法提供擁有所有權的範本物件，請使用正常 HTTP 邊界或 `SharedException`。

發布八份預設範本後即可修改：

```sh
./artisan vendor:publish --tag=error-views
```

此既有外部標籤為命令相容保留。發布預設不覆寫已有檔案，明確傳入 `--force` 才覆寫。預設範本顯示狀態及通用標題，不輸出內部例外訊息。

### 通用 HTTP 錯誤頁 {#fallback-http-error-pages}

框架依序尋找應用程式的精確狀態頁、`4xx.blade.html` 或 `5xx.blade.html` 通用頁，再採用框架預設頁面。回應保留原始狀態碼及回應標頭。JSON 協商略過 HTML 範本。除錯模式的伺服器錯誤使用診斷頁。

已選的錯誤範本轉譯失敗時，處理器會回報視圖錯誤，改用內建回應並保留原始狀態碼與標頭。最終 `respond` 回呼仍接收原始例外。正式環境範本不要包含敏感例外詳情。

### 例外呈現器失敗 {#renderer-failures}

自訂例外呈現器回傳的視圖在回應送出前失敗時，處理器會回報視圖錯誤，並透過應用程式的預設例外處理呈現這次失敗。最終回應回呼仍接收原始例外，回應保留原始例外附帶的標頭。

最終回應回呼回傳的視圖失敗時，同樣使用預設例外處理。處理器會回報失敗，每個回應回呼在此次請求中只執行一次。

使用 `openrust::http::File`，渲染器可以回傳 `Some((status, File::new("errors/unavailable.html")))`。檔案在最終回呼執行後才開啟，回呼可以替換該檔案。檔案遺失時回傳預設 404，測試仍可斷言原始例外。失敗檔案的本文描述標頭會捨棄。

## Exceptions 門面 {#exceptions-facade}

`Exceptions` 解析目前應用的 `dyn ExceptionHandler` 綁定。HTTP 中介軟體錯誤邊界、應用報告與 Artisan 失敗都解析同一契約；請求執行期間替換處理器後再拋錯，也使用新處理器。Worker 報告原本已解析此契約。綁定缺失時回傳錯誤，不會悄悄重用最初的具體處理器。

```rust
use openrust::{support::facades::Exceptions, log::LogResult};

async fn report_failure() -> LogResult<()> {
    Exceptions::report(std::io::Error::other("报告失败")).await
}
```

`report` 接收擁有所有權的 Rust 錯誤；`should_report`、`should_stop_retries`、`render` 與 `render_for_console` 轉發既有契約，`handler` 傳回原處理器 Arc，例外替身會被解包。`should_report` 檢查重複／忽略規則，並執行採樣或節流准入；重複查詢也可能消耗配額。每次實際報告只執行一次准入，請勿將它當作無副作用的狀態探針。啟動設定繼續寫在 `with_exceptions`。執行期現已提供 `reportable`、`renderable`、`dont_report`、`ignore`、`stop_ignoring`、`dont_report_when`、`dont_retry`、`dont_retry_when`、`dont_flash`、`level`、`build_context_using`、`respond_using`、`should_render_json_when`、`dont_report_duplicates` 與帶型別的 `throttle_using`。`is_reporting` 查詢同一例外實例是否正在被報告，不是報告資格查詢，也不消耗報告節流配額。自訂處理器須明確支援執行期設定及此唯讀查詢，否則回傳錯誤。例外替身與斷言見下文。

### 可報告回呼控制代碼 {#reportable-handlers}

`reportable` 回傳已註冊的 `ReportableHandler`。回呼回傳 `ReportDecision::Stop` 時，本次報告不再執行後續回呼或預設日誌。呼叫 `.stop()` 也會設定此行為，註冊完成後修改控制代碼仍生效；控制代碼及其複本共用停止旗標。需要比對所有錯誤時使用 `reportable_all`，無須逐型別註冊。

```rust
use openrust::{contracts::container::BindingResolutionError, foundation::configuration::ReportDecision, support::facades::Exceptions};

fn configure_reports() -> Result<(), BindingResolutionError> {
    Exceptions::reportable::<std::io::Error>(|_| ReportDecision::Continue)?.stop();
    Exceptions::reportable_all(|_| ReportDecision::Stop)?;
    Ok(())
}
```

`handles` 用於檢查型別回呼是否比對某個 `Exception`；`invoke` 遇到不相符型別會回傳錯誤。停止旗標不阻止目前回呼本身執行，而是在它回傳後阻止後續報告。既有啟動設定 `exceptions.report(...)` 保留原來的鏈式設定回傳值，需要控制代碼時使用啟動設定 `exceptions.reportable(...)`。

### 例外測試 {#exception-testing}

在目前應用門面作用域中呼叫 `Exceptions::fake()`，或使用 `TestApp::fake_exceptions(&[])` 保留傳回的句柄，跨 HTTP、Artisan 呼叫進行斷言。空選擇列表記錄所有可報告例外。`ExceptionType::of::<E>()` 精確選擇報告的根型別；`including_sources::<E>()` 才明確檢查錯誤來源鏈。型別斷言仍匹配根型別，不將巢狀來源錯誤算作另一筆報告。

```rust
use openrust::{http::HttpError, testing::TestApp};

async fn check_reports(app: &mut TestApp) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let exceptions = app.fake_exceptions(&[]).await?;
    let response = app.get("/failure").await?;
    response.assert_status(500);
    exceptions.assert_reported::<HttpError>();
    exceptions.assert_reported_where::<HttpError>(|error| {
        matches!(error, HttpError::Internal { source } if source.to_string().contains("failure"))
    });
    exceptions.assert_reported_count(1);
    Ok(())
}
```

句柄與門面都提供 `assert_reported`、`assert_not_reported`、對應的 `_where` 條件斷言、`assert_reported_count` 與 `assert_nothing_reported`。`reported()` 傳回共享的原始錯誤；執行條件回呼時不持有記錄列表鎖。HTTP 渲染、驗證重新導向與主控台渲染仍使用原處理器，選中並記錄的報告不再重複寫入其日誌，未選中的錯誤正常委派。`handler()` 傳回替身背後的處理器；重複安裝替身使用新的記錄列表，不巢狀包裝舊替身。`set_handler` 更換委派處理器並保留既有記錄。

`Exceptions::report(error)` 與 `Application::report_owned(error)` 接收錯誤所有權，HTTP、Artisan 與 Worker 邊界也保留共享錯誤。自訂呼叫端若只有借用的非透明錯誤，須先持有 `SharedException` 再借用；替身無法安全保存任意短期借用，因此明確傳回錯誤，不降級為字串快照。不同應用與並行任務不會共用替身記錄。

`throw_on_report()` 會在記錄後中止受保護的測試呼叫。HTTP 呼叫透過自身的 `Result` 傳回原始錯誤；`TestApp::try_artisan(args)` 傳回 `Result<TestCommandResult, SharedException>`，也包括 `queue:work` 報告的任務錯誤。相容的 `artisan(args)` 仍傳回 `TestCommandResult`；明確啟用重拋模式時，它以攜帶原始 `SharedException` 的 panic 重拋。需要可失敗呼叫的 Rust 測試優先使用 `try_artisan`。

其他非同步入口可用 `Exceptions::catch_reported(future).await` 包裹。每次捕獲使用詞法任務區域通道，報告後傳回原始錯誤並取消本次呼叫，後續程式碼不再執行；巢狀捕獲恢復外層作用域，並行請求與取消不會遺留通道。捕獲作用域外直接 `report(...).await` 會傳回含原始錯誤的 `Err`，不會掛起任務。`throw_first_reported()` 傳回首筆報告的錯誤，空列表則成功。此測試控制不會將正式環境日誌失敗改為 panic。

### 例外上下文 {#exception-context}

`Exceptions::register()` 轉發實際處理器的註冊鉤子，標準處理器沒有額外註冊工作。自訂處理器可以覆寫，例外替身會繼續轉發給原處理器。

`exception_context::<E>(callback)` 為具體 Rust 錯誤註冊欄位。錯誤本身有 `context()` 方法時，明確傳入 `|error| error.context()`；`std::error::Error` 未定義此可選方法。`build_context_using(callback)` 保留單參數便捷用法；`build_context_using_with_context(callback)` 同時接收例外和此前累積的欄位，按註冊順序執行，後傳回的同名欄位覆蓋前值。

`build_context_for_exception(&exception)` 傳回例外專屬欄位。`context_for_exception(&exception).await?` 傳回 `ExceptionContext`：`fields` 保存合併欄位，`exception` 保留原始例外借用，不將錯誤物件偽裝成 JSON 值。預設上下文在例外欄位後合併目前預設 Guard 已解析的使用者 ID，因此其 `userId` 優先；假值識別碼會被省略。HTTP 錯誤邊界會在記錄前惰性解析預設 Guard。認證失敗保留原例外報告；認證內部再次報告不會遞迴解析同一應用的 Guard。巢狀應用與取消後的呼叫各自恢復上下文。

實際日誌處理器使用同一個上下文建構器。`SharedException` 傳輸包裝不會在 JSON 日誌中多出一層原因，也不會讓原錯誤的上下文回呼執行兩次；真實來源錯誤仍保留在例外鏈中。其他應用或請求讀取、報告上下文時不會重用此前已認證身分。

路由已持有 `&mut Request` 時，使用 `context_for_exception_with_request(request, &exception).await?` 或 `report_for_request(request, error).await`；也可透過 `request.with_container(...)` 借出請求後使用環境門面。如此明確處理可變借用，惰性認證不依賴不安全的全域請求參考。無請求參數的上下文入口會嘗試解析可存取的環境請求；HTTP 之外不附帶請求身分。

自訂處理器若未實作 `register`、`build_context_for_exception` 或 `context_for_exception`，會明確傳回不支援此能力的錯誤，經過替身也相同；只有已實作操作且確實沒有欄位時才傳回空上下文。

### 例外映射 {#exception-mapping}

`Exceptions::map::<來源型別, 目標型別>(callback)` 註冊型別轉換，啟動設定對應 `exceptions.map::<來源型別, 目標型別>(callback)`。僅套用首個匹配映射；同一來源型別重新註冊會覆蓋回呼並保留原順序，結果不會遞迴映射。Rust 型別與建構回呼取代動態類別名稱字串，來源／目標型別無效時由編譯器拒絕。

對 Rust 列舉，可用 `map_optional::<E, 目標型別>(callback)` 選擇變體：匹配時傳回 `Some(mapped)`，不匹配時傳回 `None`，保留原錯誤並繼續檢查後續映射。如此僅修改某種狀態時，不必轉換所有 `HttpError` 變體。

```rust
use openrust::{contracts::container::BindingResolutionError, support::facades::Exceptions};

fn configure_mapping() -> Result<(), BindingResolutionError> {
    Exceptions::map::<std::num::ParseIntError, _>(|error| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, error.clone())
    })?;
    Ok(())
}
```

實際報告在忽略規則、報告回呼與日誌之前套用映射。渲染單獨套用映射，因此一次 HTTP 失敗可能在報告、渲染階段各呼叫一次。`should_report` 查詢傳入的例外，不先執行映射；選中的替身記錄原始例外，渲染仍委派原處理器套用映射。

映射後的根型別決定報告、渲染與忽略規則；保留的來源錯誤僅作為診斷鏈，不再誤觸發舊型別的規則。映射為 `HttpError` 時保留其狀態與回應處理。`should_render_json_when` 現在接收真實 `Exception`，包括映射後的業務例外；需要按型別判斷時使用 `downcast_ref::<E>()`，不會用合成 HTTP 錯誤取代業務錯誤。

包裝錯誤具有可選內層例外時，可用 `inner_exception::<包裝型別>(callback)` 傳回 `Option<SharedException>`，明確接入 Rust `Error` 未定義的內層錯誤方法。存在內層錯誤時優先於普通映射，直接傳回且不再次映射；`None` 繼續匹配。複製共享內層句柄可保留原始實例。

### 關閉例外處理 {#without-exception-handling}

使用 `without_exception_handling(&[])` 讓 HTTP 測試呼叫傳回未處理錯誤，`with_exception_handling()` 恢復最初的原處理器。非 Clone 錯誤仍保留真實的擁有所有權的實例。路由不存在時補充方法和不含查詢參數的 URL，原始 `HttpError::NotFound` 留在來源鏈中。

```rust
use openrust::{contracts::debug::Exception, http::HttpError, testing::TestApp};

async fn check_unhandled(app: &mut TestApp) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    app.without_exception_handling(&[]).await?;
    let error = app.get("/missing").await.expect_err("expected an unhandled error");
    assert!(Exception::Error(error.as_ref()).downcast_chain_ref::<HttpError>().is_some());
    app.with_exception_handling().await?;
    Ok(())
}
```

`handle_exceptions(&types)` 保留所選型別的正常渲染，`handle_validation_exceptions()` 保留正常驗證回應。`ExceptionType::matching::<HttpError>(predicate)` 可選擇 Rust 列舉的具體變體。重複切換不會巢狀包裝舊的關閉處理器。關閉前或關閉後安裝的 Fake 都保留記錄列表；關閉時記錄原本被忽略的例外，恢復後重新遵守原報告規則。主控台失敗仍正常渲染，其他應用保持各自模式。

正式 `Exceptions::render` 傳回可失敗的裝箱錯誤結果，關閉處理時保留原始共享錯誤。借用的不透明錯誤無法長期保存：請傳入 `SharedException`、使用擁有錯誤所有權的 HTTP 測試入口，或處理獨立的 `ExceptionOwnershipError`。`SharedException::from_exception` 複製既有共享擁有者；再次將共享錯誤傳給 `new`／`from_arc` 時保留原身分，包括映射重複傳回同一目標時，確保重複報告判斷正確。

`Exception::downcast_chain_ref::<E>()` 明確讀取診斷來源，包括映射前例外；`including_sources` 選擇器也使用它。映射後的規則仍僅匹配新根。來源搜尋最多檢查 32 個節點，循環 `source()` 不會掛起測試或報告。

`TestApp` 自動捕獲未處理錯誤。直接呼叫底層 Kernel 的 Future 時，用 `Exceptions::catch_reported(future).await` 包裹；僅傳回 `Response` 的舊處理器方法在明確關閉模式下以 `SharedException` 為載荷 panic。需要 `Result` 時使用可失敗的門面或測試入口。

### 所有例外的限流策略 {#global-exception-throttle}

透過 `Exceptions::throttle_using_all` 註冊全域策略，或在啟動設定中使用 `configuration.throttle_all`。它與 `throttle_using::<E>` 共用有序回呼集合。回傳 `None` 繼續尋找；回傳 `Unlimited` 明確放行並停止尋找。

```rust
Exceptions::throttle_using_all(|exception| {
    if exception.downcast_ref::<TransientFailure>().is_some() {
        Some(ReportThrottle::Limit(Limit::per_minute(5)))
    } else {
        None
    }
})?;
```

未指定 `.by(...)` 時依實際 Rust 錯誤型別分組，不依訊息分組。擁有錯誤的 `Exceptions::report(error)` 自動保留型別；借用查詢使用 `Exception::typed(&error)`，具體型別的 `Arc<E>` 使用 `SharedException::from_typed_arc(error)`。映射後的報告依目標型別計費；明確的 `.by("supplier-timeout")` 可讓不同型別共用配額。

已抹除型別的 `Arc<dyn Error + Send + Sync>` 或 `Exception::Error(&dyn_error)` 無法還原 Rust 具體型別名稱。請明確指定 `.by(...)`，或使用上述建構器保留型別。全域無鍵策略遇到缺少型別資訊時沿用限流失敗放行規則，保留原例外報告，不會把所有未知型別悄悄混入同一配額。原有具型別策略仍可為舊借用呼叫推斷符合的型別。


## report 助手 {#the-report-helper}

匯入 `openrust::support::report`，報告一個擁有所有權的例外後繼續目前流程，不產生回應。它使用目前應用程式的處理器，沿用忽略策略、回呼、限流和去重。非同步等待其 `LogResult`；日誌失敗仍傳播錯誤。同一例外需要多次報告時，使用 `SharedException` 並複製共享控制代碼。助手不會替換或安裝處理器。

```rust
use openrust::{http::{HttpError, Response, StatusCode}, support::report};

pub async fn recover_order() -> Result<Response, HttpError> {
    let error = std::io::Error::other("recoverable-order-failure");
    report(error).await?;
    Response::json(StatusCode::OK, serde_json::json!({"recovered": true}))
}
```


## 例外類型自身的方法 {#exception-type-behavior}

實作 `ExceptionBehavior`，並在 `with_exceptions` 中用 `use_exception::<E>()` 註冊具體類型一次。標準 `Error` 不公開可選方法，因此使用明確類型中繼資料取代反射。處理器在原始執行個體上呼叫方法。自身 `report` 先於全域報告回呼：`Stop` 表示已處理，`Continue` 使用普通回呼和日誌。自身 `render` 優先於全域轉譯器，`None` 允許正常後備。類型情境每次報告計算一次，先於全域情境和預設 guard 使用者 ID 合併。重複註冊無副作用且按應用程式隔離；執行期 Exceptions 門面也提供相同註冊入口。

對忽略類型實作 `ShouldntReport`，並在經過類型抹除的 `Error` 邊界之前呼叫 `into_exception()`。如此標記與原始共享執行個體一起保留，無需額外設定忽略回呼。未經轉換直接傳遞原類型，標準 trait 物件無法恢復此標記。也可明確呼叫 `SharedException::unreported(error)`。忽略只影響報告，不阻止 HTTP 轉譯；映射成另一根類型後採用新類型的原則。

```rust
use std::{error::Error, fmt};
use openrust::{
    contracts::debug::{ExceptionBehavior, ShouldntReport},
    foundation::configuration::{Exceptions, ReportDecision},
    http::{Body, HttpError, HttpFuture, Request, Response, StatusCode},
    log::LogContext,
};

#[derive(Debug)]
pub struct OrderError { pub handled: bool }
impl fmt::Display for OrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("订单无效。") }
}
impl Error for OrderError {}
impl ExceptionBehavior for OrderError {
    fn report(&self) -> ReportDecision {
        if self.handled {
            eprintln!("已由订单监控处理。");
            ReportDecision::Stop
        } else { ReportDecision::Continue }
    }
    fn render(&self, request: &Request) -> Option<Response> {
        request.is("api/orders/render").then(||
            Response::new((StatusCode::CONFLICT, Body::from("订单校验失败。"))))
    }
    fn context(&self) -> LogContext {
        [("order_id".into(), 7.into())].into_iter().collect()
    }
}

#[derive(Debug)]
pub struct QuietError;
impl fmt::Display for QuietError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("无需报告的订单异常。") }
}
impl Error for QuietError {}
impl ShouldntReport for QuietError {}

pub fn configure(exceptions: &mut Exceptions) {
    exceptions.use_exception::<OrderError>();
}

pub fn reject_order(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let kind = request.route("kind").unwrap_or_default();
        let source: Box<dyn Error + Send + Sync> = if kind == "quiet" {
            Box::new(QuietError.into_exception())
        } else { Box::new(OrderError { handled: kind == "handled" }) };
        Err(HttpError::Internal { source })
    })
}
```

## 非同步命名視圖回應 {#async-exception-rendering}

將 `configure_async` 傳給 `with_exceptions`，並依下面範本建立 `resources/views/errors/invalid-order.blade.html`。

```rust
use openrust::{
    foundation::configuration::Exceptions,
    http::StatusCode,
    support::facades::Response,
    view::ViewData,
};

fn configure_async(exceptions: &mut Exceptions) {
    exceptions.render_async::<std::io::Error>(|error, request| {
        Box::pin(async move {
            let data = ViewData::from_iter([
                ("message".into(), error.to_string().into()),
            ]);
            let response = Response::view_for_request(
                "errors.invalid-order", data, StatusCode::CONFLICT,
                Default::default(), request,
            ).await?;
            Ok(Some(response))
        })
    });
}
```

```blade
<h1>{{ $message }}</h1>
```

`render_async::<E>` 接收裝箱的非同步結果：`Ok(Some(response))` 處理例外，`Ok(None)` 繼續後續回呼與預設轉譯，`Err(HttpError)` 報告新錯誤並轉譯其預設回應。同步與非同步回呼依註冊順序執行，最終回應只經過一次 `respond`。回呼借用原例外與可變請求，因此 `Response::view_for_request` 重用同一視圖工廠、請求與工作階段。

執行期透過 Facade 使用 `Exceptions::renderable_async::<E>`。例外類型可覆寫 `ExceptionBehavior::render_async`；預設實作委託同步 `render`，保持類型自身方法優先且不重複執行，均由 `use_exception::<E>` 接入。明確的非同步入口避免為了 I/O 阻塞執行器；同步 `Exceptions::render` 僅執行同步回呼，正常 HTTP 處理與 `ExceptionHandler::render_http` 等待兩種回呼。

## 過期頁面重新導向與訊息閃存 {#respond-with-session}

最終回呼可比對 `TokenMismatch`，重新導向請求並閃存一則訊息。需要可變請求時使用 `respond_async`，它取代先前的最終回呼。將 `configure_response` 傳給 `with_exceptions`。

```rust
use openrust::{
    contracts::debug::Exception,
    foundation::configuration::Exceptions,
    http::{HttpFuture, Request, Response, middleware::TokenMismatch},
    support::facades::Redirect,
};

const MESSAGE: &str = "頁面已過期，請重試。";

fn expired_response<'a>(
    response: Response,
    exception: &'a Exception<'_>,
    request: &'a mut Request,
) -> HttpFuture<'a, Response> {
    Box::pin(async move {
        if exception.downcast_ref::<TokenMismatch>().is_none() {
            return response;
        }
        let redirect = Redirect::back(request, Some("/form"), Default::default())
            .and_then(|redirect| redirect.with(request, "message", MESSAGE.into()));
        match redirect {
            Ok(redirect) => redirect.into(),
            Err(_) => response,
        }
    })
}

fn configure_response(exceptions: &mut Exceptions) {
    exceptions.respond_async(expired_response);
}
```

Web 工作階段中介層在此回呼後持久化閃存資料。範例在重新導向或工作階段不可用時保留原回應。執行期透過 `Exceptions::respond_using_async` 註冊；唯讀調整繼續使用同步 `respond`，同步底層轉譯不執行非同步回呼。
