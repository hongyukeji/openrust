# HTTP 回應

## 建立回應

用 `Response::json` 回傳 JSON 資料與明確的狀態碼。透過 `header` 或 `with_headers` 設定具型別的 HTTP 回應標頭。用 `Response::stream` 從 Rust 串流逐段傳送本文。

輸入讀取及 JSON 回應的完整範例見[控制器](./controllers.md)。

### 字串與 JSON {#strings-and-arrays}

字串以純文字回傳。可信 HTML 用 `Html::raw` 或檢視回應。

```rust
use openrust::{http::Json, support::facades::Route};

Route::get("/greeting", || "Hello")?;
Route::get("/numbers", || Json([1, 2, 3]))?;
Route::get("/bytes", || vec![0_u8, 255])?;
```

傳送結構化資料時，用 `Json` 包裝陣列和向量。直接回傳位元組向量或陣列時，媒體類型為 `application/octet-stream`。

### HTML 回應與片段 {#html-responses-and-fragments}

用 `Html::raw` 將可信標記以 `text/html` 傳送。用 `View::with_html` 向範本插入可信標記。Blade 的 <code v-pre>{{ $value }}</code> 會逸出一般檢視資料，包括透過 `with` 傳入的 `Html`。

```rust
use openrust::view::{Html, View, view};

async fn show_heading() -> Html {
    Html::raw("<h1>Reports</h1>")
}

async fn show_report() -> View {
    view("report", ())
        .with("title", "Income & expenses")
        .with_html("content", Html::raw("<strong>Ready</strong>"))
}
```

### 建立成功、空回應和狀態碼 {#created-and-no-content}

傳回 `Created(value)` 可將實作 `Serialize` 的值序列化為 JSON，並傳送 HTTP 201。傳回 `NoContent` 可傳送沒有本文的 HTTP 204。其他處理器可傳回 `(StatusCode, value)` 來指定狀態碼，其中的值依既有規則轉換為回應。

```rust
use openrust::http::{Created, NoContent, StatusCode};
use serde::Serialize;

#[derive(Serialize)]
struct Receipt {
    number: u32,
}

async fn store_receipt() -> Created<Receipt> {
    Created(Receipt { number: 42 })
}

async fn destroy_receipt() -> NoContent {
    NoContent
}

async fn queue_export() -> (StatusCode, &'static str) {
    (StatusCode::ACCEPTED, "Export queued")
}
```

使用 `response.with_status(503)` 或傳入 `StatusCode` 來變更已建構回應的狀態，保留回應標頭和內容。HTTP 核心仍依協定處理 HEAD、資訊性狀態碼、204 和 304 的空本文。

### 原生 HTTP 回應 {#native-http-responses}

路由閉包與控制器方法可以傳回 `http::Response<Body>`。路由器會將它轉為框架回應，接著執行相同的中介層與 HTTP 回應準備流程。非同步處理器與完成 FormRequest 驗證的方法同樣適用。

在應用程式相依性中加入 `http = "1.0"` 即可直接使用原生回應型別。

```rust
Route::get("/native", || {
    http::Response::new(openrust::http::Body::from("native"))
})?;
```

用 `Response::from(native)` 將原生回應接入框架，用 `into()` 轉回原生型別。轉換會保留狀態碼、重複回應標頭、協定版本、擴充資料與目前的本文串流。HTTP 核心會在送出時處理 HEAD 和無本文狀態碼。

用 `Response::from_http(native)` 和 `response.into_http()` 在原生回應與框架回應之間轉換，也可以繼續使用 `From` 和 `Into`。

### 依賴請求的回應 {#responsable}

傳回物件需要目前請求來產生回應時，實作 `openrust::contracts::support::Responsable`。路由器會在動作執行後呼叫 `to_response`，此時可讀取路由參數和輸入。結果接著經過一般中介層及 HTTP 回應準備流程。

```rust
use openrust::{
    contracts::support::Responsable,
    http::{HttpError, Request, Response, StatusCode},
    support::facades::Route,
};

struct Report;
impl Responsable for Report {
    async fn to_response(self, request: &mut Request) -> Result<Response, HttpError> {
        Response::json(StatusCode::OK, request.route("id"))
    }
}

Route::get("/reports/{id}", || Report)?;
```

閉包可以直接傳回物件，控制器或經過 FormRequest 驗證的動作可用 `Result` 傳回物件。從 `to_response` 傳回 `HttpError` 會沿用應用程式的例外轉譯。

### 提前傳回已建立的回應 {#prepared-response-exceptions}

在回傳 `Result` 的處理常式或中介軟體中，用 `Err(response.throw_response())` 提前傳送已建立的 `Response` 或 `RedirectResponse`。HTTP 例外處理器會呼叫 `respond` 回呼。為 `HttpResponseException` 註冊的自訂呈現器可覆蓋原回應，也可以用 `take_response()` 一次取出原回應。這類例外預設略過回報。

已有框架或原生回應時，可以用 `abort_response(response)`。需要目前請求的回應物件使用 `Err(abort_responsable(value, request).await)`。若 `to_response` 失敗，原例外交由處理器呈現。按狀態碼中止時使用 `abort(status, message, headers)`。

用 `with_exception(error)` 附加診斷資訊，應用程式可透過 `response.exception()` 讀取。附加例外只會記錄回應中繼資料。

### 附加回應標頭 {#attaching-headers-to-responses}

用 `without_header` 移除一個具型別的回應標頭，用 `without_headers` 批次移除。兩者都回傳回應，可繼續鏈式呼叫。

#### 為處理器結果設定回應標頭及狀態碼 {#response-output-headers}

匯入 `IntoResponse` 後，可直接為字串、`Json<T>` 或 `Created<T>` 等處理器結果設定回應標頭和狀態碼。可傳入一個標頭或鍵值對序列，名稱和值應能轉換為 HTTP 回應標頭。同名值由後寫入的值取代。傳入既有 `HeaderMap` 時保留其中的重複值。

