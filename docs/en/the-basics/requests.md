# HTTP Requests

## Request Headers {#request-headers}

Use `request.header("X-Trace")` or pass a `HeaderName` to read the first visible ASCII value. A missing header, an invalid name, or a non-ASCII value returns `None`. Use `has_header` to test presence and `headers()` to read the complete map. `bearer_token()` reads a nonempty token after a case-insensitive Bearer scheme. Use `try_header` or `try_bearer_token` for the UTF-8 contract, where invalid names or invalid UTF-8 become HTTP 400 when handled by the kernel.

Use `headers_mut()` to change the headers for downstream consumers. It refreshes cached media preferences, languages and raw cookies. The application keeps its resolved proxy state and decrypted cookies.

```rust
use axum::http::HeaderValue;
use openrust::http::{HttpError, Json, Request};
use serde_json::{Value, json};

async fn request_info(mut request: Request) -> Result<Json<Value>, HttpError> {
    request.headers_mut().insert("x-source", HeaderValue::from_static("guide"));
    Ok(Json(json!({
        "source": request.header("x-source"),
        "origin": request.origin(),

`host()` returns the effective hostname with its spelling preserved and its port removed. IPv6 literals keep their brackets. Requests without a valid authority use `localhost`. Use `get_host()?` for the lowercase application hostname without a trailing dot, or `http_host()?` to include a non-default port.
        "prefetch": request.prefetch(),
    })))
}
```

### Browser Language Preferences {#language-preferences}

`request.get_languages()` returns valid `Accept-Language` ranges in descending quality order, preserving input order for equal weights. Tags use BCP 47, such as `en-US` and `zh-Hant`; `*` remains a wildcard. Repeated header fields are combined, and repeated tags keep their highest valid weight. Invalid tags, malformed or duplicate quality parameters, and `q=0` entries are ignored. A quality must be between 0 and 1 with at most three decimal places. With no valid ranges, the list is empty.

```rust,ignore
let languages = request.get_languages();
let preferred = request.get_preferred_language(Some(&["en", "fr-FR"]))?;
```

`get_preferred_language` checks each preference against ordered candidates, starting with the full tag, then language/script/region combinations and the base language. A wildcard or no match selects the first candidate. With `None` or an empty candidate list, it returns the first request range, or `None` when absent. Candidates use the same BCP 47 validation as other locale APIs; an invalid candidate returns a translation error, even if an earlier candidate matches. The returned value is an owned `Option<String>` inside a `Result`. This is a preference helper, not a 406 rejection mechanism: ignored `q=0` ranges do not form a persistent exclusion list, and the ordered fallback still applies.

