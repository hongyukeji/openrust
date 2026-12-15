# HTTP 响应

## 创建响应

用 `Response::json` 返回 JSON 数据和明确的状态码。通过 `header` 或 `with_headers` 设置类型化 HTTP 响应头。用 `Response::stream` 从 Rust 流逐块发送正文。

输入读取和 JSON 响应的完整示例见[控制器](./controllers.md)。

### 字符串和 JSON {#strings-and-arrays}

字符串以纯文本返回。可信 HTML 用 `Html::raw` 或视图响应。

```rust
use openrust::{http::Json, support::facades::Route};

Route::get("/greeting", || "Hello")?;
Route::get("/numbers", || Json([1, 2, 3]))?;
Route::get("/bytes", || vec![0_u8, 255])?;
```

发送结构化数据时，用 `Json` 包装数组和向量。直接返回字节向量或字节数组时，媒体类型为 `application/octet-stream`。

### HTML 响应与片段 {#html-responses-and-fragments}

用 `Html::raw` 将可信标记作为 `text/html` 发送。用 `View::with_html` 向模板插入可信标记。Blade 的 <code v-pre>{{ $value }}</code> 会转义普通视图数据，包括通过 `with` 传入的 `Html`。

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

### 创建成功、空响应和状态码 {#created-and-no-content}

返回 `Created(value)` 可将实现 `Serialize` 的值序列化为 JSON，并发送 HTTP 201。返回 `NoContent` 可发送没有正文的 HTTP 204。其他处理器可返回 `(StatusCode, value)` 来指定状态码，其中的值按原有规则转换为响应。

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

使用 `response.with_status(503)` 或传入 `StatusCode` 来更改已构造响应的状态，保留响应头和内容。HTTP 内核仍按协议处理 HEAD、信息性状态码、204 和 304 的空正文。

### 原生 HTTP 响应 {#native-http-responses}

路由闭包和控制器方法可以返回 `http::Response<Body>`。路由器将其转换为框架响应，继续经过相同的中间件和 HTTP 响应准备流程。异步处理器和完成 FormRequest 验证的方法同样适用。

在应用依赖中加入 `http = "1.0"` 即可直接使用原生响应类型。

```rust
Route::get("/native", || {
    http::Response::new(openrust::http::Body::from("native"))
})?;
```

用 `Response::from(native)` 将原生响应接入框架，用 `into()` 转回原生类型。转换保留状态码、重复响应头、协议版本、扩展和当前正文流。HTTP 内核在发送时处理 HEAD 和无正文状态码。

用 `Response::from_http(native)` 和 `response.into_http()` 在原生响应与框架响应之间转换，也可以继续使用 `From` 和 `Into`。

### 依赖请求的响应 {#responsable}

返回对象需要当前请求来生成响应时，实现 `openrust::contracts::support::Responsable`。路由器在动作执行后调用 `to_response`，此时可读取路由参数和输入。结果继续经过常规中间件和 HTTP 响应准备流程。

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

闭包可直接返回对象，控制器或经过 FormRequest 验证的动作可用 `Result` 返回对象。从 `to_response` 返回 `HttpError` 会沿用应用异常渲染。

### 提前返回已构造的响应 {#prepared-response-exceptions}

在返回 `Result` 的处理器或中间件中，用 `Err(response.throw_response())` 提前发送已构造的 `Response` 或 `RedirectResponse`。HTTP 异常处理器会调用 `respond` 回调。为 `HttpResponseException` 注册的自定义渲染器可覆盖原响应，也可用 `take_response()` 一次性取出原响应。这类异常默认跳过报告。

已持有框架或原生响应时，可以用 `abort_response(response)`。请求感知对象使用 `Err(abort_responsable(value, request).await)`。若 `to_response` 失败，原错误交由异常处理器渲染。按状态码中止时使用 `abort(status, message, headers)`。