```rust
use openrust::http::{Created, IntoResponse, Response};
use serde_json::json;

async fn create_report() -> Response {
    Created(json!({"id": 42}))
        .with_header("location", "/reports/42")
        .with_headers([("cache-control", "no-store"), ("x-frame-options", "DENY")])
}

async fn prepare_report() -> Response {
    "Report queued".with_status(202)
}
```

無效的回應標頭名稱和值，以及處理器結果的轉換錯誤，均交由應用程式例外處理器。

#### 自訂回應型別 {#custom-response-types}

多個處理器需要回傳相同的狀態、回應標頭和本文時，可實作 `IntoResponse`。處理器可直接回傳該型別。

```rust
use openrust::prelude::*;

struct ReportAccepted(u64);

impl IntoResponse for ReportAccepted {
    fn into_response(self) -> Response {
        Json(serde_json::json!({"report": self.0}))
            .with_status(StatusCode::ACCEPTED)
            .with_header("cache-control", "no-store")
    }
}

async fn report_accepted() -> ReportAccepted {
    ReportAccepted(42)
}
```

借用 `&mut Request` 的處理器也能透過 `HttpFuture<'_, Result<T, HttpError>>` 回傳自訂值。回傳 `Err` 時由應用程式的例外渲染器處理。

```rust
use openrust::http::{HttpError, HttpFuture, IntoResponse, Json, Request, Response, StatusCode};

struct ReportReceipt(u64);

impl IntoResponse for ReportReceipt {
    fn into_response(self) -> Response {
        Json(serde_json::json!({"report": self.0})).with_status(StatusCode::ACCEPTED)
    }
}

fn read_report(request: &mut Request) -> HttpFuture<'_, Result<ReportReceipt, HttpError>> {
    Box::pin(async move {
        let id = request
            .route("id")
            .and_then(|value| value.parse().ok())
            .ok_or(HttpError::NotFound)?;
        Ok(ReportReceipt(id))
    })
}
```

#### 建立回應 {#response-construction}

使用 `Response::new` 將實作 `IntoResponse` 的值轉換成回應。將狀態碼和本文放在元組中，可在轉換時設定狀態碼。

```rust
use openrust::http::{Body, Json, Response, StatusCode};

async fn report_status() -> Response {
    Response::new((StatusCode::ACCEPTED, Json(["queued"])))
}

async fn report_text() -> Response {
    Response::new((StatusCode::OK, Body::from("ready")))
}
```

可將狀態碼、回應標頭或其他 Axum 回應部件放在回應值前面。部件沿用 Axum 的組合順序，最後可以是任何可轉換的框架回應。

```rust
use openrust::http::{IntoResponse, Json, StatusCode};

async fn queue_report() -> impl IntoResponse {
    (
        StatusCode::ACCEPTED,
        [("cache-control", "no-store")],
        Json(["queued"]),
    )
}
```

#### 視圖的狀態碼與回應標頭 {#view-response-status-and-headers}

可在 `View` 上設定 HTTP 狀態碼及回應標頭，然後直接從處理器傳回。方法保留 `View` 型別，仍可繫結資料並渲染片段。同名回應標頭會取代既有值，包括預設的 HTML 內容類型。無效標頭由應用程式例外處理器渲染失敗回應。

```rust
use openrust::view::{View, view};

async fn report_feed() -> View {
    view("report-feed", ())
        .with("title", "Quarterly sales")
        .with_status(202)
        .with_header("content-type", "application/rss+xml")
        .with_headers([("cache-control", "no-store"), ("x-frame-options", "DENY")])
}
```

#### 組合視圖回應 {#composing-view-response}

可將視圖交給 `Response::new`，與狀態碼和回應標頭組合。在 HTTP 處理器中，框架使用目前請求渲染視圖，範本仍可讀取請求資料並執行授權檢查。

```rust
use openrust::{
    http::{Response, StatusCode},
    view::view,
};

async fn report_preview() -> Response {
    Response::new((
        StatusCode::ACCEPTED,
        view("reports.preview", ()).with("title", "Summary & review"),
    ))
    .with_header("cache-control", "no-store")
}
```

#### 快取控制中介層 {#cache-control-middleware}

使用 `CacheHeaders` 和原生時間區間設定快取策略。有效期限向下取整至整數秒，處理器既有的 `Cache-Control` 優先。`etag()` 使用 SHA-256 的前 128 位，為不超過 1 MiB 的緩衝 200 回應提供條件式請求支援。

Inertia 回應在頁面算繪完成後計算 ETag。包含使用者工作階段的路由使用 `private()`。頁面資料變更時會產生新的 ETag。

```rust
use openrust::{http::middleware::CacheHeaders, time::ToSpan};

route.middleware(CacheHeaders::new().public().max_age(5.minutes()).etag());
```

`max_age` 和 `s_maxage` 接受 `ZonedDateTimeArithmetic`。日曆跨度依設定中介層時的 UTC 時間換算，負時長以零計算。條件回應使用進入中介層時的 `If-None-Match` 請求標頭，Inertia 延遲算繪時也遵循此規則。

在需要快取策略的路由上使用 `cache.headers`。選項名稱使用 `snake_case`，以分號分隔。中介層處理成功的 GET 和 HEAD 回應。指定 `etag` 時沿用既有驗證器，或以與框架`xxh128` 相同的 XXH3-128 摘要計算回應本文。串流回應可用 `etag=value` 明確提供驗證器，無須緩衝整個串流。

```rust
Route::get_with("/cacheable", cache_response, |route| {
    route.middleware_name("cache.headers:public;max_age=2628000;etag");
    Ok(())
})?;
```

`last_modified` 接受 Unix 時間戳或日期運算式。`If-None-Match` 或 `If-Modified-Since` 相符時可回傳無本文的 `304 Not Modified`。當請求同時提供兩個驗證條件且回應有 ETag 時，優先比較 ETag。

## 向回應附加 Cookie

