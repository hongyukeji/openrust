# HTTP Responses

## Creating Responses

Use `Response::json` for a JSON payload and an explicit status. Use `header` or `with_headers` with typed HTTP header values. Use `Response::stream` to send chunks from a Rust stream.

See the [controller example](./controllers.md) for input handling and a JSON response.

### Strings and JSON {#strings-and-arrays}

Strings return plain text. Use `Html::raw` or a view for trusted HTML.

```rust
use openrust::{http::Json, support::facades::Route};

Route::get("/greeting", || "Hello")?;
Route::get("/numbers", || Json([1, 2, 3]))?;
Route::get("/bytes", || vec![0_u8, 255])?;
```

Wrap arrays and vectors in `Json` to send structured data. Returning a byte vector or byte array directly sends binary data with `application/octet-stream`.

### HTML responses and fragments {#html-responses-and-fragments}

Return `Html::raw` to send trusted markup as `text/html`. Use `View::with_html` to insert trusted markup into a template. Ordinary view data, including `Html` passed to `with`, is escaped by Blade’s <code v-pre>{{ $value }}</code> syntax.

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

### Created, No Content, and Status Codes {#created-and-no-content}

Return `Created(value)` for JSON with HTTP 201. The value implements `Serialize`. Return `NoContent` for HTTP 204 with an empty body. To set the status on another handler result, return `(StatusCode, value)`. The value uses its usual response conversion.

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

Use `response.with_status(503)` or pass a `StatusCode` to change a prepared response while preserving its headers and content. The HTTP kernel still suppresses the body for HEAD, informational statuses, 204 and 304.

### Native HTTP Responses {#native-http-responses}

Route closures and controller actions can return an `http::Response<Body>`. The router adapts it to the framework response and sends it through the same middleware and HTTP response preparation. This also applies to asynchronous handlers and validated FormRequest actions.

Add `http = "1.0"` to the application dependencies to use the native response type directly.

```rust
Route::get("/native", || {
    http::Response::new(openrust::http::Body::from("native"))
})?;
```

Use `Response::from(native)` to open a native response in framework code and `into()` to move it back. Conversion preserves status, repeated headers, protocol version, extensions and the current body stream. The HTTP kernel applies HEAD and bodyless status rules when serving the response.

Use `Response::from_http(native)` and `response.into_http()` to move between native and framework responses. The existing `From` and `Into` conversions also work.

### Request-aware Responses {#responsable}

Implement `openrust::contracts::support::Responsable` when a returned object needs the current request to build its response. The router calls `to_response` after the action runs, so it can read route parameters and input. Its result goes through the regular middleware and HTTP response preparation.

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

A closure can return the object directly. A controller or validated FormRequest action can return it inside its `Result`. Return an `HttpError` from `to_response` to use the application exception renderer.

### Returning a prepared response early {#prepared-response-exceptions}

Return `Err(response.throw_response())` from a fallible handler or middleware to exit with a prepared `Response` or `RedirectResponse`. The HTTP exception handler sends that response through its `respond` callback. A custom renderer for `HttpResponseException` may override it or consume the original response once with `take_response()`. Prepared responses are skipped by default when reporting exceptions.

Use `abort_response(response)` when you already have a framework or native response. For a request-aware object, use `Err(abort_responsable(value, request).await)`. If `to_response` fails, the original error reaches the exception handler. Use `abort(status, message, headers)` for a status-based error.

Use `with_exception(error)` to attach diagnostics that application code can inspect through `response.exception()`. Attaching an exception only stores response metadata.

### Attaching Headers to Responses {#attaching-headers-to-responses}

Use `without_header` with one typed header name or `without_headers` with a collection of names. Both methods return the response for chaining.

#### Headers and Status on Handler Results {#response-output-headers}

Import `IntoResponse` to set headers or a status directly on a handler value such as a string, `Json<T>` or `Created<T>`. Both single headers and an iterable of pairs accept header names and values convertible to HTTP headers. A new value replaces an earlier value of the same name. You can also pass an existing `HeaderMap` and retain repeated values in that map.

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