用 `with_exception(error)` 附加诊断信息，应用代码可通过 `response.exception()` 读取。附加异常只记录响应元数据。

### 向响应附加响应头 {#attaching-headers-to-responses}

用 `without_header` 删除一个类型化响应头，用 `without_headers` 批量删除。两者都返回响应，可以继续链式调用。

#### 为处理器结果设置响应头和状态码 {#response-output-headers}

导入 `IntoResponse` 后，可直接为字符串、`Json<T>` 或 `Created<T>` 等处理器结果设置响应头和状态码。可传入一个响应头或键值对序列，名称和值应能转换为 HTTP 响应头。同名值由后写入的值替换。传入已有 `HeaderMap` 时保留其中的重复值。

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

非法的响应头名称和值，以及处理器结果的转换错误，均交给应用异常处理器。

#### 自定义响应类型 {#custom-response-types}

多个处理器需要返回相同的状态、响应头和正文时，可实现 `IntoResponse`。处理器可以直接返回该类型。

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

借用 `&mut Request` 的处理器也能通过 `HttpFuture<'_, Result<T, HttpError>>` 返回自定义值。返回 `Err` 时由应用的异常渲染器处理。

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

#### 构造响应 {#response-construction}

使用 `Response::new` 将实现 `IntoResponse` 的值转换成响应。将状态码和正文放在元组中，可以在转换时设置状态码。

```rust
use openrust::http::{Body, Json, Response, StatusCode};

async fn report_status() -> Response {
    Response::new((StatusCode::ACCEPTED, Json(["queued"])))
}

async fn report_text() -> Response {
    Response::new((StatusCode::OK, Body::from("ready")))
}
```

可将状态码、响应头或其他 Axum 响应部件放在响应值前面。部件沿用 Axum 的组合顺序，末尾可以是任何可转换的框架响应。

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

#### 视图的状态码与响应头 {#view-response-status-and-headers}

可在 `View` 上设置 HTTP 状态码和响应头，然后直接从处理器返回。方法保留 `View` 类型，仍可绑定数据和渲染片段。同名响应头会替换已有值，包括默认的 HTML 内容类型。非法响应头由应用异常处理器渲染失败响应。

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

#### 组合视图响应 {#composing-view-response}

可将视图交给 `Response::new`，与状态码和响应头组合。在 HTTP 处理器中，框架使用当前请求渲染视图，模板仍可读取请求数据并执行授权检查。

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

#### 缓存控制中间件 {#cache-control-middleware}

使用 `CacheHeaders` 和原生时间区间配置缓存策略。有效期向下取整到整数秒，处理器已有的 `Cache-Control` 优先。`etag()` 使用 SHA-256 的前 128 位，为不超过 1 MiB 的缓冲 200 响应提供条件请求支持。

Inertia 响应在页面渲染完成后计算 ETag。包含用户会话的路由使用 `private()`。页面载荷变化时会生成新的 ETag。

```rust
use openrust::{http::middleware::CacheHeaders, time::ToSpan};

route.middleware(CacheHeaders::new().public().max_age(5.minutes()).etag());
```

`max_age` 和 `s_maxage` 接受 `ZonedDateTimeArithmetic`。日历跨度按配置中间件时的 UTC 时间换算，负时长按零处理。条件响应使用进入中间件时的 `If-None-Match` 请求头，Inertia 延迟渲染时也遵循该规则。

在需要缓存策略的路由上使用 `cache.headers`。选项名使用 `snake_case`，用分号分隔。中间件处理成功的 GET 和 HEAD 响应。指定 `etag` 时沿用已有的验证器，或用与框架`xxh128` 相同的 XXH3-128 摘要计算响应体。流式响应可用 `etag=value` 显式提供验证器，无需缓冲整个流。

```rust
Route::get_with("/cacheable", cache_response, |route| {
    route.middleware_name("cache.headers:public;max_age=2628000;etag");
    Ok(())
})?;
```