在包含 `AddQueuedCookiesToResponse` 的中介軟體堆疊中，用 `Cookie::queue` 將 Cookie 加入佇列，處理器回傳後由中介軟體寫入回應。也可以用 `response.cookie(&cookie, request)?` 直接附加。把 `EncryptCookies` 放在佇列中介軟體之前，讓它同時保護直接附加和排入佇列的 Cookie。 工廠從 Session 設定繼承路徑、網域、Secure 和 SameSite 預設值。有效期限設為零會建立瀏覽器工作階段 Cookie。

```rust
use openrust::{
    cookie::CookieOptions,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Cookie,
};

fn remember(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let cookie = Cookie::make("theme", "dark", 30, &CookieOptions::default())?;
        Cookie::queue(cookie)?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}
```

### 設定與刪除回應 Cookie {#expiring-cookies-early}

一般回應、檢視、檔案和型別化重新導向都支援 `with_cookie` 與 `without_cookie`。名稱、路徑和網域相同時，新的 Cookie 覆蓋原值。空字串是合法的 Cookie 值。刪除時使用 `without_cookie`，原路徑或網域與應用程式預設值不同時請明確傳入。

```rust
use openrust::{cookie::Cookie, http::{Redirect, Response}};

fn save_preferences() -> Response {
    Response::new("Saved")
        .with_cookie(("theme", "dark"))
        .without_cookie(Cookie::new("tour", "").path("/account"))
}

fn redirect_to_account() -> Redirect {
    Redirect::to("/account").with_cookie(("theme", "dark"))
}
```

## 透過回應暫存資料 {#flashing-with-a-response}

回應可為同一工作階段的下一次請求暫存資料。在 `web` 群組的路由中使用 `with(key, value)`。工作階段中介層送出回應時儲存資料，下一次請求可從工作階段讀取。同一個鍵重複寫入時保留最後一個值。

```rust
use openrust::{
    http::{HttpError, Json, Response},
    support::facades::Session,
};
use serde_json::{Value, json};

async fn save_draft() -> Response {
    Response::from("Saved").with("status", "Draft saved")
}

async fn draft_notice() -> Result<Json<Value>, HttpError> {
    Ok(Json(json!({ "status": Session::get("status")? })))
}
```

未接入工作階段中介層的路由正常傳回回應，並略過暫存寫入。無法序列化的值會記入日誌並略過。Inertia 將重新導向替換為協定回應時繼續攜帶回應暫存資料。

## JSON 業務回應 {#business-responses}

`ApiResult` 提供統一業務 JSON 格式，包含 `success`、`code`、`message`，按需附帶 `data`、`meta` 和 `errors`。它是業務回應擴充；HTTP 狀態碼仍表示請求結果。

### 明確回傳業務回應 {#business-response-configuration}

用 `Response::json(status, result)` 將 `ApiResult` 作為統一業務 JSON 回傳。`ApiResult` 保存本文資料，HTTP 狀態由 `Response::json` 接收。

預設例外處理器將 API 路由及設定的 API 前綴下的例外呈現為失敗的 `ApiResult`。`API_PREFIX` 為空時，已比對的 API 路由仍回傳 JSON，包括使用工作階段的驗證例外。驗證例外也包含欄位 `errors`。一般 API 資源使用 `ApiResult`，保留頂層的 `links`、`meta` 等中繼資料。JSON:API 資源沿用協定規定的文件格式。