Invalid header names and values, and errors converting the handler value, go through the application exception renderer.

#### Custom Response Types {#custom-response-types}

Implement `IntoResponse` when several handlers need to return the same status, headers, and body. A handler can return the type directly.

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

A handler that borrows `&mut Request` can also return a custom value in `HttpFuture<'_, Result<T, HttpError>>`. Returning `Err` uses the application exception renderer.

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

#### Constructing Responses {#response-construction}

Use `Response::new` to turn any `IntoResponse` value into a response. Wrap a status and a body in a tuple to set the status while converting.

```rust
use openrust::http::{Body, Json, Response, StatusCode};

async fn report_status() -> Response {
    Response::new((StatusCode::ACCEPTED, Json(["queued"])))
}

async fn report_text() -> Response {
    Response::new((StatusCode::OK, Body::from("ready")))
}
```

Put a status, headers, or other Axum response parts before the response value. Parts apply in Axum’s order, and the last element can be any framework response.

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

#### Status and Headers on Views {#view-response-status-and-headers}

Set the HTTP status and headers directly on a `View` and return it from the handler. The methods keep the `View` type, so it can still receive data and render fragments. A header replaces the current value with the same name, including the default HTML content type. An invalid header fails through the application's exception renderer.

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

#### Composing a View Response {#composing-view-response}

Pass a view to `Response::new` to compose it with a status and headers. In an HTTP handler, the framework renders it with the current request so the template can use request data and authorization checks.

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

#### Cache Control Middleware {#cache-control-middleware}

Use `CacheHeaders` to configure the cache policy with native time spans. Ages are rounded down to whole seconds. The handler's existing `Cache-Control` takes precedence. `etag()` provides conditional responses for buffered 200 responses up to 1 MiB using the first 128 bits of SHA-256.

For Inertia responses, the ETag is computed after rendering the page. Use `private()` for routes with a user session. A changed page payload receives a new ETag.

```rust
use openrust::{http::middleware::CacheHeaders, time::ToSpan};

route.middleware(CacheHeaders::new().public().max_age(5.minutes()).etag());
```

`max_age` and `s_maxage` accept `ZonedDateTimeArithmetic`. Calendar spans are evaluated from the current UTC time when configuring the middleware. Negative ages become zero. Conditional responses use the `If-None-Match` headers received by the middleware, including when Inertia renders the page later.

Apply `cache.headers` to the routes that need a cache policy. Separate directives with semicolons and write option names in `snake_case`. The middleware applies to successful GET and HEAD responses. With `etag`, it reuses an existing validator or hashes the available response body with XXH3-128, the same digest the framework uses for `xxh128`. Use `etag=value` to provide a validator for a stream without buffering it.

```rust
Route::get_with("/cacheable", cache_response, |route| {
    route.middleware_name("cache.headers:public;max_age=2628000;etag");
    Ok(())
})?;
```

Set `last_modified` to a Unix timestamp or a date expression. A matching `If-None-Match` or `If-Modified-Since` can return `304 Not Modified` with an empty body. When both request validators and an ETag are available, the ETag comparison takes precedence.

## Attaching Cookies to Responses

In a middleware stack containing `AddQueuedCookiesToResponse`, use `Cookie::queue` to attach a cookie after the handler returns. For direct attachment, use `response.cookie(&cookie, request)?`. Place `EncryptCookies` before the queue middleware so it protects both directly attached and queued cookies. The factory inherits path, domain, secure and SameSite defaults from the session configuration. A lifetime of zero creates a browser-session cookie.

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

### Setting and expiring response cookies {#expiring-cookies-early}

Use `with_cookie` and `without_cookie` on responses, views, files, and typed redirects. A cookie replaces another with the same name, path, and domain. An empty value is a valid cookie. To delete one, use `without_cookie` and specify its original path and domain if they differ from the application defaults.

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

## Flashing Data With a Response {#flashing-with-a-response}