`last_modified` 接受 Unix 时间戳或日期表达式。`If-None-Match` 或 `If-Modified-Since` 匹配时可以返回无正文的 `304 Not Modified`。当请求同时提供两个验证条件且响应有 ETag 时，优先比较 ETag。

## 向响应附加 Cookie

在包含 `AddQueuedCookiesToResponse` 的中间件栈中，用 `Cookie::queue` 将 Cookie 加入队列，处理器返回后由中间件写入响应。也可以用 `response.cookie(&cookie, request)?` 直接附加。把 `EncryptCookies` 放在队列中间件之前，让它同时保护直接附加和排队写入的 Cookie。 工厂从 Session 配置继承路径、域、Secure 和 SameSite 默认值。有效期设为零会创建浏览器会话 Cookie。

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

### 设置和删除响应 Cookie {#expiring-cookies-early}

普通响应、视图、文件和类型化重定向都支持 `with_cookie` 和 `without_cookie`。名称、路径和域相同时，新 Cookie 覆盖原值。空字符串是合法的 Cookie 值。删除时用 `without_cookie`，原路径或域与应用默认值不同时请显式传入。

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

## 通过响应闪存数据 {#flashing-with-a-response}

响应可为同一会话的下一次请求暂存数据。在 `web` 组的路由中使用 `with(key, value)`。会话中间件发出响应时保存数据，下一次请求可从会话读取。同一个键重复写入时保留最后一个值。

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

未接入会话中间件的路由正常返回响应，并跳过闪存写入。无法序列化的值会记入日志并跳过。Inertia 将重定向替换为协议响应时继续携带响应闪存数据。

## JSON 业务响应 {#business-responses}

`ApiResult` 提供统一业务 JSON 格式，包含 `success`、`code`、`message`，按需附带 `data`、`meta` 和 `errors`。它是业务响应扩展；HTTP 状态码仍表示请求结果。

### 显式返回业务响应 {#business-response-configuration}

用 `Response::json(status, result)` 将 `ApiResult` 作为统一业务 JSON 返回。`ApiResult` 保存正文数据，HTTP 状态由 `Response::json` 接收。

默认异常处理器将 API 路由及配置的 API 前缀下的异常渲染为失败的 `ApiResult`。`API_PREFIX` 为空时，已匹配的 API 路由仍返回 JSON，包括使用会话的验证异常。验证异常还包含字段 `errors`。普通 API 资源使用 `ApiResult`，保留顶层的 `links`、`meta` 等元数据。JSON:API 资源沿用协议规定的文档格式。