- 在 API 路由中直接回傳 `Model`、集合、`serde_json::Value` 或 `Vec`，仍依原生 JSON 結構輸出。剛建立的模型仍回傳 HTTP 201。
- 需要密碼確認時，通用 `password.confirm` 中介軟體對 JSON 請求回傳 HTTP 423，本文包含 `message` 欄位。HTML 請求仍重新導向至確認頁。見[密碼確認](../security/authentication.md#password-confirmation)。
- Horizon、Telescope 和 Pulse 的面板 API 保留現有回應欄位、狀態碼和空本文行為。

相關機制見 [API 資源](../eloquent/resources.md)及[例外處理](./errors.md)。

### 成功、失敗與分頁 {#business-response-examples}

在 `routes/api.rs` 註冊時，下列路徑還會帶上應用程式設定的 API 前綴，預設 `/api`。

除另有語言或原文訊息說明外，下方預設訊息範例的目前請求語言為 `en`；切換為 `zh-Hans` 或 `zh-Hant` 時，`Success` 對應 `成功`。函式可以直接用於路由，例如匯入 `Route` 後呼叫 `Route::get("/example-user", user_response)?;`。

```rust
use openrust::{
    http::{ApiResult, PageMeta, Response, StatusCode},
    routing::RoutingError,
    support::facades::Route,
};
use serde_json::json;
use std::collections::BTreeMap;

pub(crate) fn register() -> Result<(), RoutingError> {
    Route::get("/items", || {
        let body = ApiResult::success(json!([{"id": 1, "name": "Notebook"}]))
            .with_message("Loaded.")
            .with_meta(PageMeta {
                page: 1,
                per_page: 10,
                total: 1,
                total_pages: 1,
            });
        Response::json(StatusCode::OK, body)
    })?;
    Route::post("/items", || {
        let body = ApiResult::success(json!({"id": 2})).with_message("Created.");
        Response::json(StatusCode::CREATED, body)
    })?;
    Route::get("/example-validation", || {
        let body = ApiResult::failure("validation_failed", "Invalid input.").with_errors(
            BTreeMap::from([("email".into(), vec!["Email is required.".into()])]),
        );
        Response::json(StatusCode::UNPROCESSABLE_ENTITY, body)
    })?;
    Ok(())
}
```

GET `/api/items` 回傳 HTTP 200：

```json
{
  "success": true,
  "code": "ok",
  "message": "Loaded.",
  "data": [
    {
      "id": 1,
      "name": "Notebook"
    }
  ],
  "meta": {
    "page": 1,
    "per_page": 10,
    "total": 1,
    "total_pages": 1
  }
}
```

POST `/api/items` 回傳 HTTP 201，本文為 `{"success":true,"code":"ok","message":"Created.","data":{"id":2}}`。

GET `/api/example-validation` 回傳 HTTP 422：

```json
{
  "success": false,
  "code": "validation_failed",
  "message": "Invalid input.",
  "errors": {
    "email": [
      "Email is required."
    ]
  }
}
```

`ApiResult::success` 搭配成功狀態，`ApiResult::failure` 搭配錯誤狀態。HTTP 狀態都傳給 `Response::json`。

`ApiResult::empty()`、`success(())` 和 `success(Value::Null)` 省略 `data`；空物件、空陣列、`0`、`false` 和空字串仍保留。HTTP 204、205、304 及資訊狀態碼傳送空本文。序列化錯誤交給[例外處理](./errors.md)。

#### 最簡單的成功回應 {#business-response-success}

最簡單的成功呼叫回傳 HTTP **200**：

```rust
use openrust::http::{ApiResult, HttpError, Response, StatusCode};
use serde_json::json;

fn user_response() -> Result<Response, HttpError> {
    Response::json(
        StatusCode::OK,
        ApiResult::success(json!({"id": 1, "name": "Ada"})),
    )
}
```

```json
{
  "success": true,
  "code": "ok",
  "message": "Success",
  "data": {
    "id": 1,
    "name": "Ada"
  }
}
```

#### 空資料與無本文回應 {#business-response-empty}

下列三個函式都回傳 HTTP **200**，但只有第一個省略 `data`：

```rust
use openrust::http::{ApiResult, HttpError, Response, StatusCode};
use serde_json::json;

fn empty_response() -> Result<Response, HttpError> {
    Response::json(StatusCode::OK, ApiResult::empty())
}

fn empty_object_response() -> Result<Response, HttpError> {
    Response::json(StatusCode::OK, ApiResult::success(json!({})))
}

fn empty_array_response() -> Result<Response, HttpError> {
    Response::json(StatusCode::OK, ApiResult::success(json!([])))
}
```

`empty_response`、`empty_object_response`、`empty_array_response` 的完整 JSON 本文依序為：

```json
{
  "success": true,
  "code": "ok",
  "message": "Success"
}
```

```json
{
  "success": true,
  "code": "ok",
  "message": "Success",
  "data": {}
}
```

```json
{
  "success": true,
  "code": "ok",
  "message": "Success",
  "data": []
}
```

需要 HTTP **204** 時，整個本文為空，而不是回傳空的業務封裝：

```rust
use openrust::http::Response;

fn no_content_response() -> Response {
    Response::no_content()
}
```

此回應狀態為 `204 No Content`，**本文為零位元組**，用戶端不要將它解析為 JSON。

### 國際化訊息 {#business-response-localization}

預設成功訊息讀取 `response.ok`，使用目前的請求語言和既有回退機制。應用程式可在目前語言目錄的 `response.json` 覆寫這些詞條。請求語言的設定與選擇見[本地化](../digging-deeper/localization.md)；無需在每個回應中解析請求標頭。

`with_message` 和 `failure` 的訊息是原文，不自動翻譯。需要翻譯時使用 `with_message_key`，在最終序列化時解析。下例在應用程式預設語言目錄的 `lang/zh-Hans/messages.json` 定義詞條，並在目前語言為 `zh-Hans` 時回傳：

```json
{
  "created": "已创建 :name。"
}
```

```rust
use openrust::http::{ApiResult, HttpError, Response, StatusCode};
use std::collections::BTreeMap;

fn localized_response() -> Result<Response, HttpError> {
    Response::json(
        StatusCode::OK,
        ApiResult::success(1).with_message_key(
            "messages.created",
            BTreeMap::from([("name".into(), "Notebook".into())]),
        ),
    )
}
```

```json
{
  "success": true,
  "code": "ok",
  "message": "已创建 Notebook。",
  "data": 1
}
```

英文詞條放在 `lang/en/messages.json`：

```json
{
  "created": "Created :name."
}
```

上方本地化範例回傳 HTTP **200**。目前請求語言切換為 `en` 時，完整本文變為：

```json
{
  "success": true,
  "code": "ok",
  "message": "Created Notebook.",
  "data": 1
}
```

### 自訂欄位 {#business-response-fields}

`with_field` 從回應根開始設定點路徑，`without_field` 刪除對應欄位；支援巢狀物件及陣列索引。`additional` 淺合併字面的頂級鍵，可傳 JSON Map 或鍵值對陣列。操作按呼叫順序生效，後者覆蓋前者。修改 JSON 欄位時，HTTP 狀態仍由 `Response::json` 指定。

缺失路徑會自動建立，既有 null 可作為空佔位；經過非 null 純量時回傳序列化錯誤，不靜默覆蓋父資料。刪除缺失路徑不報錯。沿用既有 `Arr` 規則：`*` 是字面鍵，連續數字索引保持陣列，跨索引新增或刪除中間元素會保留鍵並呈現為 JSON 物件，不自動重排。含點號的字面鍵使用片段陣列，例如 `["data", "user", "first.name"]`。字串刪除路徑優先刪除完整的頂級字面鍵，與 `Arr::forget` 相同。

欄位操作在預設空值省略及訊息翻譯之後執行，因此可以顯式加入 `data: null`、覆蓋 `code` 或刪除 `message`。應用應自行維持自訂後公開協定的一致性。

下列回應回傳 HTTP 200：

```rust
use openrust::http::{ApiResult, HttpError, Response, StatusCode};
use serde_json::json;

fn custom_response() -> Result<Response, HttpError> {
    Response::json(
        StatusCode::OK,
        ApiResult::success(json!({"id": 1}))
            .with_message("Saved.")
            .additional(
                json!({"trace_id": "first", "code": "saved"})
                    .as_object()
                    .unwrap()
                    .clone(),
            )
            .without_field("trace_id")
            .with_field("trace_id", "request-123"),
    )
}
```

```json
{
  "success": true,
  "code": "saved",
  "message": "Saved.",
  "data": {
    "id": 1
  },
  "trace_id": "request-123"
}
```

以下完整範例回傳 HTTP **200**，同時展示頂級欄位新增與刪除、巢狀欄位新增／修改／刪除、陣列元素修改與附加，以及含點號的字面鍵：

```rust
use openrust::http::{ApiResult, HttpError, Response, StatusCode};
use serde_json::json;

fn customized() -> Result<Response, HttpError> {
    Response::json(
        StatusCode::OK,
        ApiResult::success(json!({
            "user": {"name": "Before", "password": "private"},
            "items": [{"id": 1}]
        }))
        .additional([("request_id", json!("req-123")), ("temporary", json!(true))])
        .with_field("data.user.name", "Ada")
        .with_field("data.user.profile.city", "Shanghai")
        .with_field("data.items.0.selected", true)
        .with_field("data.items.1", json!({"id": 2}))
        .without_field("data.user.password")
        .without_field("temporary")
        .with_field(["data", "user", "first.name"], "Ada"),
    )
}
```

```json
{
  "success": true,
  "code": "ok",
  "message": "Success",
  "request_id": "req-123",
  "data": {
    "user": {
      "name": "Ada",
      "profile": {
        "city": "Shanghai"
      },
      "first.name": "Ada"
    },
    "items": [
      {
        "id": 1,
        "selected": true
      },
      {
        "id": 2
      }
    ]
  }
}
```

#### 陣列刪除與跳過索引 {#business-response-array-boundaries}

下列兩個函式均回傳 HTTP **200**。刪除索引 `1`，或在缺少索引 `1` 時直接新增索引 `2`，都會保留原來的數字鍵。兩者的完整回應相同：

```rust
use openrust::http::{ApiResult, HttpError, Response, StatusCode};
use serde_json::json;

fn removed_item_response() -> Result<Response, HttpError> {
    Response::json(
        StatusCode::OK,
        ApiResult::success(json!({
            "items": [{"id": 1}, {"id": 2}, {"id": 3}]
        }))
        .without_field("data.items.1"),
    )
}

fn sparse_item_response() -> Result<Response, HttpError> {
    Response::json(
        StatusCode::OK,
        ApiResult::success(json!({
            "items": [{"id": 1}]
        }))
        .with_field("data.items.2", json!({"id": 3})),
    )
}
```

```json
{
  "success": true,
  "code": "ok",
  "message": "Success",
  "data": {
    "items": {
      "0": {
        "id": 1
      },
      "2": {
        "id": 3
      }
    }
  }
}
```

若公共協定要求 JSON 陣列，請使用連續索引。刪除不存在的路徑不影響回應；如果 `data.user` 已是非 null 純量，再設定 `data.user.name` 會產生序列化錯誤，框架按服務例外處理，不會直接覆寫原純量。

### 應用資訊介面 {#api-application-info}

根應用透過 `ApiController::index` 提供公開的 `GET /api`。名稱及版本讀取 `app.name`、`app.version`，可透過 `APP_NAME`、`APP_VERSION` 設定；位址遵循 `API_PREFIX`，例如 `api/admin` 對應 `/api/admin`。無需認證擴充或資料庫。此端點將 `ApiResult` 傳給 `Response::json`，`name` 和 `version` 位於 `data` 中。

`ApiResult` 的預設訊息使用請求語言，英文為 `Success`，簡體與繁體中文為 `成功`。框架隨附既有 18 種預設語言的回應詞條，`lang:publish` 會發佈 `response.json` 供應用覆蓋。自訂鍵缺失時遵循既有語言回退；翻譯來源格式錯誤時回傳安全的服務例外，不把翻譯診斷偽裝為成功訊息。

## 重新導向回應

使用 `Redirect::to` 前往 URL，或以 `Redirect::route` 前往命名路由。`RedirectOptions` 預設使用 302，並支援回應標頭。`Redirect::guest` 將存取目標存入目前工作階段，`Redirect::intended` 讀取並清除它。工作階段沒有存取目標時使用備用位址。

用 `Redirect::action` 前往[已註冊的控制器動作](./urls.md#urls-for-controller-actions)。

`Redirect::refresh` 重新導向至移除查詢字串的目前路徑。`Redirect::secure` 從應用程式路徑產生 HTTPS 目的地。`Redirect::away` 將明確的 HTTP(S) URL 或相對參照寫入 `Location`，呼叫時請傳入可信任的目的地。`Redirect::signed_route` 和 `Redirect::temporary_signed_route` 重新導向至絕對簽章 URL。`Redirect::back` 依序使用同源 Referer、上一個工作階段 URL 和備用位址。`Redirect::get_intended_url` 讀取目前的預期位址，`Redirect::set_intended_url` 明確寫入預期位址。兩個方法都接收目前的請求。

路由層級的重新導向使用[路由註冊方法](./routing.md#redirect-routes)。在處理器中傳回重新導向時使用 `Redirect`。

### 重新導向至處理器 {#redirecting-to-routes}

在非同步處理器中回傳 `redirect!(handler, ...)` 或 `http::Redirect::route(handler, params)`，使用和 `route!` 相同的路由參數，預設回傳 302。巨集可從 `openrust::http` 或 Prelude 匯入。使用 `with_header` 或 `with_headers` 設定並驗證回應標頭，同名值以最後一次設定為準。URL 無法產生或回應標頭無效時，由應用程式的例外處理器呈現錯誤。

```rust
use openrust::prelude::*;

async fn jump() -> Redirect {
    redirect!(archive, 2026)
        .status(StatusCode::SEE_OTHER)
        .with_query([("tab", "new entries")])
        .with_fragment("results")
        .with("notice", "Saved")
}
```

使用 `status(StatusCode)` 設定狀態，也可以用 `permanent()` 回傳 301。在 Web 路由中，`with` 將可序列化為 JSON 的資料快閃至工作階段，供下一次請求讀取。

### 重新導向 URL 片段 {#redirect-url-fragments}

呼叫 `with_fragment("details")` 取代目前的片段，或用 `without_fragment()` 移除片段。兩者皆保留 URL 路徑與查詢參數，並同步更新 `Location` 回應標頭與 HTML 跳轉連結。方法回傳 `Result`，以便處理無效的重新導向目標。

重新導向 URL 會對片段中的空白和非 ASCII 字元進行百分號編碼。`%20` 等已有編碼會原樣保留。

### 同源重新導向 {#same-origin-redirects}

呼叫 `redirect.enforce_same_origin(request, "/fallback", true, true)`，將目標與目前的請求比對。主機必須相同，兩個布林參數分別控制是否驗證協定與連接埠。比對採用請求生效的實際來源，包含受信任的代理設定，並將明確指定的預設連接埠與省略連接埠視為相同。相對目標沒有主機，因此會使用備用網址。請傳入受信任的備用網址，例如固定的應用程式路徑。

### 重新導向時暫存工作階段資料 {#redirecting-with-flashed-session-data}

在啟用工作階段的 Web 路由中，使用 `with` 暫存值，`with_input` 保留輸入，`with_errors` 附加命名的 `MessageBag`。Rust 方法明確接收目前請求的可變參考。處理常式可以直接傳回 `RedirectResponse`。狀態碼、回應標頭及工作階段更新沿用一般的 HTTP 回應流程。

```rust
use openrust::{
    http::{HttpError, HttpFuture, RedirectResponse, Request},
    support::facades::Redirect,
};
use serde_json::json;

fn save_profile(request: &mut Request) -> HttpFuture<'_, Result<RedirectResponse, HttpError>> {
    Box::pin(async move {
        Redirect::to("/profile", Default::default())?
            .with(request, "status", json!("saved"))?
            .only_input(request, &["name"])
            .await
    })
}
```

向 `with_input` 傳入 `None` 時，讀取請求的表單或 JSON 欄位及查詢參數。上傳檔案會被排除。使用 `only_input` 或 `except_input` 依點路徑篩選欄位。下一次請求可用 `request.old(Some("name"))` 讀取舊輸入，並從工作階段讀取暫存值。

## 其他回應類型 {#other-response-types}

### 返回上一頁或登入前目標 {#back-and-intended-redirects}

用 `Redirect::back()` 返回上一頁，也可同時暫存狀態訊息。目標依序取同源 Referer、工作階段記錄的上一頁及應用程式根位址。`status` 接收 `303` 等數字或 `StatusCode`。

```rust
use openrust::http::Redirect;

async fn update_contact() -> Redirect {
    Redirect::back().status(303).with("notice", "Contact updated")
}

async fn dashboard() -> &'static str {
    "Dashboard"
}

async fn after_login() -> Redirect {
    Redirect::intended(dashboard, ())
}
```

登入後可用 `Redirect::intended(handler, parameters)` 返回原目標，該位址只會被讀取一次。沒有已記錄的位址時，用傳入的處理器及參數產生目標。

### 視圖回應 {#view-responses}

用 `Response::view` 渲染已準備好的視圖，並指定狀態碼與回應標頭。可傳入 `view("name", ())`，也能用 `View::first` 門面選取第一個可用的範本。渲染保留目前請求的上下文。

### JSON 回應 {#json-responses}

用 `Response::json(StatusCode::CREATED, data)?` 指定狀態碼，並序列化實作了 `serde::Serialize` 的值。回應會設定 `Content-Type: application/json`。用 `header` 或 `with_headers` 附加回應標頭。路由直接回傳 JSON 值時使用 HTTP 200。

### JSONP 回應 {#jsonp-responses}

用 `Response::jsonp(status, Some(callback), data)` 將 JSON 資料傳給 JavaScript 回呼。回呼名稱支援點分名稱與方括號字面值鍵。無效的回呼名稱會回傳 HTTP 400。傳入 `None` 會回傳一般 JSON 回應。

### Markdown 回應 {#markdown-responses}

用 `Response::markdown(status, content)` 傳送 Markdown 原始文字，媒體類型為 `text/markdown; charset=utf-8`。由用戶端決定如何渲染。

### 空回應 {#empty-responses}

用 `Response::no_content()` 回傳無本文的 HTTP 204。用 `Response::empty(status)` 指定其他狀態碼，用 `with_headers` 附加回應標頭。

### 檔案下載 {#file-downloads}

用 `Response::download(path, name, headers, "attachment").await` 下載本機檔案。傳入 `Some(name)` 指定下載名稱，傳入 `None` 沿用原檔名。使用 `"inline"` 可指定行內處置。

### 檔案回應 {#file-responses}

用 `Response::file(path, headers).await` 回傳本機檔案、媒體類型與長度。兩種方法都將應用程式選定的一般檔案分段傳送，預設採用公開快取策略。

HTTP Kernel 在回應中介層後處理單一位元組區間。`If-Range` 可比對強 ETag 或檔案的 `Last-Modified`。HEAD 回傳完整檔案的中繼資料，本文為空。需要快取重新驗證及 `304 Not Modified` 時，為路由設定 `cache.headers`。格式無效或含多個區間的請求會回傳完整檔案。

### 型別化檔案回應 {#typed-file-responses}

用 `File::new` 在瀏覽器中顯示檔案，用 `File::download` 傳送附件。相對路徑從應用程式根目錄解析，應由應用程式選擇路徑或從可信記錄取得。檔案不存在或目標為目錄時傳回 404。檔案回應支援依修改時間判定的條件式請求及單一位元組範圍。

```rust
use openrust::http::File;

async fn show_report() -> File {
    File::new("storage/reports/quarterly.txt")
        .with_header("cache-control", "private, no-store")
}

async fn download_report() -> File {
    File::download("storage/reports/quarterly.txt")
        .name("Quarterly Report.txt")
        .content_type("text/plain")
        .with_header("cache-control", "private, no-store")
}
```

用 `name` 設定瀏覽器顯示的檔名，用 `content_type` 覆寫推斷的媒體類型。透過 `with_header` 或 `with_headers` 設定快取策略。

#### 重用檔案回應設定 {#reusing-file-response-settings}

可複製 `File`，在保留路徑與回應標頭的同時為下載設定不同的檔名。每次回應都在傳送時開啟檔案。

```rust
use openrust::http::File;

fn report_downloads() -> (File, File) {
    let report = File::download("storage/reports/quarterly.txt")
        .with_header("cache-control", "private, no-store");

    (report.clone().name("Summary.txt"), report.name("Quarterly Report.txt"))
}
```

#### 組合檔案回應 {#composing-file-response}

可將檔案交給 `Response::new`，在請求開啟檔案前設定回應。條件請求與範圍請求仍會生效。

```rust
use openrust::http::{File, Response, StatusCode};

async fn export_report() -> Response {
    Response::new((
        StatusCode::ACCEPTED,
        File::download("storage/reports/daily.csv"),
    ))
    .with_header("cache-control", "private, no-store")
}
```

### 下載後刪除暫存檔案 {#delete-after-send}

為單次回應專門產生的檔案可使用 `delete_after_send()`。GET 成功後刪除檔案，用戶端中途斷線時在回應本文釋放後刪除。HEAD、條件式請求的 304 和 HTTP 錯誤會保留檔案。每次匯出應使用獨立且由應用程式控制的路徑。

```rust
use openrust::http::File;

async fn deliver_export() -> File {
    File::download("storage/exports/export-a.txt")
        .name("Report.txt")
        .with_header("cache-control", "private, no-store")
        .delete_after_send()
}
```

## 串流回應 {#streamed-responses}

使用 `Response::stream` 傳送原始資料區塊時，回應會帶上 `X-Accel-Buffering: no`。

### 傳回 Streamed 回應 {#typed-streamed-response}

已有不會失敗的分塊串流時使用 `Streamed::new`。非同步生產者使用 `Streamed::channel`，透過 `sender.send` 等待可用的通道容量。回應本文遭捨棄時，包括用戶端中斷連線，框架會在目前的等待點取消生產者。持有傳送端的獨立工作可以等待 `sender.closed()`，然後非同步清理資源。向已關閉的回應傳送資料會傳回 `ClientGone`。其他生產者錯誤會被回報並終止回應。預設媒體類型為 `text/plain; charset=utf-8`。

```rust
use openrust::{http::Streamed, stream};

async fn report_progress() -> Streamed {
    Streamed::channel(async |sender| {
        sender.send("Preparing report\n").await?;
        sender.send("Ready\n").await?;
        Ok(())
    })
}

async fn report_lines() -> Streamed {
    Streamed::new(stream::iter(["Heading\n", "Detail\n"]))
        .content_type("text/markdown")
}
```

串流回呼和通道生產者可解析處理器使用的同一個請求級服務。 通道生產者會在建立回應時作用中的 tracing span 內執行。回應本文及其生產者結束後，框架釋放這些服務。用戶端斷線後，通道傳送會傳回 `ClientGone`。如果生產者需要請求本文或工作階段修改結果，請先在處理器中取出相關資料。

### 在瀏覽器中讀取串流回應 {#consuming-streamed-responses}

使用 Fetch 的本文讀取器可以逐段讀取內容。對於串流 JSON 文件，可累積文字，在串流結束後解析。

SSE 可以用 `EventSource` 依事件名稱監聽，收到預設結束標記後關閉連線。

```javascript
const source = new EventSource('/events');
source.addEventListener('snapshot', (event) => {
    renderSnapshot(JSON.parse(event.data));
});
source.addEventListener('update', (event) => {
    if (event.data === '</stream>') source.close();
});
```

### 串流 JSON 回應 {#streamed-json-responses}

透過 `Response::stream_json` 和 `StreamedJson::object` 將資料列串流放進 JSON 物件。`StreamedJson::items` 在每列到達時序列化。固定值使用 `StreamedJson::value`，巢狀陣列使用 `StreamedJson::array`。使用 `StreamedJson::entries` 可將鍵值對逐項寫入 JSON 物件。

串流 JSON 與 JSON 事件資料沿用 預設字串跳脫。SSE JSON 保留無須跳脫的非 ASCII 文字。

```rust
use futures_util::stream;
use openrust::http::{HttpError, Response, StatusCode, StreamedJson};

let users = stream::iter([Ok::<_, HttpError>(1), Ok(2)]);
let data = StreamedJson::object([("users", StreamedJson::items(users))]);
let response = Response::stream_json(StatusCode::OK, data);
```

#### 傳回 JsonStream {#typed-json-stream}

傳回 `JsonStream::new(items)` 可逐項編碼 JSON 陣列，無須先收集資料。資料來源可能失敗時使用 `JsonStream::try_new`。透過 `key` 將陣列放入 JSON 物件的指定欄位。字串使用 Serde 的標準 UTF-8 JSON 編碼。來源資料或序列化發生錯誤時，框架會回報錯誤並中止傳輸，未完成的 JSON 不會被補齊。

```rust
use openrust::{http::JsonStream, stream};

async fn list_names() -> JsonStream {
    JsonStream::new(stream::iter(["Ada", "林"]))
}

async fn list_reports() -> JsonStream {
    JsonStream::new(stream::iter([1001, 1002]))
        .key("reports")
        .with_header("cache-control", "no-store")
}
```

### 伺服器傳送事件（SSE） {#event-streams}

`Response::event_stream` 傳送 `text/event-stream` 並關閉快取與代理緩衝。`StreamedEvent::message` 使用 `update` 事件。具名文字事件使用 `StreamedEvent::new`，JSON 資料使用 `StreamedEvent::json`。預設結束事件帶有 `</stream>`。`Response::event_stream_with_end` 接收自訂結束事件，傳入 `None` 可省略結束事件。

回應標頭送出後，JSON 或下載資料來源失敗會以傳輸錯誤結束本文。應用程式中的 SSE 資料來源失敗時，會交由目前應用程式的例外處理器回報，連線關閉且不傳送結束事件。

#### 傳回 EventStream {#typed-event-stream}

已有事件來源時使用 `EventStream::new`，非同步生產者使用 `EventStream::channel`。用 `Event::new` 設定瀏覽器監聽的事件名稱，用 `id` 設定重新連線時透過 `Last-Event-ID` 回傳的識別碼。正常結束時預設傳送資料為 `</stream>` 的 `update` 事件。可用 `end_with` 取代結束事件，或用 `without_end_event` 省略。沒有事件時預設每 15 秒傳送保活註解。匯入 `openrust::time::ToSpan` 後可用 `keep_alive(30.seconds())` 設定其他間隔。日曆區間依應用程式時鐘計算。

事件串流停止讀取通道時，框架會取消通道生產者。持有傳送端的獨立工作可以等待 `sender.closed()`，然後非同步清理資源。

```rust
use openrust::{
    http::{Json, sse::{Event, EventStream}},
    stream,
};

async fn updates() -> EventStream {
    EventStream::new(stream::iter([
        Event::new("report", Json(["ready"])).id("17"),
    ]))
}

async fn live_progress() -> EventStream {
    EventStream::channel(async |sender| {
        sender.send("Starting").await?;
        sender.send(Event::new("done", "Ready")).await?;
        Ok(())
    })
    .without_end_event()
}
```

可將視圖當作事件資料，傳送事件時才渲染。渲染遵循視圖片段和 HTML 跳脫規則。渲染失敗時框架會回報例外、略過該事件，並繼續傳送後續事件。

```rust
use openrust::{
    http::sse::{Event, EventStream},
    stream, view::view,
};

async fn notice() -> EventStream {
    let notice = view("notifications.notice", ())
        .with("title", "Ready & waiting")
        .fragment("message");

    EventStream::new(stream::iter([Event::new("notice", notice)]))
}
```

### 串流下載 {#streamed-downloads}

`Response::stream_download` 分段傳送下載內容。提供檔名時，框架依指定的處置方式產生 `Content-Disposition`，並視需要附加 UTF-8 檔名。檔名為 `None` 時，由呼叫端提供的回應標頭決定處置方式。

### 下載動態產生的內容 {#downloads-of-generated-content}

用 `Download::new(name, body)` 傳回已產生的內容，例如 CSV。媒體類型由檔名推斷，也可透過 `content_type` 覆寫。不會失敗的區塊使用 `Download::stream`，可能失敗的串流使用 `Download::try_stream`。遇到第一個來源錯誤時，應用程式會回報該錯誤並中止下載。

原生 `Download`、`File` 和儲存檔案回應在 `Content-Disposition` 中為 ASCII `filename` 加上雙引號。若備用檔名與原名不同，`filename*` 會保留經過百分比編碼的 UTF-8 原名。例如 `Résumé.csv` 對應 `filename="Resume.csv"; filename*=UTF-8''R%C3%A9sum%C3%A9.csv`。讀取時優先使用 `filename*`。

```rust
use std::io;

use openrust::{http::Download, stream};

async fn export_ready() -> Download {
    Download::new("users.csv", "id,name\n42,Ada\n")
}

async fn export_stream() -> Download {
    let rows = stream::iter([Ok::<_, io::Error>("id,name\n"), Ok("42,Ada\n")]);
    Download::try_stream("users.csv", rows)
}
```

可透過 `openrust::stream` 建構非同步串流，也可使用任何既有的 `Stream` 實作。

## 回應巨集 {#response-macros}

在 Service Provider 的 `boot` 中註冊非同步回應巨集。巨集接收 JSON 值參數並回傳 HTTP 回應。

```rust
use openrust::{
    http::{HttpError, Response as HttpResponse, StatusCode},
    support::facades::Response,
};

Response::r#macro("caps", |arguments| async move {
    let [serde_json::Value::String(value)] = arguments.as_slice() else {
        return Err(HttpError::InvalidRequest);
    };
    HttpResponse::json(StatusCode::OK, value.to_uppercase())
})?;
```

在路由或控制器中按名稱呼叫。

```rust
Response::call("caps", vec!["hello".into()]).await
```

`has_macro` 檢查目前的工廠。`mixin` 接收明確列出的 `ResponseMacro` 與替換開關。`flush_macros` 清空目前應用程式的登記表。每個應用程式使用自己的回應工廠。

## 回應門面 {#response-facade}

在應用程式作用域中匯入 `support::facades::Response`。它委託給同一應用程式的 `http::ResponseFactory`，也可以透過容器的 `response` 名稱解析該工廠。回應值型別仍是 `http::Response`。

```rust
use openrust::{
    http::{HeaderMap, StatusCode},
    support::facades::{Response, Route},
};

Route::get("/status", || async {
    Response::json(
        serde_json::json!({"status": "ready"}),
        StatusCode::OK,
        HeaderMap::new(),
    )
})?;
```

`make` 接受可轉換為回應的字串或結構化資料；`no_content`、`json`、`jsonp`、`markdown` 接受明確狀態與回應標頭。`stream` 使用 Rust 非同步串流，`stream_json` 使用 `StreamedJson`，`event_stream` 預設附加 `</stream>`；用 `event_stream_with_end(..., None)` 關閉結束事件。檔案與串流下載使用 `file`、`download` 和 `stream_download`。

`view` 渲染目前請求上的視圖，`view_first` 選擇第一個存在的視圖。持有 `&mut Request` 的處理器用 `view_for_request`，或先用 `request.with_container(async { ... }).await` 借出請求。`redirect_to`、`redirect_to_route` 和 `redirect_to_action` 重用應用程式路由與 URL 產生器；`redirect_guest` 和 `redirect_to_intended` 修改目前請求的 Session。