A response can flash a value for the next request in the same session. Use `with(key, value)` on a route in the `web` group. The middleware saves the values when the response leaves. Read them on the following request through the session. If you attach the same key twice, the last value is saved.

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

Routes without session middleware return the response and skip the flash write. A value that cannot be serialized is logged and skipped. Inertia preserves response flash data if it replaces a redirect with a protocol response.

## JSON business responses {#business-responses}

`ApiResult` provides a business JSON envelope with `success`, `code` and `message`, plus optional `data`, `meta` and `errors`. It is a business response extension; HTTP status codes still describe the request outcome.

### Return a business response explicitly {#business-response-configuration}

Pass an `ApiResult` to `Response::json(status, result)` to return the business format. `ApiResult` carries the JSON data and `Response::json` takes the HTTP status.

The default exception handler renders exceptions on API routes and under the configured API prefix as failed `ApiResult` bodies. A matched API route still returns JSON when `API_PREFIX` is empty, including session-backed validation failures, which include field `errors`. Ordinary API resources use `ApiResult` and retain top-level `links`, `meta` and other resource metadata. JSON:API resources retain their protocol document format.

- Direct returns of a `Model`, collection, `serde_json::Value` or `Vec` keep their native JSON shape on API routes. A newly created model still returns HTTP 201.
- The standard `password.confirm` middleware returns HTTP 423 with a `message` field for JSON requests that require confirmation. HTML requests still redirect to the confirmation page. See [Password confirmation](../security/authentication.md#password-confirmation).
- The Horizon, Telescope and Pulse dashboard APIs keep their existing response fields, status codes and empty responses.

See [API Resources](../eloquent/resources.md) and [error handling](./errors.md).

### Success, failure and pagination {#business-response-examples}

When registered in `routes/api.rs`, these routes also receive the configured API prefix, which defaults to `/api`.

Unless a different locale or literal message is shown, the following default-message examples use the current request locale `en`; `zh-Hans` and `zh-Hant` return `成功` instead of `Success`. The functions can be returned directly from route handlers, for example `Route::get("/example-user", user_response)?;` after importing `Route`.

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

GET `/api/items` returns HTTP 200:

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

POST `/api/items` returns HTTP 201 with `{"success":true,"code":"ok","message":"Created.","data":{"id":2}}`.

GET `/api/example-validation` returns HTTP 422:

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

Use a successful HTTP status with `ApiResult::success` and an error status with `ApiResult::failure`. Both statuses are passed to `Response::json`.

`ApiResult::empty()`, `success(())` and `success(Value::Null)` omit `data`; empty objects, arrays, `0`, `false` and empty strings remain present. HTTP 204, 205, 304 and informational responses have no body. Serialization failures use [error handling](./errors.md).

#### A basic success response {#business-response-success}

The smallest success response returns HTTP **200**:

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

#### Empty payloads and no-content responses {#business-response-empty}

These three functions return HTTP **200**, but only the first omits `data`:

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

The complete JSON bodies for `empty_response`, `empty_object_response` and `empty_array_response`, respectively:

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

For HTTP **204**, return no body at all, rather than an empty envelope:

```rust
use openrust::http::Response;

fn no_content_response() -> Response {
    Response::no_content()
}
```

The response has status `204 No Content` and **zero body bytes**. Do not try to parse its body as JSON.

### Localized messages {#business-response-localization}

The default success message uses `response.ok`, resolved using the current request locale and existing fallback rules. Override these entries in `response.json` in the application's language directory. See [localization](../digging-deeper/localization.md) for locale configuration and selection; response handlers need not parse language headers themselves.

Messages passed to `with_message` or `failure` are literal. Use `with_message_key` to translate at final serialization. For example, define this entry in `lang/zh-Hans/messages.json` under the default application language directory and return the response while the current locale is `zh-Hans`:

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

For English, add `lang/en/messages.json`:

```json
{
  "created": "Created :name."
}
```

The localized example above returns HTTP **200**. With the current request locale set to `en`, its complete body becomes:

```json
{
  "success": true,
  "code": "ok",
  "message": "Created Notebook.",
  "data": 1
}
```

### Custom fields {#business-response-fields}

`with_field` sets a dot path from the response root; `without_field` removes one. Both support nested objects and array indexes. `additional` shallow-merges literal top-level keys and accepts a JSON map or key/value pairs. Operations execute in call order; later operations win. Updating JSON fields leaves the HTTP status chosen by `Response::json` intact.

Missing paths are created, including null placeholders. Traversing an existing non-null scalar returns a serialization error instead of replacing its parent. Removing a missing path is harmless. Paths use the existing `Arr` rules: `*` is literal, contiguous array indexes remain an array, and a gap or deletion from the middle preserves keys as a JSON object. Indexes are not silently renumbered. To access a literal key containing a dot, pass segments such as `["data", "user", "first.name"]`. For string removal paths, an existing complete top-level literal key takes precedence, as with `Arr::forget`.

Edits run after default null omission and message translation, so an explicit edit can add `data: null`, replace `code`, or remove `message`. The application owns any deliberate changes to its public response contract.

This response returns HTTP 200:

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

The following complete response returns HTTP **200** and demonstrates top-level additions/removal, nested additions/replacement/removal, an array update/append, and a literal dotted key:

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

#### Removing array elements and sparse indexes {#business-response-array-boundaries}

Both functions below return HTTP **200**. Deleting index `1` or inserting index `2` while index `1` is absent preserves numeric keys. In both cases the complete response is:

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

Use contiguous indexes when the public contract requires a JSON array. Removing a missing path does nothing. A path such as `data.user.name` fails serialization if `data.user` is a non-null scalar; the framework handles that failure as a server error rather than replacing the scalar.

### Application information {#api-application-info}

The root application exposes public `GET /api` through `ApiController::index`. It reads `app.name` and `app.version`, so `APP_NAME` and `APP_VERSION` control the returned values. The URL follows `API_PREFIX`; for example `api/admin` exposes `/api/admin`. No authentication package or database is required. This endpoint passes an `ApiResult` to `Response::json`, with `name` and `version` in `data`.

The default `ApiResult` message comes from the request locale (`Success` for English, `成功` for Simplified and Traditional Chinese). The framework bundles response messages for its 18 default locales; `lang:publish` publishes `response.json` for application overrides. Missing custom keys follow the configured translation fallback. A malformed translation source produces a safe server error, rather than a successful response containing a translation diagnostic.

## Redirect responses

Use `Redirect::to` for a URL or `Redirect::route` for a named route. `RedirectOptions` defaults to 302 and accepts response headers. `Redirect::guest` stores the intended URL in the request session, and `Redirect::intended` consumes it and uses a fallback when the session has no intended URL.

Use `Redirect::action` for a [registered controller action](./urls.md#urls-for-controller-actions).

Use `Redirect::refresh` to redirect to the current path without its query, and `Redirect::secure` to generate an HTTPS destination from an application path. `Redirect::away` writes an explicit HTTP(S) URL or relative reference to `Location`. Supply a trusted destination. Use `Redirect::signed_route` and `Redirect::temporary_signed_route` to issue a redirect to an absolute signed URL. `Redirect::back` prefers a same-origin Referer, then the previous session URL, then the supplied fallback. `Redirect::get_intended_url` reads the current intended URL and `Redirect::set_intended_url` sets it explicitly. Both take the current request.

For route-level redirects, use the [router registration methods](./routing.md#redirect-routes). To return a redirect from a handler, use `Redirect`.

### Redirecting to a handler {#redirecting-to-routes}

Return `redirect!(handler, ...)` or `http::Redirect::route(handler, params)` from an async handler. Import the macro from `openrust::http` or the prelude. It uses the same route parameters as `route!` and sends 302 by default. Use `with_header` or `with_headers` to set response headers. Header names and values are validated, and the last value wins when a name appears more than once. If the URL or a header is invalid, the application's exception handler renders the error.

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

Set a different status with `status(StatusCode)`, or use `permanent()` for 301. In Web routes, `with` flashes JSON-serializable data to the session for the next request.

### Redirect URL fragments {#redirect-url-fragments}

Call `with_fragment("details")` to replace the current fragment, or `without_fragment()` to remove it. Both keep the URL path and query, and update the `Location` header and the HTML fallback together. Each returns a `Result` so an invalid redirect target can be handled.

Spaces and non-ASCII characters in fragments are percent-encoded in the redirect URL. Existing escapes such as `%20` are preserved.

### Same-origin redirects {#same-origin-redirects}

Call `redirect.enforce_same_origin(request, "/fallback", true, true)` to compare the target with the current request. The host must match. The two flags also require the scheme and port to match, respectively. The comparison uses the effective request origin, including trusted proxy settings, and treats an explicit default port like an omitted one. A relative target has no host, so it selects the fallback. Supply a trusted fallback such as a fixed application path.

### Redirecting with flashed session data {#redirecting-with-flashed-session-data}

In a web route with a session, chain `with` to flash a value, `with_input` to retain input, and `with_errors` to attach a named `MessageBag`. The Rust methods take the current mutable request. Return the `RedirectResponse` directly from the handler. Its status, headers and session updates flow through the usual HTTP response handling.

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

Pass `None` to `with_input` to read form or JSON fields and query parameters from the request. Uploaded files are excluded. Use `only_input` or `except_input` to select fields by dot path. The next request can read old input with `request.old(Some("name"))` and flashed values from the session.

## Other Response Types {#other-response-types}

### Returning to the Previous or Intended Page {#back-and-intended-redirects}

Use `Redirect::back()` to return to the previous page and optionally flash a status message. It chooses a same-origin referrer, then the session's previous URL, then the application root. Pass a number such as `303` or a `StatusCode` to `status`.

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

Use `Redirect::intended(handler, parameters)` after signing in. It consumes the remembered URL once. If it is absent, the supplied handler and parameters determine the destination.

### View Responses {#view-responses}

Use `Response::view` to render a prepared view with a status and headers. Pass a view from `view("name", ())` or select the first available template with the `View::first` facade. Rendering preserves the current request context.

### JSON Responses {#json-responses}

Use `Response::json(StatusCode::CREATED, data)?` to select a status and serialize a value implementing `serde::Serialize`. It sets `Content-Type: application/json`. Use `header` or `with_headers` to attach response headers. Returning a JSON value directly from the route uses HTTP 200.

### JSONP Responses {#jsonp-responses}

Use `Response::jsonp(status, Some(callback), data)` to send a JavaScript callback with JSON data. A callback may use dotted names and literal bracket keys. Invalid callback names produce HTTP 400. Passing `None` returns an ordinary JSON response.

### Markdown Responses {#markdown-responses}

Use `Response::markdown(status, content)` to send Markdown source with `text/markdown; charset=utf-8`. Clients decide how to render it.

### Empty Responses {#empty-responses}

Use `Response::no_content()` for an empty HTTP 204 response. Use `Response::empty(status)` to select another status and `with_headers` to attach headers.

### File Downloads {#file-downloads}

Use `Response::download(path, name, headers, "attachment").await` to send a local file as a download. Pass `Some(name)` to change the download name or `None` to use the file's name. Use `"inline"` to set an inline disposition.

### File Responses {#file-responses}

Use `Response::file(path, headers).await` to serve a local file with its content type and length. Both methods stream a regular file selected by the application and set a public cache policy by default.

The HTTP kernel prepares a single byte range after response middleware. A matching `If-Range` can use a strong ETag or the file's `Last-Modified` header. HEAD sends the full file's metadata without a body. Apply `cache.headers` when a route needs cache revalidation and `304 Not Modified` responses. Malformed and multi-range requests receive the full file.

### Typed File Responses {#typed-file-responses}

Use `File::new` to show a file in the browser and `File::download` to send it as an attachment. Relative paths start at the application base path. Use a path chosen by the application or resolved from a trusted record. A missing file or a directory returns 404. These responses support conditional requests using the file's modification time and a single byte range.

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

Use `name` to set the displayed filename and `content_type` to override the inferred media type. Use `with_header` or `with_headers` to choose the cache policy.

#### Reusing file response settings {#reusing-file-response-settings}

Clone a `File` to reuse its path and response headers with a different filename. Both responses open the file when they are served.

```rust
use openrust::http::File;

fn report_downloads() -> (File, File) {
    let report = File::download("storage/reports/quarterly.txt")
        .with_header("cache-control", "private, no-store");

    (report.clone().name("Summary.txt"), report.name("Quarterly Report.txt"))
}
```

#### Composing a File Response {#composing-file-response}

You can pass a file to `Response::new` to set response options before the request opens it. Conditional and range requests still apply.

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

### Removing a Temporary File After Download {#delete-after-send}

Use `delete_after_send()` for a file created exclusively for one response. A successful GET deletes it after sending the body. If the client disconnects mid-transfer, the file is removed after the body is dropped. HEAD, conditional 304 responses and HTTP errors keep the file. Use a unique, application-controlled path for each export.

```rust
use openrust::http::File;

async fn deliver_export() -> File {
    File::download("storage/exports/export-a.txt")
        .name("Report.txt")
        .with_header("cache-control", "private, no-store")
        .delete_after_send()
}
```

## Streamed Responses {#streamed-responses}

For a stream of raw chunks, `Response::stream` sends `X-Accel-Buffering: no`.

### Returning a Streamed response {#typed-streamed-response}

Use `Streamed::new` for an infallible stream of chunks. Use `Streamed::channel` for an async producer, with `sender.send` to wait for room in the channel. When the response body is dropped, including on client disconnect, the framework cancels the producer at its current await point. An independent task that owns a sender can await `sender.closed()` and then clean up asynchronously. Sending to a closed response returns `ClientGone`. Other producer failures are reported and end the response. The default content type is `text/plain; charset=utf-8`.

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

Stream callbacks and channel producers can resolve the same request-scoped services as the handler. Channel producers run in the tracing span active when the response is created. The framework releases those services after the response body and its producer finish. If the client disconnects, a channel send returns `ClientGone`. Use values extracted in the handler when the producer needs the request body or needs to change the session.

### Consuming Streamed Responses {#consuming-streamed-responses}

Use the Fetch body reader to read chunks as they arrive. For a streamed JSON document, accumulate the text and parse it when the stream completes.

Use `EventSource` for SSE. Listen for the event name and close the connection on the default end marker.

```javascript
const source = new EventSource('/events');
source.addEventListener('snapshot', (event) => {
    renderSnapshot(JSON.parse(event.data));
});
source.addEventListener('update', (event) => {
    if (event.data === '</stream>') source.close();
});
```

### Streamed JSON Responses {#streamed-json-responses}

Use `Response::stream_json` with `StreamedJson::object` to wrap a stream of rows in a JSON object. `StreamedJson::items` serializes each row as it arrives. Use `StreamedJson::value` for fixed values and `StreamedJson::array` for nested arrays. Use `StreamedJson::entries` to stream key-value pairs into a JSON object.

Streamed JSON and JSON event payloads use default string escaping. SSE JSON preserves non-ASCII text apart from characters that require escaping.

```rust
use futures_util::stream;
use openrust::http::{HttpError, Response, StatusCode, StreamedJson};

let users = stream::iter([Ok::<_, HttpError>(1), Ok(2)]);
let data = StreamedJson::object([("users", StreamedJson::items(users))]);
let response = Response::stream_json(StatusCode::OK, data);
```

#### Returning a JsonStream {#typed-json-stream}

Return `JsonStream::new(items)` to serialize items as a JSON array without collecting them. Use `JsonStream::try_new` for a source that can fail. Chain `key` to place the array under a field in a JSON object. String values use Serde’s standard UTF-8 JSON encoding. A source or serialization error is reported and the transport ends before the incomplete JSON value is closed.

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

### Event Streams (SSE) {#event-streams}

`Response::event_stream` sends `text/event-stream` and disables cache and proxy buffering. `StreamedEvent::message` uses the `update` event. Use `StreamedEvent::new` for named text events and `StreamedEvent::json` for JSON payloads. The default last event carries `</stream>`. Use `Response::event_stream_with_end` to supply a final event or pass `None` to omit it.

Once the headers have been sent, a JSON or download source failure ends the body with a transport error. An SSE source failure in the application is reported through its exception handler. The SSE connection closes without a final event.

#### Returning an EventStream {#typed-event-stream}

Use `EventStream::new` for an event source and `EventStream::channel` for an async producer. Browsers receive a custom event name through `Event::new`. Add an ID with `id` so clients can send it back in `Last-Event-ID`. A normal stream ends with an `update` event carrying `</stream>`. Use `end_with` for a different final event or `without_end_event` to omit it. Quiet streams send a keep-alive comment every 15 seconds by default. Import `openrust::time::ToSpan` and use `keep_alive(30.seconds())` to set another interval. Calendar intervals are calculated using the application clock.

The channel producer is cancelled when the event stream stops reading its channel. A sender owned by an independent task can await `sender.closed()` and then clean up asynchronously.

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

Pass a view as an event payload to render it when the event is sent. View fragments and normal HTML escaping apply. A render failure is reported and that event is skipped. The remaining events continue.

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

### Streamed Downloads {#streamed-downloads}

`Response::stream_download` sends byte chunks as a download. With a filename, it builds `Content-Disposition` using the requested disposition and adds a UTF-8 filename when needed. With `None`, the supplied headers determine the disposition.

### Downloads of Generated Content {#downloads-of-generated-content}

Return `Download::new(name, body)` for generated contents such as a CSV. The filename supplies the media type unless you override it with `content_type`. Use `Download::stream` for infallible chunks and `Download::try_stream` for a stream that may fail. The application reports the first source error and ends the download with a transport error.

Native `Download`, `File` and storage file responses quote the ASCII `filename` in `Content-Disposition`. When the fallback differs from the original, `filename*` carries the percent-encoded UTF-8 name. For example, `Résumé.csv` produces `filename="Resume.csv"; filename*=UTF-8''R%C3%A9sum%C3%A9.csv`. Prefer `filename*` when reading the name.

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

Use the `openrust::stream` helpers to build an async stream or use an existing implementation of `Stream`.

## Response Macros {#response-macros}

Register an asynchronous response macro from a service provider's `boot` method. The macro receives the arguments as JSON values and returns an HTTP response.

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

Call it by name from a route or controller.

```rust
Response::call("caps", vec!["hello".into()]).await
```

`has_macro` checks the current factory. `mixin` takes explicitly listed `ResponseMacro` values and a replacement flag. `flush_macros` clears the current application's registry. Each application has its own factory.

## Response facade {#response-facade}

Import `support::facades::Response` inside an application scope. It delegates to the same application's `http::ResponseFactory`, also available through the container name `response`. Returned values remain `http::Response`.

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

`make` accepts strings or structured response values. `no_content`, `json`, `jsonp`, and `markdown` take an explicit status and headers. `stream` accepts a Rust asynchronous stream; `stream_json` accepts `StreamedJson`. `event_stream` appends `</stream>` by default; `event_stream_with_end(..., None)` disables the final event. Use `file`, `download`, and `stream_download` for files and streamed downloads.

`view` renders with the current request; `view_first` chooses the first existing view. A handler borrowing `&mut Request` can use `view_for_request`, or lend the request through `request.with_container(async { ... }).await`. `redirect_to`, `redirect_to_route`, and `redirect_to_action` reuse the application routes and URL generator. `redirect_guest` and `redirect_to_intended` modify the current request's Session.