- 在 API 路由中直接返回 `Model`、集合、`serde_json::Value` 或 `Vec`，仍按原生 JSON 结构输出。刚创建的模型仍返回 HTTP 201。
- 需要密码确认时，通用 `password.confirm` 中间件对 JSON 请求返回 HTTP 423，正文包含 `message` 字段。HTML 请求仍跳转到确认页。见[密码确认](../security/authentication.md#password-confirmation)。
- Horizon、Telescope 和 Pulse 的面板 API 保留现有响应字段、状态码和空正文行为。

相关机制见[API 资源](../eloquent/resources.md)和[异常处理](./errors.md)。

### 成功、失败与分页 {#business-response-examples}

在 `routes/api.rs` 注册时，下面的路径还会带上应用配置的 API 前缀，默认 `/api`。

除另有语言或原文消息说明外，下方默认消息示例的当前请求语言为 `en`；切换为 `zh-Hans` 或 `zh-Hant` 时，`Success` 对应 `成功`。函数可以直接用于路由，例如导入 `Route` 后调用 `Route::get("/example-user", user_response)?;`。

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

GET `/api/items` 返回 HTTP 200：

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

POST `/api/items` 返回 HTTP 201，正文为 `{"success":true,"code":"ok","message":"Created.","data":{"id":2}}`。

GET `/api/example-validation` 返回 HTTP 422：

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

`ApiResult::success` 搭配成功状态，`ApiResult::failure` 搭配错误状态。HTTP 状态都传给 `Response::json`。

`ApiResult::empty()`、`success(())` 和 `success(Value::Null)` 省略 `data`；空对象、空数组、`0`、`false` 和空字符串仍保留。HTTP 204、205、304 及信息状态码发送空正文。序列化错误交给[异常处理](./errors.md)。

#### 最简单的成功响应 {#business-response-success}

最简单的成功调用返回 HTTP **200**：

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

#### 空数据与无正文响应 {#business-response-empty}

下面三个函数都返回 HTTP **200**，但只有第一个省略 `data`：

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

`empty_response`、`empty_object_response`、`empty_array_response` 的完整 JSON 正文依次为：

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

需要 HTTP **204** 时，整个正文为空，而不是返回空的业务封装：

```rust
use openrust::http::Response;

fn no_content_response() -> Response {
    Response::no_content()
}
```

该响应状态为 `204 No Content`，**正文为零字节**，客户端不要将它解析为 JSON。

### 国际化消息 {#business-response-localization}

默认成功消息读取 `response.ok`，使用当前请求语言和既有回退机制。应用可在当前语言目录的 `response.json` 覆盖这些词条。请求语言的配置与选择见[本地化](../digging-deeper/localization.md)；无需在每个响应中解析请求头。

`with_message` 和 `failure` 的消息是原文，不自动翻译。需要翻译时使用 `with_message_key`，在最终序列化时解析。下面在应用默认语言目录的 `lang/zh-Hans/messages.json` 定义词条，并在当前语言为 `zh-Hans` 时返回：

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

英文词条放在 `lang/en/messages.json`：

```json
{
  "created": "Created :name."
}
```

上面的本地化示例返回 HTTP **200**。当前请求语言切换为 `en` 时，完整正文变为：

```json
{
  "success": true,
  "code": "ok",
  "message": "Created Notebook.",
  "data": 1
}
```

### 自定义字段 {#business-response-fields}

`with_field` 从响应根开始设置点路径，`without_field` 删除对应字段；支持嵌套对象和数组下标。`additional` 浅合并字面的顶级键，可传 JSON Map 或键值对数组。操作按调用顺序生效，后者覆盖前者。修改 JSON 字段时，HTTP 状态仍由 `Response::json` 指定。

缺失路径会自动建立，已有 null 可作为空占位；经过非 null 标量时返回序列化错误，不静默覆盖父数据。删除缺失路径不报错。沿用现有 `Arr` 规则：`*` 是字面键，连续数字下标保持数组，跨下标新增或删除中间元素会保留键并表现为 JSON 对象，不自动重排。含点号的字面键使用片段数组，例如 `["data", "user", "first.name"]`。字符串删除路径优先删除完整的顶级字面键，与 `Arr::forget` 相同。

字段操作在默认空值省略和消息翻译之后执行，因此可以显式加入 `data: null`、覆盖 `code` 或删除 `message`。应用应自行保持定制后公共协议的一致性。

下面的响应返回 HTTP 200：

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

下面的完整示例返回 HTTP **200**，同时展示顶级字段增加与删除、嵌套字段增加／修改／删除、数组元素修改与追加，以及含点号的字面键：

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

#### 数组删除与跳过下标 {#business-response-array-boundaries}

下面两个函数均返回 HTTP **200**。删除下标 `1`，或在缺少下标 `1` 时直接新增下标 `2`，都会保留原来的数字键。两者的完整响应相同：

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

如果公共协议要求 JSON 数组，请使用连续下标。删除不存在的路径不影响响应；如果 `data.user` 已是非 null 标量，再设置 `data.user.name` 会产生序列化错误，框架按服务异常处理，不会直接覆盖原标量。

### 应用信息接口 {#api-application-info}

根应用通过 `ApiController::index` 提供公开的 `GET /api`。名称和版本读取 `app.name`、`app.version`，可通过 `APP_NAME`、`APP_VERSION` 设置；地址遵循 `API_PREFIX`，例如 `api/admin` 对应 `/api/admin`。无需认证扩展或数据库。此端点将 `ApiResult` 交给 `Response::json`，`name` 和 `version` 位于 `data` 中。

`ApiResult` 的默认消息使用请求语言，英文为 `Success`，简体和繁体中文为 `成功`。框架随附现有 18 种默认语言的响应词条，`lang:publish` 会发布 `response.json` 供应用覆盖。自定义键缺失时遵循既有语言回退；翻译源格式错误时返回安全的服务异常，不把翻译诊断伪装成成功消息。

## 重定向响应

使用 `Redirect::to` 跳转到 URL，或用 `Redirect::route` 跳转到命名路由。`RedirectOptions` 默认使用 302，并支持响应头。`Redirect::guest` 将访问目标存入当前会话，`Redirect::intended` 读取并清除它。会话没有访问目标时使用回退地址。

用 `Redirect::action` 跳转到[已注册的控制器动作](./urls.md#urls-for-controller-actions)。

`Redirect::refresh` 重定向到不带查询串的当前路径。`Redirect::secure` 从应用路径生成 HTTPS 目标。`Redirect::away` 将显式 HTTP(S) URL 或相对引用写入 `Location`，调用时请传入可信目标。`Redirect::signed_route` 和 `Redirect::temporary_signed_route` 重定向到绝对签名 URL。`Redirect::back` 依次使用同源 Referer、上一会话 URL 和回退地址。`Redirect::get_intended_url` 读取当前预期地址，`Redirect::set_intended_url` 显式写入预期地址。两个方法都接收当前请求。

路由级重定向使用[路由注册方法](./routing.md#redirect-routes)。在处理器中返回重定向时使用 `Redirect`。

### 重定向到处理器 {#redirecting-to-routes}

在异步处理器中返回 `redirect!(handler, ...)` 或 `http::Redirect::route(handler, params)`，使用和 `route!` 相同的路由参数，默认返回 302。宏可从 `openrust::http` 或 Prelude 导入。使用 `with_header` 或 `with_headers` 设置并校验响应头，同名值以后一次设置为准。URL 无法生成或响应头无效时，由应用异常处理器渲染错误。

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

使用 `status(StatusCode)` 设置状态，也可用 `permanent()` 返回 301。在 Web 路由中，`with` 将可序列化为 JSON 的数据闪存到会话，供下一次请求读取。

### 重定向 URL 片段 {#redirect-url-fragments}

用 `with_fragment("details")` 替换当前片段，或用 `without_fragment()` 移除片段。两者都保留 URL 路径和查询参数，并同步更新 `Location` 响应头与 HTML 跳转链接。方法返回 `Result`，以便处理无效的重定向目标。

重定向 URL 会对片段中的空格和非 ASCII 字符进行百分号编码。`%20` 等已有编码会原样保留。

### 同源重定向 {#same-origin-redirects}

调用 `redirect.enforce_same_origin(request, "/fallback", true, true)`，将目标与当前请求比对。主机必须一致，两个布尔参数分别控制是否校验协议和端口。比较采用请求生效的实际来源，包含可信代理配置，并将显式默认端口和省略端口视为相同。相对目标没有主机，因此会使用回退地址。请传入受信任的回退地址，例如固定的应用路径。

### 重定向时闪存会话数据 {#redirecting-with-flashed-session-data}

在启用会话的 Web 路由中，使用 `with` 闪存值，`with_input` 保留输入，`with_errors` 附加命名的 `MessageBag`。Rust 方法显式接收当前请求的可变引用。处理器可直接返回 `RedirectResponse`。状态码、响应头和会话更新沿用正常的 HTTP 响应流程。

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

向 `with_input` 传入 `None` 时，读取请求的表单或 JSON 字段和查询参数。上传文件会被排除。使用 `only_input` 或 `except_input` 按点路径筛选字段。下一次请求可用 `request.old(Some("name"))` 读取旧输入，并从会话读取闪存值。

## 其他响应类型 {#other-response-types}

### 返回上一页或登录前目标 {#back-and-intended-redirects}

用 `Redirect::back()` 返回上一页，可同时闪存状态消息。目标依次取同源 Referer、会话记录的上一页和应用根地址。`status` 接收 `303` 等数字或 `StatusCode`。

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

登录后可用 `Redirect::intended(handler, parameters)` 返回原目标，该地址只会被读取一次。没有已记录的地址时，用传入的处理器及参数生成目标。

### 视图响应 {#view-responses}

用 `Response::view` 渲染已准备好的视图，并指定状态码和响应头。可以传入 `view("name", ())`，也可以用 `View::first` 门面选择第一个可用模板。渲染保留当前请求的上下文。

### JSON 响应 {#json-responses}

用 `Response::json(StatusCode::CREATED, data)?` 指定状态码，并序列化实现了 `serde::Serialize` 的值。响应设置 `Content-Type: application/json`。用 `header` 或 `with_headers` 附加响应头。路由直接返回 JSON 值时使用 HTTP 200。

### JSONP 响应 {#jsonp-responses}

用 `Response::jsonp(status, Some(callback), data)` 将 JSON 数据传给 JavaScript 回调。回调名支持点分名称和方括号字面量键。无效回调名返回 HTTP 400。传入 `None` 返回普通 JSON 响应。

### Markdown 响应 {#markdown-responses}

用 `Response::markdown(status, content)` 发送 Markdown 源文本，媒体类型为 `text/markdown; charset=utf-8`。由客户端决定如何渲染。

### 空响应 {#empty-responses}

用 `Response::no_content()` 返回无正文的 HTTP 204。用 `Response::empty(status)` 指定其他状态码，用 `with_headers` 附加响应头。

### 文件下载 {#file-downloads}

用 `Response::download(path, name, headers, "attachment").await` 下载本地文件。传入 `Some(name)` 指定下载名，传入 `None` 沿用原文件名。使用 `"inline"` 可指定内联处置。

### 文件响应 {#file-responses}

用 `Response::file(path, headers).await` 返回本地文件、媒体类型和长度。两种方法都将应用选定的普通文件按块发送，默认采用公开缓存策略。

HTTP Kernel 在响应中间件后处理单个字节区间。`If-Range` 可匹配强 ETag 或文件的 `Last-Modified`。HEAD 返回完整文件的元数据，正文为空。需要缓存重新验证和 `304 Not Modified` 时，为路由配置 `cache.headers`。格式无效或含多个区间的请求返回完整文件。

### 类型化文件响应 {#typed-file-responses}

用 `File::new` 在浏览器中展示文件，用 `File::download` 发送附件。相对路径从应用根目录解析，应由应用选择路径或从可信记录获取。文件缺失或目标为目录时返回 404。文件响应支持基于修改时间的条件请求和单个字节范围。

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

用 `name` 设置浏览器显示的文件名，用 `content_type` 覆盖推断的媒体类型。通过 `with_header` 或 `with_headers` 配置缓存策略。

#### 复用文件响应设置 {#reusing-file-response-settings}

可克隆 `File`，在保留路径和响应头的同时为下载设置不同的文件名。每次响应在发送时打开文件。

```rust
use openrust::http::File;

fn report_downloads() -> (File, File) {
    let report = File::download("storage/reports/quarterly.txt")
        .with_header("cache-control", "private, no-store");

    (report.clone().name("Summary.txt"), report.name("Quarterly Report.txt"))
}
```

#### 组合文件响应 {#composing-file-response}

可将文件交给 `Response::new`，在请求打开文件前配置响应。条件请求和范围请求仍会生效。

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

### 下载后删除临时文件 {#delete-after-send}

为单次响应专门生成的文件可使用 `delete_after_send()`。GET 成功后删除文件，客户端中途断开时在响应正文释放后删除。HEAD、条件请求的 304 和 HTTP 错误保留文件。每次导出应使用独立且由应用控制的路径。

```rust
use openrust::http::File;

async fn deliver_export() -> File {
    File::download("storage/exports/export-a.txt")
        .name("Report.txt")
        .with_header("cache-control", "private, no-store")
        .delete_after_send()
}
```

## 流式响应 {#streamed-responses}

使用 `Response::stream` 发送原始数据块时，响应会带上 `X-Accel-Buffering: no`。

### 返回 Streamed 响应 {#typed-streamed-response}

已有不会失败的分块流时使用 `Streamed::new`。异步生产者使用 `Streamed::channel`，通过 `sender.send` 等待可用的通道容量。响应正文被丢弃时，包括客户端断开，框架会在当前等待点取消生产者。持有发送端的独立任务可以等待 `sender.closed()`，然后异步清理资源。向已关闭的响应发送数据会返回 `ClientGone`。其他生产者错误会被报告并终止响应。默认媒体类型为 `text/plain; charset=utf-8`。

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

流式回调和通道生产者可以解析处理器使用的同一个请求级服务。 通道生产者在创建响应时活跃的 tracing span 中运行。响应正文及其生产者结束后，框架释放这些服务。客户端断开后，通道发送返回 `ClientGone`。如果生产者需要请求正文或会话修改结果，请先在处理器中取出相应数据。

### 在浏览器中消费流式响应 {#consuming-streamed-responses}

使用 Fetch 的正文读取器可以逐块读取内容。对于流式 JSON 文档，可累积文本，在流结束后解析。

SSE 可以用 `EventSource` 按事件名监听，收到默认结束标记后关闭连接。

```javascript
const source = new EventSource('/events');
source.addEventListener('snapshot', (event) => {
    renderSnapshot(JSON.parse(event.data));
});
source.addEventListener('update', (event) => {
    if (event.data === '</stream>') source.close();
});
```

### 流式 JSON 响应 {#streamed-json-responses}

通过 `Response::stream_json` 和 `StreamedJson::object` 将数据行流放进 JSON 对象。`StreamedJson::items` 在每行到达时序列化。固定值使用 `StreamedJson::value`，嵌套数组使用 `StreamedJson::array`。使用 `StreamedJson::entries` 可将键值对逐项写入 JSON 对象。

流式 JSON 与 JSON 事件载荷沿用 默认字符串转义。SSE JSON 保留无需转义的非 ASCII 文本。

```rust
use futures_util::stream;
use openrust::http::{HttpError, Response, StatusCode, StreamedJson};

let users = stream::iter([Ok::<_, HttpError>(1), Ok(2)]);
let data = StreamedJson::object([("users", StreamedJson::items(users))]);
let response = Response::stream_json(StatusCode::OK, data);
```

#### 返回 JsonStream {#typed-json-stream}

返回 `JsonStream::new(items)` 可逐项编码 JSON 数组，无需先收集数据。数据源可能失败时使用 `JsonStream::try_new`。通过 `key` 把数组放入 JSON 对象的指定字段。字符串使用 Serde 的标准 UTF-8 JSON 编码。源数据或序列化发生错误时，框架会报告错误并中止传输，未完成的 JSON 不会被补齐。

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

### 服务端发送事件（SSE） {#event-streams}

`Response::event_stream` 发送 `text/event-stream` 并关闭缓存和代理缓冲。`StreamedEvent::message` 使用 `update` 事件。命名文本事件使用 `StreamedEvent::new`，JSON 数据使用 `StreamedEvent::json`。默认结束事件携带 `</stream>`。`Response::event_stream_with_end` 接收自定义结束事件，传入 `None` 可省略结束事件。

响应头发出后，JSON 或下载数据源失败会以传输错误结束正文。应用中的 SSE 数据源失败时，会交给当前应用的异常处理器报告，连接关闭且不发送结束事件。

#### 返回 EventStream {#typed-event-stream}

已有事件源时使用 `EventStream::new`，异步生产者使用 `EventStream::channel`。用 `Event::new` 设置浏览器监听的事件名称，用 `id` 设置重连时通过 `Last-Event-ID` 回传的标识。正常结束时默认发送数据为 `</stream>` 的 `update` 事件。可用 `end_with` 替换结束事件，或用 `without_end_event` 省略。没有事件时默认每 15 秒发送保活注释。导入 `openrust::time::ToSpan` 后可用 `keep_alive(30.seconds())` 设置其他间隔。日历区间按应用时钟计算。

事件流停止读取通道时，框架会取消通道生产者。持有发送端的独立任务可以等待 `sender.closed()`，然后异步清理资源。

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

可以将视图作为事件数据，发送事件时才渲染。渲染遵循视图片段和 HTML 转义规则。渲染失败时框架报告异常、跳过该事件，并继续发送后续事件。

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

### 流式下载 {#streamed-downloads}

`Response::stream_download` 按块发送下载内容。提供文件名时，框架按指定的处置方式生成 `Content-Disposition`，并按需附加 UTF-8 文件名。文件名为 `None` 时，由调用者提供的响应头决定处置方式。

### 下载动态生成的内容 {#downloads-of-generated-content}

用 `Download::new(name, body)` 返回已生成的内容，例如 CSV。媒体类型由文件名推断，也可通过 `content_type` 覆盖。不会失败的分块使用 `Download::stream`，可能失败的流使用 `Download::try_stream`。遇到第一个源错误时，应用报告该错误并中止下载。

原生 `Download`、`File` 和存储文件响应在 `Content-Disposition` 中为 ASCII `filename` 加上双引号。如果回退名与原名不同，`filename*` 会保留经过百分号编码的 UTF-8 原名。例如 `Résumé.csv` 对应 `filename="Resume.csv"; filename*=UTF-8''R%C3%A9sum%C3%A9.csv`。读取时优先使用 `filename*`。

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

可通过 `openrust::stream` 构建异步流，也可使用任何现有的 `Stream` 实现。

## 响应宏 {#response-macros}

在 Service Provider 的 `boot` 中注册异步响应宏。宏接收 JSON 值参数并返回 HTTP 响应。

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

在路由或控制器中按名称调用。

```rust
Response::call("caps", vec!["hello".into()]).await
```

`has_macro` 检查当前工厂。`mixin` 接收显式列出的 `ResponseMacro` 和替换开关。`flush_macros` 清空当前应用的注册表。每个应用使用自己的响应工厂。

## 响应门面 {#response-facade}

在应用作用域中导入 `support::facades::Response`。它委托给同一应用的 `http::ResponseFactory`，也可以通过容器的 `response` 名称解析该工厂。响应值类型仍是 `http::Response`。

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

`make` 接受可转换为响应的字符串或结构化数据；`no_content`、`json`、`jsonp`、`markdown` 接受显式状态和响应头。`stream` 使用 Rust 异步流，`stream_json` 使用 `StreamedJson`，`event_stream` 默认追加 `</stream>`；用 `event_stream_with_end(..., None)` 关闭结束事件。文件与流式下载使用 `file`、`download` 和 `stream_download`。

`view` 渲染当前请求上的视图，`view_first` 选择第一个存在的视图。持有 `&mut Request` 的处理器用 `view_for_request`，或先用 `request.with_container(async { ... }).await` 借出请求。`redirect_to`、`redirect_to_route` 和 `redirect_to_action` 复用应用路由与 URL 生成器；`redirect_guest` 和 `redirect_to_intended` 修改当前请求的 Session。