These methods always read standard `Accept-Language`, independently of `app.locale_header`, and do not change the application locale or infer Chinese script from region. Use `App::current_locale()?` for the actual language used by business code, translation and pages. The global `SetLocale` middleware separately chooses a language from the configured sources; changing its header does not change these Request methods. Applications may override or disable its candidates with `middleware.set_locale(...)`; see [Application language negotiation](../digging-deeper/localization.md#locale-header). Parsed standard ranges are cached per request; changing headers through `headers_mut()` or `parts_mut()` invalidates that cache. Custom negotiation headers share the parser without using this standard-header cache.

## Request Path, Host and URL {#request-path-host-and-method}

The request host and trusted proxy host must use ASCII letters, digits, dots, underscores and hyphens, or a bracketed IPv6 address. An explicit port must contain one to five decimal digits and fit in a `u16`. A trusted `X-Forwarded-Port` must also be nonzero.

`path()` returns the original encoded path, including its slashes and any router mount prefix. Use `trimmed_path()` for the application path without surrounding slashes, or `decoded_path()` to also percent-decode it. `segments()` and the one-based `segment(index)` read the components of the decoded application path. `is(pattern)` matches that decoded path. `resembles(pattern)` matches the original encoded path and ignores surrounding slashes. `route_is(&["reports.*"])` checks the matched route name, and `is_method("GET")` checks the effective HTTP method.

`origin()` returns the effective scheme and authority with any explicit port. `url()` appends the original encoded path, and `full_url()` also preserves the original query order and encoding. Both return `String`. Use `normalized_url()?` and `normalized_full_url()?` for the application URL with its trusted proxy base path and normalized query. The request facade, Blade request helpers and `full_url_is(patterns)?` use this application URL. Signature verification uses the original request target.

For `resembles`, write the pattern as readable path text. `resembles("café/*")` matches `/caf%C3%A9/menu`. Existing percent escapes in the pattern are preserved.

### Building Query URLs {#building-query-urls}

Pass an ordered list of key–value pairs to add or replace query parameters. Pass a list of raw parameter names to remove them. Both helpers return a `String`.

```rust
use openrust::http::{Json, Request};
use serde_json::{Value, json};

async fn query_links(request: Request) -> Json<Value> {
    let sorted = request.full_url_with_query([("sort", "name"), ("dir", "asc")]);
    let second_page = request.full_url_with_query([("page", 2)]);
    let first_page = request.full_url_without_query(["page", "filters"]);

    Json(json!({"sorted": sorted, "second_page": second_page, "first_page": first_page}))
}
```

Only an exact parameter name or its bracketed descendants match. Unchanged parameters retain their order and repetitions. For example, removing `filters` removes `filters[role]` but leaves `filters.role`. These helpers preserve the effective origin, the trusted proxy base path, and trailing slashes. The existing JSON-object and borrowed-slice forms continue to use the normalized query and accept dotted paths for removal.

## Retrieving Input

### Retrieving All Input Data {#retrieving-all-input-data}

Use `request.all().await?` to retrieve ordinary input and uploaded files together. `RequestValue` holds JSON scalars, ordered groups with integer or string keys, and typed `UploadedFile` objects.

JSON numbers in this input tree use `RequestValue::Number`. For example, `input.get("items.0.amount").and_then(RequestValue::as_number)` returns an `InputNumber` whose `as_str()` retains the submitted precision, trailing zeros, and exponent. Query and form text keep their string type. Exhaustive matches on `RequestValue` must handle the `Number` variant.

When a regular input value and an upload share a key, the input value wins, including explicit null. Nested groups retain fields supplied on either side. The upload is still available through the file bag.

Use `request.all_only(&["items.1.photo", "name"]).await?` to select paths and retain missing fields as null. Use `request.keys().await?` to list input keys followed by file keys. A name supplied by both sources appears twice.

### Retrieving an Input Value {#retrieving-an-input-value}

Keys can be passed directly; existing `Some(key)` and `None` calls remain valid. Use `request.input_or("name", "Guest").await?`, `request.query_or("page", "1")?`, and `request.post_or("name", "Guest").await?` for defaults. `input_or` preserves explicit null. `query_or` and `post_or` use the fallback for missing or null values, matching their default-value contract. All preserve empty strings, zero, and false. Parsing failures still propagate as errors. For query parameters prefer `query`, rather than introducing a second `get` alias.

```rust
let name = request.string_or("name", "Guest").await?;
let page = request.integer_or("page", 1).await?;
let remember = request.boolean("remember").await?;
let keyword = request.query_or("keyword", "")?;
let title = request.post_or("title", "").await?;
```

Use `request.query("key")` to read an exact top-level query key. Use `request.input("team.name").await` for nested input. Pass `None` to retrieve the input bag. JSON and form fields take precedence over query values at the top level. Use `request.json` to read the JSON body alone.

Use `request.post(None).await?` for the body parameter bag or `request.post("name").await?` for an exact top-level key. On a JSON request this reads the decoded JSON body. Query parameters and multipart file objects use their own bags. An explicit null remains in the full body bag, and a named lookup of that value returns `None`.

Use `request.fluent(Some("user")).await?` to wrap a group of ordinary input as an independent `Fluent` bag. Pass `None` for all ordinary input, or use `fluent_or("user", default)` for a default attribute bag if the field is missing or null. A scalar cannot initialize the bag and returns HTTP 400. Use `fluent_only(&["user.name", "document"]).await?` for an independent typed snapshot that retains uploads. Use `get` for paths and `value` for exact top-level keys.

Use `scope("user")` for an independent nested bag. Scalar and file scopes use index `0`. Use `set("user.name", RequestValue::Value(serde_json::json!("Ada")))?` to edit a typed bag. Wildcard paths update existing children, and the original request keeps its input.

OpenRust keeps the raw bytes after a successful ordinary body read. Ordinary bodies default to 2 MiB, and uploads processed by the framework multipart parser default to 16 MiB. Reading raw bytes from a multipart request still uses the ordinary limit. The parser streams files to temporary storage and counts field names, text values, and upload metadata against the ordinary body budget. Each part’s headers may occupy up to 16 KiB. A streamed upload is available through the file and form accessors even when its raw bytes exceed the ordinary budget. Invalid input returns 400, and oversized input returns 413.

The request buffer copies each chunk as it arrives. Multipart previews copy only the portion they inspect and replay the bytes in order when parsing resumes.

### Request Boundaries {#request-boundaries}

The router returns HTTP 404 when a path does not decode as valid UTF-8. This happens before route middleware and handlers run. Applications that require HTTP 400 can prepend `openrust::http::middleware::ValidatePathEncoding` to the global middleware stack. A declared `Content-Length` above the configured limit returns HTTP 413 before the framework reads the body. If you set `APP_REQUEST_BODY_LIMIT`, the application uses that value in bytes for both defaults. An explicit `LimitBody` or `LimitUploads` can override the corresponding limit. Streaming routes keep their explicit stream limit. The bundled Nginx configuration defaults to 16 MiB. Adjust `client_max_body_size` if you raise the limit for requests sent through that proxy.

A length-limit error from HTTP middleware or the transport wrapper returns HTTP 413. The framework returns HTTP 408 when its request-body timeout expires and HTTP 400 for other unreadable bodies.

`APP_REQUEST_FIELD_LIMIT` defaults to 1024 fields and applies separately to the query string, URL-encoded form, and multipart form. Multipart file parts count toward the field limit. Set `APP_REQUEST_MULTIPART_TEXT_LIMIT` to add a byte cap to each multipart text part. Both limits return HTTP 413 when exceeded. Their application keys are `app.request_field_limit` and `app.request_multipart_text_limit`.

### Request diagnostics {#request-diagnostics}

`format!("{request:?}")` shows the method, path, headers, and available input. It masks `Cookie`, `Authorization`, and `Proxy-Authorization`, as well as standard password keys and password fields recognized by validation. Query values appear only in the input snapshot. Formatting uses cached body data and leaves unread bodies untouched. `RequestHandled::payload` applies the same password masking to its diagnostic snapshot. Explicit application reads through `request.input(...)` still return the submitted values.

### Typed query string input {#query-string-input}

Declare a query type with `#[openrust::query]` and take `Query<T>` in a handler. Import it from `openrust::http::Query` or the prelude. It reads only the URL query string. Route parameters and a typed body can appear in the same handler.

```rust
use openrust::prelude::*;

#[openrust::query]
#[serde(deny_unknown_fields)]
struct Search {
    #[validate(min_length(2))]
    q: String,
    store: u32,

    #[default = 1]
    #[serde(alias = "p")]
    page: u32,
}

async fn index(Query(search): Query<Search>) -> String {
    format!("{}: store {}, page {}", search.q, search.store, search.page)
}
```

Required parameters return 400 when missing, blank or invalid. An `Option<T>` field, `#[default]`, `#[default = expression]` or `#[serde(default)]` provides a fallback. A blank or invalid value drops back to its fallback while other valid values remain. Use `request.query_as::<T>().await?` when you already have a request instance.

For `?q=x&store=invalid&page=unknown`, the 400 response includes the length error for `q` and the decoding error for `store`. The invalid page uses its fallback.

Typed query inputs mask fields declared with the `Password` type or a password validation rule, together with their confirmation fields, in request diagnostics. These fields are also removed when the framework flashes input to the session.

In a standalone Axum router, `Query<T>` passes the current HTTP parts to validation rules. A body extractor can follow it in the same handler.

A query field with a leading underscore in its Rust name can use `#[default = expression]` and a separate Serde query name.

With `#[serde(deny_unknown_fields)]`, `?q=rust&store=2&extra=` returns 400 for `extra`. Empty values still use the declared fallbacks for known parameters.

If a parameter with a fallback is sent under both its primary name and its alias, the field uses its fallback. For example, `page=2&p=3` uses page 1.

### Typed JSON Bodies {#typed-json-bodies}

Take `Json<T>` as the last handler argument to decode the JSON body. Return `Json(value)` to send a JSON response. Path parameters and injected services can precede the body argument.

```rust
use openrust::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
struct Post {
    title: String,
    published: bool,
}

async fn store(Json(post): Json<Post>) -> Json<Post> {
    Json(post)
}
```

`Json<T>` accepts `application/json` and media types ending in `+json`. An absent or malformed JSON body returns 400, an oversized body returns 413, and an unsupported media type returns 415. If the body does not fit `T`, the response is 422 with the field paths of the decoding errors that can be identified. For example, `{"title":false}` reports errors for `title` and the missing `published` field.

In a handler that takes `Request` by value, use `request.json::<T>()?` to decode the buffered original body as an object, array, or scalar. HTTP input normalization applies to a root object. Middleware with a borrowed request can call `load_input().await?` first or use `json_as::<T>().await?` to read and decode in one call. For dynamic field lookup, use `json_field(Some("items.0.sku")).await?`.

The synchronous method accepts `FromInput` types, including built-in scalars, collections of input types, and DTOs declared with `#[openrust::input]` or `#[derive(Deserialize, Validate)]`. Declared DTO transforms run during decoding. Declared password fields and their confirmations are redacted in request diagnostics, including when another field fails to decode. For a DTO that implements only Serde `Deserialize`, use `json_as::<T>().await?`.

A typed `Password` accepts up to 72 UTF-8 bytes. Longer values produce a 422 error at the submitted field path, alongside other field decoding errors. When a root object carries a confirmation for a nested container, diagnostics redact the matching password inside that confirmation. A differently shaped confirmation is redacted as a whole. When a custom Serde field deserializer reads a `Password`, the request records the submitted JSON key for error reporting and redaction, even if the DTO stores the result as another type.

#### Decimal JSON numbers {#decimal-json-numbers}

A field typed as `Decimal` preserves the submitted numeric text, including trailing zeros and exponents outside the finite floating-point range. The same applies to `request.json_as::<T>()`. A field typed as `f64` still requires a finite value.

```rust
use openrust::{http::Json, numeric::Decimal};
use serde::Deserialize;

#[derive(Deserialize)]
struct Price {
    amount: Decimal,
}

async fn quote(Json(price): Json<Price>) -> Json<Decimal> {
    Json(price.amount)
}
```

### Typed Input Values

Use `request.integer("page").await?`, `request.float("price").await?`, `request.boolean("remember").await?`, or `request.string("name").await?`. Missing values use `0`, `0.0`, `false`, and an empty string respectively. Custom defaults use `integer_or("page", 1)`, `float_or("price", 1.25)`, `boolean_or("remember", true)`, or `string_or("name", "Guest")`, followed by `.await?`. Defaults do not replace explicit null; ordinary conversions still apply to present values.

Use `integer_strict("value", 42)`, `float_strict("value", 1.25)`, `boolean_strict("value", true)`, or `string_strict("label", "fallback")` for strict conversion with a fallback. These methods use the fallback for a missing or invalid value; strict mode is not validation and does not produce a 422 response. Dotted paths and input precedence are unchanged. `str`, `str_or`, and `str_strict` are aliases for the corresponding string methods.

A missing value uses the fallback. With strict mode enabled, invalid values also use the fallback. For example, `"01"` is invalid as a strict integer but is valid as a float. With strict mode disabled, numeric reads use PHP casts and can read a leading numeric portion. Boolean reads recognize `1`, `true`, `on`, and `yes` case-insensitively. The recognized false values are `0`, `false`, `off`, and `no`. Unrecognized boolean input returns false in permissive mode. Malformed request bodies still return an input error.

Use `request.string_strict("label", "fallback").await?.trim()` for a fluent string. `request.str` is an alias. Strict strings accept text and numbers. `request.array(Some("items")).await?` preserves lists and keyed objects, wraps scalars into a one-item list, and returns an empty list for null or missing values. `request.collect` returns a collection with the same keys. Pass `None` to read the input bag.

Implement `BackedEnum` with a `String` or `i64` backing. Use `request.r#enum::<Stage>("stage", None).await?` for one case, or `request.enums::<Stage>("list").await?` for a collection. The list keeps original keys and duplicate cases while skipping unknown cases. A single unknown case uses the supplied fallback. An invalid backing type returns HTTP 400.

Use `request.date("when", None, None).await?` to parse a date using the application's time zone. Pass a PHP format and an explicit time zone with `request.date("formatted", Some("!d/m/Y H:i:s.u"), Some("Asia/Tokyo")).await?`. Missing, null, and blank values return `None`. Invalid dates return HTTP 400. The parsed date preserves its resolved time zone and microseconds.

In a test fixture, `TestApp::travel_to` and the freeze helpers set the reference for relative dates and components omitted by the format. For example, `tomorrow` is resolved from the fixture's frozen date in the requested time zone. A format starting with `!` resets omitted fields. See [Interacting with time](../testing/mocking.md#interacting-with-time).

Use `request.interval("duration", None).await?` for ISO 8601 intervals or expressions such as `2 hours 30 minutes`. Use `request.interval("seconds", Some("second")).await?` when a field supplies a value in a named unit. The result preserves calendar components and microseconds. An explicit value of 90 seconds stays in the seconds field. Blank or missing input returns `None`. Invalid interval syntax or units return HTTP 400.

### Retrieving Input via Dynamic Properties {#retrieving-input-via-dynamic-properties}

Use `request.field("name").await?` for the lookup the framework performs on dynamic request properties. It reads merged input and files first, including explicit nulls. If the field is absent, it looks for a bound model or raw parameter with that name on the matched route. Match `RequestField::RouteModel(model)` and use `model.downcast::<T>()` for a bound model. Ordinary fields, uploads and raw route parameters use `RequestField::Value`.

### Retrieving a Portion of the Input Data {#retrieving-a-portion-of-the-input-data}

Use `request.only(&["user.name", "document"]).await?` to select fields from input and uploads. It omits missing paths and preserves explicit null and typed files. `request.except(&["document"]).await?` removes fields without renumbering numeric keys. Use `array_only` or `collect_only` to return the selected data as a typed array or collection.

## Request facade {#request-facade}

Route callbacks without a request argument can use `openrust::support::facades::Request` directly. The facade borrows the original request: input, uploads, authentication and Session operations share its state without eagerly consuming or copying the body.

```rust
use openrust::{http::HttpError, support::facades::{Request, Route}};
use serde_json::json;

Route::post("/profile", || async {
    let name = Request::input("name").await?;
    Request::merge(json!({"verified": true})).await?;
    Ok::<_, HttpError>(json!({"name": name}))
})?;
```

Register a controller action without a request argument using `ControllerDispatcher::without_request(Controller::show)`; it still returns `HttpFuture<'_, Result<T, HttpError>>`. The action and its services can use the facade directly. A handler accepting `&mut http::Request` already borrows the request exclusively. Use the instance, or lend it to a facade-based service with `request.with_container(async { /* call service */ }).await`. Completion and cancellation restore the request. Inside `RequestHandle::with_mut` or `with_async`, use the request passed to the callback instead of borrowing the facade again.

| Capability | Example entry points |
| --- | --- |
| Metadata and URLs | `method`, `uri`, `path`, `header`, `full_url`, `get_port` |
| Input and uploads | `input`, `all`, `only`, `file`, `all_files`, `merge`, `replace` |
| Typed input | `integer`, `string`, `r#enum`, `date`, `interval`, `clamp` |
| Content negotiation | `accepts`, `prefers`, `get_format`, `get_preferred_format` |
| Session and flash | `session`, `old`, `flash`, `flash_only`, `flush` |
| Users and routes | `user`, `route`, `route_parameter`, `get_user_resolver`, `set_user_resolver`, `set_route_resolver` |
| Validation and signatures | `validate`, `validate_with_bag`, `has_valid_signature` |
| Extensions | `r#macro`, `mixin`, `has_macro`, `flush_macros`, `call` |

`session(|store| ...)` and `get_session(|store| ...)` access the Store within one protected borrow; references cannot escape. `route()` returns an owned `ResolvedRoute` containing its name, metadata, parameters and model bindings. Use `route_parameter(name)` for a named parameter or model. `UserResolver` and `RouteResolver` are typed, request-local callbacks. A user resolver receives the mutable request and optional guard and returns an asynchronous `HttpFuture<AuthResult<...>>`, so it can await application lookups. `set_json` accepts only an object or array and preserves the previous input when validation fails. Conditional input callbacks return `None` for an unselected branch and release their internal borrow before invoking application code.

In an HTTP request, `get_user_resolver()` returns the request override or the current application's user resolver. With the built-in resolver, pass `None` to use the request's selected guard.

`instance()` and `Facade::get_facade_root()` return a `RequestHandle` supporting `with`, `with_mut` and `with_async`. A handle can be reused across lending boundaries within the same HTTP request, including constructor injection, but is accessible only while that request is lent. It becomes invalid when the HTTP request ends. The container's `request` name and `RequestHandle` type resolve the current handle without caching it across requests. `Facade::swap(Arc::new(RequestHandle::from_request(request)))` replaces the current borrowed request for explicit reconstruction or tests, without replacing other requests' container bindings.

`get_payload()` reads the form or JSON payload without query parameters; `get_content()` returns bounded raw bytes. `uri()` returns a full `support::Uri`; use the request instance's `uri()` for the original transport URI. Request locale setters use BCP 47 independently of `App::set_locale`; custom formats are request-local as well. `dump` prints selected data; `dd` ends the current response through an HTTP exception instead of terminating the server.

### Native server configuration and construction {#request-facade-native-boundaries}

Process-wide PHP settings are represented by explicit Rust configuration rather than mutable static state shared by concurrent requests.

| Original mechanism | OpenRust entry point |
| --- | --- |
| Capture globals, global factories and writing globals | Pass the server's explicit `http::Request<Body>` to `Request::capture`, `create` or `create_from_base`. Custom factories are ordinary functions or closures; PHP globals are neither read nor modified |
| Construct from a framework request | `create_from` transfers ownership of the framework request, preserving parsed input, uploads and Session |
| Duplicate or reinitialize | `duplicate().await` exports an independent `http::Request<Bytes>` transport snapshot; `initialize(native_request)` replaces the current borrowed request. A snapshot retains the original body, excludes later input overrides, Session, route models and middleware state, and is not a complete framework-request clone. Use the handle when the original framework state is required |
| Global trusted proxy/host setters and getters | Own the policy values in `bootstrap/app.rs` and configure `trust_proxies`/`trust_hosts` through `with_middleware`, or use the existing `trustedproxy` configuration; no process-global Request switches |
| Method override settings | Construct and validate `MethodOverride::new(parameter, allowed)` outside the assembly callback, then call `middleware.method_override(policy)`: `None` permits targets under the existing safety rules, an empty list disables all overrides, and `parameter=false` disables only `_method`. The allowlist also applies to the override header. GET, HEAD, CONNECT and TRACE cannot be allowed |

`get_http_method_parameter_override()` and `get_allowed_http_method_override()` expose the effective per-application policy, applied before routing. On a native server without CGI, `get_script_name()` is empty and the base path comes from the trusted proxy prefix. `server(key)` exposes explicit transport metadata: `REMOTE_ADDR` is the original connection address; use `ip()` for the client address.

The default global policy allows PUT, PATCH, and DELETE. An explicit `MethodOverride::new` policy preserves the application's configured method set.

For a multipart form, put the hidden `_method` field before the first file input. The router examines a bounded prefix before matching the route, then replays those bytes for normal parsing. A method-override header still takes precedence. Use the header or a query parameter when the form body exceeds the pre-routing read budget.

## Client IP addresses {#request-ip-address}

`request.ip()` returns an `IpAddr` for the first resolved client address and uses `0.0.0.0` if the transport did not provide a peer. IPv4-mapped IPv6 addresses are reported as IPv4. Use `request.get_client_ip()` when a missing peer needs to remain `None`, or `request.ips()` for the address chain. With trusted proxies, the chain omits trusted hops and starts with the nearest untrusted address. If every hop is trusted, it contains the first trusted address. See [trusted proxy configuration](#configuring-trusted-proxies).

The IP facade is also available in controllers and services running inside the current HTTP request:

```rust
use openrust::support::facades::Request;

let ip = Request::ip()?;   // Option<std::net::IpAddr>
let ips = Request::ips()?; // Vec<std::net::IpAddr>
```

`Request::get_client_ip()` and `Request::get_client_ips()` expose the equivalent IP entry points; the request instance provides the same aliases. They use the connection information already resolved by the HTTP kernel and its trusted proxy policy. An HTTP request without transport address information returns `None` / an empty list. Outside the current HTTP request, the facade returns `BindingResolutionError::FacadeNotSet`; independently spawned tasks do not inherit this context. Pass the required address explicitly to background work. See the [Request facade](#request-facade) for other operations and borrowing boundaries.

## Content Negotiation {#content-negotiation}

Use `request.acceptable_types()` to read the allowed media types from all `Accept` fields in quality order. Entries with `q=0` are excluded. Equal weights preserve the client's order.

Use `accepts` to check a list of types or extension names and `prefers` to select among them. `prefers` returns `None` when the header is absent or no value matches.

```rust
use axum::http::{HeaderValue, header};
use openrust::http::{Body, Request, Response, StatusCode};

async fn guide(request: Request) -> Response {
    let (mime, body) = match request.prefers(&["text/html", "text/markdown"]) {
        Some("text/markdown") => ("text/markdown", "# Installation"),
        _ => ("text/html", "<h1>Installation</h1>"),
    };
    Response::new((StatusCode::OK, Body::from(body)))
        .header(header::CONTENT_TYPE, HeaderValue::from_static(mime))
}
```

`wants_json()` and `wants_markdown()` inspect the first allowed type. `expects_json()` returns true for a matched route registered through `Routing::api`, or when JSON is the preferred type. An XMLHttpRequest also expects JSON when there is no acceptable type or the preferred type is a wildcard, unless the request carries `X-Inertia`. `is_json()` inspects the request body's `Content-Type`.

The compatibility helpers `get_acceptable_content_types()` and `format(...)` keep their first-field behavior. The compatibility list retains media parameters and entries with `q=0`. Use `acceptable_types()` and `prefers` to select a response using client quality weights.

### Native HTTP Requests {#native-http-requests}

The HTTP server passes each owned transport request to `Kernel::handle_transport`, which builds the framework request with `Request::from_http`. The kernel applies trusted proxies and method overrides during the request lifecycle.

Use `Request::from_http(native)` and `request.into_http()` to move the same request between framework and native HTTP middleware. The round trip preserves parsed input, uploaded files and extensions. `load_input().await?` reads input up to the configured body limit. Repeated calls reuse the parsed input and still enforce the current body limit, including after native HTTP conversion. `content()` exposes the original bytes after reading and returns `None` for multipart requests. The body keeps its classification when middleware rewrites `Content-Type`. An already-parsed multipart body travels as input and file handles in the request extensions. Use this round trip with the same body and request target. Route bindings, session leases and other application lifecycle state remain in the framework request that owns them.

`uri()` and `original_uri()` return the original request target, including any Axum mount prefix and the original query string. `effective_uri()` returns the URI used for application routing, with the origin supplied by the trusted proxy policy.

```rust
use openrust::http::{Body, HttpError, Request};

async fn hand_off(
    native: axum::http::Request<Body>,
) -> Result<axum::http::Request<Body>, HttpError> {
    let mut request = Request::from_http(native);
    request.load_input().await?;
    request.extensions_mut().insert(42_u32);
    Ok(request.into_http())
}
```

Use `extension::<T>()` and `extensions_mut()` to read and attach typed metadata. `id()` reads the request ID assigned by the HTTP kernel. To create an independent native copy inside a route, use `request.to_http_request().await?`, which keeps the original request available. Plain `From` and `Into` conversions remain available for transport interoperability.

The converted request uses the transport URI and the effective method from `method()`, including any method override. Use `get_real_method()` for the original method. `version()` and `extensions()` read the corresponding transport metadata.

See [Native HTTP responses](./responses.md#native-http-responses) for returning a native response.

### Input Presence {#input-presence}

Use `request.has(&["profile.name"]).await?` when a key must exist, including a key explicitly set to `null`. Use `has_any` to check alternatives and `missing` to test whether any supplied key is absent. These checks also recognize uploaded files.

Use `filled`, `is_not_filled` and `any_filled` to check input values. Missing values, `null` and blank strings are empty. Booleans, zero and empty arrays count as filled. A file-only field is checked with `has_file`.

Use `when_has`, `when_filled` or `when_missing` to run an async callback when the condition holds. `when_has` and `when_filled` pass the combined field as `Option<RequestValue>`. Match `RequestValue::File(file)` to work with an upload. The method returns `Some(result)` when the callback runs. Use `unwrap_or_else` to supply a fallback.

### Merging Additional Input {#merging-additional-input}

Use `request.merge(serde_json::json!({"profile.name": "Ada"})).await?` to set values by dotted path. `merge_if_missing` preserves keys already present in the request, including explicit `null`, query fallbacks and uploads. Use `replace` with an object or array to replace the active input source.

A JSON request updates its JSON input. A non-JSON GET or HEAD updates the query bag. Other requests update their form input and still fall back to query values. These methods preserve the original URI, raw body and uploads.

## Old Input {#old-input}

In a route with session middleware, use `request.flash().await?` to store the current input for the next request. Use `request.flash_only(&["profile.name", "page"]).await?` to select specific fields or `request.flash_except(&["password", "password_confirmation"]).await?` to exclude fields. Selection supports dotted paths. Uploaded files remain in the file bag.

`flash`, `flash_only` and `flash_except` remove password fields, validation secrets and paths configured with `dont_flash` after selecting input. Explicit selection does not override these exclusions.

Read the result with `request.old(Some("profile.name"))` or retrieve the bag with `request.old(None)`. An exact key takes precedence over a dotted path. Explicit null remains available as `Some(Value::Null)`. Use `Option` methods to supply a fallback when the value is missing.

Use `request.flush()?` to replace the old input with an empty bag. The other session values remain available. Old input expires after the following request.

## Cookies {#cookies}

Use `request.cookie("theme")` to read the first usable value by its literal name. The result is an `Option<String>`, and an empty cookie is `Some(String::new())`. On routes using `EncryptCookies`, protected cookies are decrypted and invalid values are skipped. Use `request.cookie_input(None)?` for the application cookie bag, `request.cookie_input(Some("theme"))?` for a keyed value, and `request.has_cookie("theme")?` to check presence in that bag.

With `EncryptCookies`, protected cookies are decrypted and validated before the handler runs. A failed validation leaves a null entry in the bag. A lookup by that name returns `None`, so callers can supply a default with `Option`.

## Input Trimming and Normalization {#input-trimming-and-normalization}

The global middleware trims string values in query, JSON and form inputs, then converts empty strings to `null`. The top-level fields `current_password`, `password` and `password_confirmation` are exempt from trimming. Empty strings in these fields still become `null`. The original URI, body bytes and uploaded files remain available.

Configure field patterns or skip either middleware for selected requests in `bootstrap/app.rs`:

```rust
.with_middleware(|middleware, _| {
    middleware
        .trim_strings(["rows.*.secret"])
        .skip_trim_strings_when(|request| request.is("hooks/*"))
        .convert_empty_strings_to_null(|request| request.is("hooks/*"));
})
```

Field patterns use dotted paths and `*` wildcards. Each application's exceptions apply to its own requests.

For a JSON array, paths start with the zero-based element index. For example, `0.sku` selects the first item's SKU and `*.sku` selects every item's SKU. A top-level JSON string uses the path `0`. Typed JSON reads trim these strings and convert empty strings to `null` by default. To keep empty strings for selected paths, replace the default middleware with `ConvertEmptyStringsToNull::except(["*.note"])` from `openrust::foundation::http::middleware` using `middleware.replace(...)`.

### Transform input on first read {#lazy-input-normalization}

Input normalization runs when the application first reads the query, JSON, or form data. It does not read the body on its own. The request retains the original transport bytes. A route that ignores input can leave the body unread, and a direct Axum input extractor can report its own decode error.

Register an application transform in middleware with `Request::transform_input`. It receives named fields from input objects. It updates already-read inputs and applies to unread inputs when they are decoded. Transforms run in registration order for each input source.

```rust
use openrust::http::Request;
use serde_json::Value;

fn normalize_email(request: &mut Request) {
    request.transform_input(|input| {
        if let Some(Value::String(email)) = input.get_mut("email") {
            *email = email.to_lowercase();
        }
    });
}
```

## Files {#files}

### Retrieving Uploaded Files {#retrieving-uploaded-files}

Use `request.file("attachments.0").await?` to retrieve one multipart upload. The returned `UploadedFile` provides bytes, the client filename and the client media type. Validate the content before storing it.

Use `request.file_value("photos.*.image").await?` for a group or wildcard selection and `request.all_files().await?` for the whole file bag. Both use `UploadedFileValue` to represent files and keyed groups. Empty placeholders with neither a filename nor content are omitted. A named zero-byte file or an unnamed part with content still counts as an upload. Surviving numeric keys keep their original positions.

`request.has_file("attachments").await?` checks a file or the immediate members of a group. To check deeper uploads, select the nested field or use a wildcard path.

See the [controller example](./controllers.md) for input handling and a JSON response.

### File names, types and extensions {#upload-file-metadata}

Use `client_name()`, `client_extension()` and `client_content_type()` to read what the browser sent. `content_type()` and `extension()` identify recognized formats from the first 8192 bytes. Plain text and CSV usually have no signature. Use `size()` for the byte count and `bytes().await?` to read the contents.

```rust
use openrust::http::UploadedFile;
use serde_json::{Value, json};

async fn describe(file: &UploadedFile) -> std::io::Result<Value> {
    let bytes = file.bytes().await?;
    Ok(json!({
        "name": file.client_name(),
        "size": file.size(),
        "content_type": file.content_type(),
        "read_bytes": bytes.len(),
    }))
}
```

### Temporary upload paths {#upload-temporary-path}

Multipart uploads are written to managed temporary files as their chunks arrive. Use `path().await?` to get the file's path. For uploads created with `UploadedFile::from_bytes`, the first call creates the file. Clones share the file, which is removed after the last upload object is dropped. The framework also retains the bounded bytes for `get()` and `body_bytes()` consumers.

For multipart uploads, `bytes().await?` reads the temporary file and the `store` methods stream from it to the configured disk. These methods return an error if the temporary file is missing. Treat the path as read-only. For uploads created with `UploadedFile::from_bytes`, reads and storage use the supplied bytes.

```rust
use openrust::http::UploadedFile;

async fn count_lines(file: &UploadedFile) -> std::io::Result<usize> {
    let path = file.path().await?;
    let contents = tokio::fs::read_to_string(path).await?;
    Ok(contents.lines().count())
}
```

Use this path for reading while an upload object owns it. To keep the contents after the request, store the upload on a configured disk.

### Keeping uploaded files {#keeping-uploaded-files}

Await `store` to save the upload with a generated name. Use `store_as` to supply a name. Both return the path relative to the disk and use the default disk unless you call `.disk(name)`.

```rust
use openrust::http::UploadedFile;

async fn save_avatar(avatar: &UploadedFile) -> openrust::Result<(String, String)> {
    let preview = avatar.store("avatars").disk("public").await?;
    let original = avatar.store_as("avatars", "original.png").await?;
    Ok((preview, original))
}
```

### Upload count limit {#upload-count-limit}

Each multipart request can upload up to 20 files by default. Set `SERVER_MAX_FILE_UPLOADS` to configure `server.max_file_uploads`. The kernel returns HTTP 413 when the request exceeds this count, even when the body stays within its byte limit. Use `0` to disallow file uploads.

The multipart parser checks text field limits as it receives chunks and checks the file count before reading each named file. A successful parse retains the original body within the upload limit so callers of `body_bytes()` can read the same bytes.

```sh
SERVER_MAX_FILE_UPLOADS=10 ./artisan config:show server.max_file_uploads
```

### Form field limit {#form-field-limit}

URL-encoded and multipart forms accept up to 1,000 ordinary fields per request by default. Repeated names count separately. Multipart file parts do not count toward this limit, and query strings and JSON bodies are unaffected. To set a different limit, use `SERVER_MAX_INPUT_VARS` (`server.max_input_vars`):

```sh
SERVER_MAX_INPUT_VARS=50 ./artisan config:show server.max_input_vars
```

The existing `APP_REQUEST_FIELD_LIMIT` still caps query pairs and total form parts. Raise it as well if the required total number of form parts exceeds that cap. Exceeding either limit produces HTTP 413.

The cap applies when the framework reads request input, including its validation extractors. A separately wrapped Axum form extractor uses Axum's own form parsing.

## Configuring Trusted Proxies {#configuring-trusted-proxies}

Configure trusted proxy addresses during application assembly. Forwarding headers from an untrusted peer have no effect. The policy accepts exact IP addresses and CIDRs for IPv4 and IPv6. The header mask selects which fields the proxy can set.

The wildcard `*` trusts only the connected proxy, regardless of its address. The `**` alias has the same behavior. Either wildcard takes precedence over configured addresses and CIDRs. `request.ip()` selects the nearest forwarded address distinct from that proxy.

```rust
use openrust::http::TrustedProxyHeaders;

.with_middleware(|middleware, _| {
    middleware
        .trust_proxies(&["192.0.2.10", "10.20.0.0/16"], TrustedProxyHeaders::DEFAULT)
        .expect("valid trusted proxy policy");
})
```

The default mask is `TrustedProxyHeaders::DEFAULT` for X-Forwarded fields. Use `FORWARDED` for RFC 7239 or `AWS_ELB` for the AWS load balancer fields. A conflict between two enabled header families returns HTTP 400.

For a dynamic list, call `middleware.try_trust_proxies(proxies.split(','))`. It accepts IP addresses, CIDR ranges or `*` and uses the default header mask. `InvalidProxy` identifies the first invalid entry and leaves the previous policy intact. The kernel removes `Forwarded` and the five `X-Forwarded-*` headers for client address, host, port, prefix and scheme when the direct peer is not trusted.

`Request::secure` reflects the effective protocol. URL generation uses the forwarded origin and prefix while route matching uses the incoming path.

When application assembly does not supply a proxy policy, HTTP startup reads `trustedproxy.proxies` from the configuration repository. Use a comma-separated string or an array. The optional `trustedproxy.headers` accepts a numeric mask or the framework preset name such as `HEADER_X_FORWARDED_AWS_ELB`. An explicit `trust_proxies` policy takes precedence, including an empty address list.

## Configuring Trusted Hosts {#configuring-trusted-hosts}

By default, requests must use the host in `app.url` or one of its subdomains when the application has a configured URL. Configure `trust_hosts` to apply an explicit allowlist to both the original and effective host. Patterns are case-insensitive PCRE expressions matched against the hostname without its port. A rejected host returns HTTP 400 before routing.

```rust
.with_middleware(|middleware, _| {
    middleware
        .trust_hosts(&[r"^edge\.example\.com$"], true)
        .expect("valid host patterns");
})
```

With `subdomains` enabled, the hostname in `app.url` and its subdomains are also trusted. Use `trust_hosts_with` to resolve patterns asynchronously for each request. Host checks are skipped in the exact `local` and `testing` environments.

Set `MANAGED_CLOUD=1` to trust the directly connected load balancer by default. If `MANAGED_CLOUD` is unset, the application reads the platform-provided `LARAVEL_CLOUD` variable. Setting `MANAGED_CLOUD=0` disables managed hosting mode even when the platform variable is enabled. The resolved setting is stored as `app.managed_cloud`. Rebuild the configuration cache after changing the setting and restart long-running processes. In production, the effective host must still match `app.url` or a subdomain unless you configure a different host policy. Explicit proxy settings take precedence.

HTTP and database configuration share this flag. Values are case-insensitive. Use `1`, `true`, `(true)`, `yes` or `on` to enable it. An unset or empty value, `0`, `false`, `(false)`, `no`, `off`, `null`, `(null)`, `empty` or `(empty)` disables it. Other values cause a configuration error. Enable it only behind a trusted platform proxy to prevent spoofed forwarding headers.

## Request Metadata

`ajax()` checks `X-Requested-With: XMLHttpRequest`; `pjax()` checks `X-PJAX`. `prefetch()` recognizes case-insensitive `prefetch` on `X-Moz`, `Purpose`, and `Sec-Purpose`. It also recognizes `Sec-Purpose: prefetch;prerender`. Prefetch requests do not replace the session's previous URL or route. `user_agent()` returns an optional header value. `fingerprint()` requires a matched route and hashes its methods, domain, URI and client IP. Use `user(guard).await` to resolve the current user through the selected guard.
