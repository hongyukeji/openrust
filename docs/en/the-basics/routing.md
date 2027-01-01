# Routing

Packages can use `registrar.routing()` to append `web`, `api` or ungrouped `routes` and mount `assets`. Package files run before application route files. Explicit application settings override package defaults for `api_prefix` and `health`. Explicit `commands` and `channels` route files also take precedence over package defaults. For a command that should remain available alongside the application's commands, register it through `registrar.commands()`.

Declare web routes in `routes/web.rs`. The framework passes a mutable router to `routes`. Both the home page and locale switch retain their names.

```rust
use openrust::routing::Router;

use crate::app::http::controllers::{
    home_controller::HomeController, locale_controller::LocaleController,
};

pub fn routes(route: &mut Router) {
    route.get("/", HomeController::index).name("home");
    route
        .post("/locale", LocaleController::store)
        .name("locale.store");
    route.fallback(async || openrust::abort(404));
}
```

The default application already registers `routes/api.rs` and `config/api.rs`; plain API endpoints do not require Sanctum. Run `./artisan install:api` only when API authentication is needed. It installs Sanctum and adds the protected `/user` route to an unchanged empty API skeleton. Existing business routes are preserved unless `--force` is explicitly requested; add the protected route manually when retaining a custom routes file. Declare API routes in `routes/api.rs`. The application loads `api.prefix` from `config/api.rs` and applies the `api` middleware group. When `API_PREFIX` is unset, the prefix defaults to `/api`. Set `API_PREFIX=api/admin` in `.env` to mount routes under `/api/admin`, or set `API_PREFIX=` to omit the prefix. An explicit `Routing::api_prefix(...)` in `with_routing` takes precedence. Reinstalling preserves an existing `config/api.rs`, even with `--force`.

Declare API routes in `pub fn routes(route: &mut Router)` in `routes/api.rs`. Paths are relative to the API prefix.

A parameter such as `{id}` is required. Add `?` to allow a trailing parameter to be omitted, as in `/profiles/{id?}/{tab?}` or `/report/{name}.{format?}`. Read the captured value with `request.route("id")`. For an omitted parameter, this returns `None` unless the route supplies a string through `defaults`. A parameter before required text or another required parameter must still be present.

Use `Route::r#where` for a regular expression, or use `where_number`, `where_alpha`, `where_alpha_numeric`, `where_uuid`, `where_ulid`, or `where_in`. Set `Router::pattern` before registering routes to apply a constraint to every subsequent route that uses that parameter name. A route-specific constraint overrides it. `where_in` joins its values as regex alternatives, so any regex metacharacters retain their meaning. Routes without explicit constraints use Rust's linear-time regex engine. Explicit constraints use PCRE2, including lookaround, named backreferences, and `(*MARK:...)`. For example, `r"(?!admin\z)[a-z]+"` excludes `admin`. Matching uses UTF-8 and Unicode character properties. Invalid expressions fail registration. At runtime, a match that exceeds the PCRE2 match, depth, or heap limit is treated as a non-match. In `/paired/{id}/{tab?}`, set the `tab` constraint to `r"\k<id>"` to require a matching pair when `tab` is present. A reference can resolve to another capture in the same compiled path or host. Group and global constraints resolve their references when the route is registered.

Matching uses the UTF-8 percent-decoded path and ignores the query string. An invalid path parameter returns 404 when its route handles the requested method. If an unconstrained path pattern matches but its method differs, the response is 405 with `Allow`. Automatic OPTIONS returns 200 with the same method list. Applications can register `ValidatePathEncoding` as global middleware to return 400 for invalid paths. Constraints apply to both route selection and the method check. For example, if `/profiles/{id?}` is a GET route with a numeric ID, `POST /profiles/7` returns 405 with `Allow`, while `POST /profiles/alice` returns 404 when no other route matches that path.

`Router::get` registers both GET and HEAD. HEAD preserves the response status and headers and sends an empty body. An unknown path returns 404. A known path with an unsupported method returns 405 with an `Allow` header. When a matching path has no explicit OPTIONS route, the router returns 200 with the allowed methods.

## HTTP Methods

Standard HTTP methods on `Router`, `on`, `redirect` and `fallback` return `&mut Route` for chaining names and middleware. Invalid paths, empty method lists and unsupported methods fail application startup. Use `try_on` to handle registration errors immediately.

The following examples use the fallible `Route` facade in a registration scope. Its methods still return a result.

```rust
use openrust::{http::Method, support::facades::Route};

Route::get("/users", UserController::index)?.name("users.index")?;
Route::post("/users", UserController::store)?;
Route::put("/users/{id}", UserController::replace)?;
Route::patch("/users/{id}", UserController::update)?;
Route::delete("/users/{id}", UserController::destroy)?;
Route::options("/users", UserController::options)?;
Route::query("/users/search", UserController::search)?;
Route::r#match(&[Method::PUT, Method::PATCH], "/profile", ProfileController::update)?;
Route::any("/callback", CallbackController::handle)?;
```

Use `r#match` to share a handler across an explicit set of methods. GET in that set also adds HEAD. An empty set returns `RoutingError::MissingMethods`. Use `any` only when the same endpoint should accept the seven standard methods: GET, HEAD, POST, PUT, PATCH, DELETE, and OPTIONS, in that order. It does not include TRACE or CONNECT.

Within a domain, HEAD requests select the most specific path. An explicit HEAD handler wins a tie with the HEAD supplied by GET. For example, `HEAD /reports/latest` selects `GET /reports/latest` ahead of `HEAD /reports/{year}`.

## View Routes

Use `Route::view` when a GET/HEAD route only returns a view. The first two arguments are the URI and view name. Rust requires the third options argument explicitly; `Default::default()` supplies empty data, status 200 and no additional headers.

```rust
use openrust::{routing::ViewRouteOptions, support::facades::Route, view::ViewData};

Route::view("/preview", "welcome", Default::default())?;
Route::view("/hello/{name}", "welcome", ViewRouteOptions {
    data: ViewData::from_iter([("name".into(), "Taylor".into())]),
    ..Default::default()
})?;
```

Put templates in `resources/views`, for example `welcome.blade.html`. Captured path and domain parameters override matching keys in `data`, before view creators and composers run. Set `status` and `headers` in `ViewRouteOptions` for a custom response. PHP's alternative headers-in-status argument is represented by the explicit `headers` field. Do not use `view`, `data`, `status` or `headers` as parameter names. Route defaults currently carry strings; arbitrary typed changes to these four view settings through `Route::defaults` are not supported. Bound model objects are not automatically converted into view data.

Use `Route::view(uri, view, options)?.name("welcome")?;` to name a view route. Rendering uses the current application's view factory and middleware. A missing template or failing creator/composer follows the normal HTTP exception pipeline.

## Fallback Routes

Declare a fallback in `routes/web.rs` for GET and HEAD requests with no ordinary route. It inherits the current group's prefix, domain and middleware. A 404 from an ordinary handler ends the request.

```rust
use openrust::support::facades::Route;

Route::fallback(NotFoundController::show)?;
```

Ordinary routes take precedence. An ordinary path with a different method returns 405 with `Allow`, or an automatic response to OPTIONS. Other methods on paths covered only by the fallback return 404 without running the fallback or its route middleware. A matching GET or HEAD fallback takes precedence over a static file mount.

Registering an API route file adds a default JSON 404 fallback for the configured API prefix, including the prefix itself. With an empty prefix it covers the root scope. Declare `Route::fallback` inside the API route file to replace it. API routing errors use JSON by default, and the application's explicit exception response policy can override the format.

Use `Route::fallback(handler)?.name("missing")?;` to name the fallback. `Router::fallback` returns a mutable route; `route.fallback()` marks an existing route, and `route.set_fallback(false)` removes the marker. Routing cache preserves this precedence.


A handler can explicitly return another named route's response. `respond_with_route` binds that route against the same request URI, runs its middleware and replaces the request's current route parameters and name; it does not generate a redirect or substitute the target URI.

Listen for `openrust::routing::events::RouteMatched` to observe the selected route before its middleware runs. The event contains request metadata, route metadata and the decoded route parameters before model binding.

On a matched request, `get_route_resolver()` returns a callback for the current route snapshot when the application has not installed a custom resolver. The snapshot includes any model bindings already resolved.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response},
    support::facades::Route,
};

fn show_missing(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(Route::respond_with_route("missing", request))
}
```

Register `missing` using `Route::fallback(...)?.name("missing")?` as above, then register `show_missing` as a handler. Rust requires an explicit mutable request borrow; the HTTP kernel supplies the shared runtime router through the application container. Each request keeps its own route state. Missing names return an error rendered as HTTP 500. The same public method is available on `Router` for direct consumers. Runtime router resolution is available after HTTP bootstrap; registration continues to use the route registration scope.

## Mounting a static directory

The framework serves the application’s `public/` directory automatically. It mounts `storage/app/public` at `/storage` by default. No entry in `routes/web.rs` or symbolic link is required. Private files under `/storage/private/local` require a valid signature.

Requests try application routes, the most specific storage mount, the public directory, package assets and finally the fallback. When both `public/storage/photo.jpg` and `storage/app/public/photo.jpg` exist, only the latter serves `/storage/photo.jpg`. A missing or unauthorized file in the mount returns 404 without falling back to the public directory.

Static file responses include `Last-Modified` when the file has a usable modification time. Send that value in `If-Modified-Since` with GET or HEAD to revalidate the file. If it has not changed, the response is `304 Not Modified` with an empty body.

## Routing Configuration

In `bootstrap/app.rs`, use `with_routing(|routing, config| { … })`. The callback runs once after providers boot and receives the final configuration. Register `routing.web(routes::web::routes)`, `routing.api(routes::api::routes)` and `routing.channels(routes::channels::routes)`. Set the health path with `routing.health("/up")`.

Each call to `web`, `api`, or `routes` adds a route file in declaration order. Use `Routing::routes` for endpoints such as signed webhooks that need their own middleware. It applies no default group or API prefix. Add the endpoint's signature verification in the route file. Global middleware still runs.

Route files may receive `&mut Router` and register handlers directly. Pass `api_routes` to `.api(api_routes)`.

```rust
use openrust::prelude::Router;

fn api_routes(router: &mut Router) {
    router.get("/status", || "ready");
}
```

Existing no-argument registration functions can keep using the `Route` facade.

## Health Check

The `health("/up")` option in `bootstrap/app.rs` registers a health endpoint. A healthy request returns 200. The HTML page shows the application name in the title, “Application up”, and how long the request took to reach rendering. Requests expecting JSON receive `{"status":"up"}`. HEAD sends no body.

The application fails to start if an application or package route registers GET or HEAD at the same path. Use a different path for the health check or the conflicting route. POST can share the health path.

GET and HEAD at the configured health path bypass application middleware after request path and origin validation. During normal standalone startup, the process opens its HTTP listener after the application boots. If startup fails, the process exits with an error. An HTTP kernel called directly before it is ready returns 503.

```sh
curl -i http://localhost:8000/up
curl -i -H 'Accept: application/json' http://localhost:8000/up
```

The endpoint dispatches `openrust::foundation::events::DiagnosingHealth`. Register synchronous listeners to check dependencies such as the database or cache. If a listener fails, the framework reports the error and returns 500 with “Application experiencing problems” or `{"status":"down"}`. In debug mode, the normal exception handler renders the failure. The health page ships with its own styles. The configured health path stays accessible during maintenance mode.

## Listing Your Routes

Run `route:list` to see active routes. Use `--json` for structured output. Filter by path, method, name, domain, action or middleware. Use `--except-path` with comma-separated substrings. `--sort=definition` preserves registration order, and `--reverse` reverses the result.

In an integration test, `app.artisan(["route:list", "--json"]).await` can list the same routes after `app.get(...).await` has started the HTTP kernel.

```sh
./artisan route:list --json --method=HEAD
```

Use `-v` to show the middleware declared on each route. Use `-vv` to expand groups and see the middleware type names in request order, with exclusions applied and alias parameters retained. The output covers route middleware. With `--json`, `middleware` remains an array, and `--middleware` filters the view selected by the verbosity level.

```sh
./artisan route:list -vv --json --middleware=SubstituteBindings
```

The route list preserves binding fields such as `{post:slug}`, optional markers and domain patterns such as `{tenant}.example.test`. Text and JSON output include the controller action registered with `set_action`. A later route for the same method, domain and path replaces the earlier route even if the binding field changes. Other methods keep their original routes.

```sh
./artisan route:list --domain=example.test --action=PostController --json
```

After bootstrap, inspect the application’s registered routes with `app.routes()`. Use `iter()` for the full table and `handled_by(handler)` to find the active routes for a function. Each entry exposes the active `methods`, the URI template with its leading slash, the `handler` or direct target description, and resolved route middleware type names in execution order. Fallback routes appear last. Use `./artisan route:list` or `Router::get_routes()` for the Artisan list fields.

```rust
for route in app.routes().handled_by(show_report) {
    println!("{} {} {}", route.methods.join("|"), route.uri, route.handler);
}
```

Use `route!(show_report, 7)` to generate a link in the active application context. When you already have an explicit origin, `app.routes().destination(HandlerId::of(show_report), 7.into_params(), origin)` returns the resolved origin and the encoded path, including any query string. Import `openrust::routing::HandlerId` and `openrust::url::RouteParams` to use this entry point. A handler registered at several distinct destinations produces an ambiguity error.

Import `route!` from the prelude or `openrust::url`. To reuse parameters, pass a tuple or a named array, vector, or slice as one expression. For example, `route!(show_report, parameters)?` and `redirect!(show_report, parameters)` accept the same parameter collection.

A route with a domain template lowercases the generated host and uses the scheme and explicit port from the supplied origin. Path and query values preserve their case.

## Route Caching {#route-caching}

Use `route:cache` to store a matching index for the deployed application.

```sh
./artisan route:cache
./artisan route:clear
```

The cache stores candidates by HTTP method and first path segment. Rust still registers handlers, model bindings and middleware at startup. The index stores candidates in registration order. Cached and uncached dispatch apply the same path priorities. Missing, unreadable or incompatible indexes fall back to the normal matcher. Run `route:cache` again after changing routes, and use `route:clear` to remove the index.

The default path is `storage/framework/cache/routes.json`. Set `APP_ROUTES_CACHE` to an absolute path or a path relative to the application root. Export it in the service environment when using cached configuration, because that startup can skip loading `.env`.

After boot, `get_cached_routes_path()` returns the resolved path and `routes_are_cached()` tells you whether this application loaded a valid index.

## Route Parameters

Use `{id}` for a required parameter or `{id?}` for a trailing optional parameter. Set defaults with `defaults`. A parameter that fails a route constraint falls through to other routes or returns 404.

An async handler can receive typed route parameters as `Params<T>`, also available from the prelude. Use a scalar for one parameter, a tuple for domain parameters followed by path parameters, or a deserializable struct for named values. Use `Option<T>` for absent optional segments.

Use `request.route_as("site")?` to read a typed parameter by name. If both the domain and the path declare `site`, read the values into a tuple such as `(u64, u64)`, with the domain value first. A scalar expects one match. A value that fails to parse returns 404.

```rust
use openrust::prelude::*;
use serde::Deserialize;

#[derive(Deserialize)]
struct ArchiveParams {
    year: u16,
    month: Option<u8>,
}

async fn archive(Params(params): Params<ArchiveParams>) -> String {
    format!("{}:{:?}", params.year, params.month)
}

fn register(router: &mut Router) {
    router.get("/archive/{year}/{month?}", archive);
}
```

A value that cannot be parsed returns 404 before the handler runs. A declaration that does not fit the route, such as one scalar for two parameters or a missing required parameter, returns 500. In a handler that already has a request, use `request.route_as::<T>("year")?` to read one parameter with the same error handling.

Use a final wildcard such as `/files/{*path}` to capture a nonempty remainder of the URI, including slashes. Put it in the last full segment. A wildcard cannot use an optional marker or a model binding field.

Registration rejects segments starting with `:` or `*`. Replace `:id` with `{id}` and `*path` with `{*path}`. In `{post:slug}`, the binding field must start with an ASCII letter or underscore and contain only ASCII letters, digits and underscores. The 32-byte parameter name limit applies to `post`, not `slug`.

```rust
use openrust::prelude::*;

async fn file(Params(path): Params<String>) -> String {
    path
}

fn register(router: &mut Router) {
    router.get("/files/{*path}", file);
}
```

When building its URL, `route!` encodes each segment of the value and keeps the separators. A value such as `archive/../manual page` yields `/files/archive/%2E%2E/manual%20page`.

Declare `Params<T>` alongside `Inject<S>` and `Section<C>` when the same async handler needs route parameters, an application service and typed configuration. They are resolved in the order of the handler arguments.

```rust
use openrust::{
    config::Section,
    contracts::config::Repository,
    prelude::*,
};

async fn composed(
    repository: Inject<dyn Repository>,
    Params(id): Params<u64>,
    options: Section<RouteOptions>,
) -> String {
    let locale = repository.get("app.locale").unwrap();
    format!("{}:{id}:{}", options.label, locale.as_str().unwrap())
}
```

`RouteOptions` is the application's type implementing `ConfigSection` for the options used by the handler.

### Encoded separators {#encoded-path-separators}

A slash encoded as `%2F` stays inside its original path segment. For the route below, `GET /documents/sales%2F2025` passes `sales/2025` to the handler. A literal slash separates route segments. The router decodes a captured parameter once, so `%252F` gives the text `%2F`. Links generated with `route!(document, "sales/2025")` preserve the parameter boundary.

Ordinary parameter constraints continue to apply when another segment contains an encoded slash. The second route below accepts `/collections/17/sales%2F2025` and rejects a collection ID that is not numeric. PCRE lookarounds and backreferences can inspect the full decoded path. Captured parameters still follow the original path segment boundaries.

```rust
use openrust::{routing::{Params, RoutingError}, support::facades::Route};

#[derive(serde::Deserialize)]
struct Document {
    key: String,
}

async fn document(Params(Document { key }): Params<Document>) -> String {
    key
}

pub fn register_documents() -> Result<(), RoutingError> {
    Route::get("/documents/{key}", document)?;
    Route::get(
        "/collections/{id}/{key}",
        |Params(Document { key }): Params<Document>| async move { key },
    )?
    .where_number("id")?;
    Ok(())
}
```

### Route matching priority {#route-specificity}

The router matches paths separately for each HTTP method. Within a method and domain, a literal segment takes priority over a parameter, and a parameter takes priority over a wildcard. With the declarations below, GET `/contacts/create` matches `/contacts/{id}` and POST `/contacts/create` matches the literal path. An unsupported method returns 405 with `Allow: GET, HEAD, POST`. An automatic OPTIONS request returns 200 with the same list. Routes with a matching domain take precedence over routes without a domain. When multiple domain groups match, the router uses the registration order of the selected handlers.

```rust
use openrust::support::facades::Route;

Route::get("/contacts/{id}", || "contact")?;
Route::post("/contacts/create", || "created")?;
```

### Duplicate route definitions {#duplicate-route-definitions}

During bootstrap, the application rejects a second ordinary route with the same method, domain, and registered path pattern. An inline binding field such as `{ticket:slug}` does not make a different path from `{ticket}`. The diagnostic identifies both registration locations. Different methods and domains can share the same pattern. GET's implicit HEAD does not conflict with a separately registered HEAD. A later fallback for the same group and prefix still replaces the earlier fallback.

```rust
use openrust::{
    http::{Method, Response, StatusCode},
    routing::{Router, RoutingError},
};

fn register_tickets(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/tickets/{ticket}", || "ticket");
    router.try_on(&[Method::HEAD], "/tickets/{ticket}", || {
        Response::empty(StatusCode::NO_CONTENT)
    })?;
    router.post("/tickets/{ticket}", || "updated");
    Ok(())
}
```

### Trailing optional parameters and shared paths {#optional-route-conflicts}

A trailing optional parameter that occupies a whole segment is checked both with and without that segment. For example, GET `/reports/{year?}` already serves GET `/reports` and GET `/reports/{year}`. You can register POST for the latter path. Requests for that path see both methods and GET's implicit HEAD. Routes with custom PCRE constraints continue to use the native pattern matcher.

```rust
use openrust::routing::Router;

fn register_reports(router: &mut Router) {
    router.get("/reports/{year?}", || "report");
    router.post("/reports/{year}", || "saved");
}
```

### Parameter names on a shared path {#route-parameter-shapes}

Use the same parameter name across handlers that share a path within a domain. For example, registering both `/profiles/{id}` and `/profiles/{slug}` without route constraints fails at startup, even when their HTTP methods differ. The same check applies to paths produced by trailing optional segments. Explicit parameter constraints can still distinguish routes by their matched values.

```rust
use openrust::routing::Router;

fn register_profiles(router: &mut Router) {
    router.get("/profiles/{id}", || "profile");
    router.post("/profiles/{id}", || "saved");
}
```

### Custom request extractors {#custom-request-extractors}

Implement `FromRequestParts` for values read from headers or request extensions. Arguments are extracted in signature order, so a later extractor can read an extension inserted by an earlier one. Implement `FromRequest` for an argument that reads the body. A handler accepts at most one body extractor, placed last. Use `Request::body_bytes` to apply the configured body-size limit. Extraction errors use the application's exception renderer. To validate custom input during Precognition, set `FromRequest::VALIDATES` on the extractor. A successful preflight returns 204 without calling the action.

```rust
use openrust::{
    http::{FromRequest, FromRequestParts, HttpError, Request, RequestParts},
    routing::Router,
};

struct Project(String);

impl FromRequestParts for Project {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        parts.headers.get("x-project")
            .and_then(|value| value.to_str().ok())
            .map(|value| Self(value.to_owned()))
            .ok_or(HttpError::InvalidRequest)
    }
}

struct Message(String);

impl FromRequest for Message {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        let body = request.body_bytes().await?;
        String::from_utf8(body.to_vec()).map(Self).map_err(|_| HttpError::InvalidRequest)
    }
}

async fn store(Project(project): Project, Message(message): Message) -> String {
    format!("{project}: {message}")
}

fn register_messages(router: &mut Router) {
    router.post("/messages", store);
}
```

### Axum extractors {#axum-extractors}

Use `axum::extract::Query<T>`, `axum::Form<T>`, or `axum::Json<T>` directly in a handler. Place the form or JSON argument last. Prefer the framework's `Query<T>` and `Valid<T>` when input errors should use the application's validation messages or its form error bag.

For GET requests, `Form<T>` decodes only the query string. Use `axum::extract::RawQuery` for the undecoded query string in the current URI. As a last argument, `axum::extract::RawForm` yields the raw query bytes on GET and the URL-encoded form bytes on other methods.

To read the raw request body, put `axum::body::Bytes`, `bytes::BytesMut`, or `String` last in the handler signature. These extractors use the application's request-body limit. `BytesMut` gives you an editable buffer. With `String`, invalid UTF-8 returns Axum's 400 rejection.

To read incoming frames progressively, use `axum::body::Body` or `axum::extract::Request` as the last argument. The native request includes the effective method, current URI, headers, extensions, and matched path captures. An unread body is passed to the handler as a stream with the effective request or route limit. A body already buffered by middleware comes from the request's cache.

```rust
use axum::{Form, extract::Query};

#[derive(serde::Deserialize)]
struct Page {
    page: u32,
}

#[derive(serde::Deserialize)]
struct Entry {
    title: String,
}

async fn submit(Query(page): Query<Page>, Form(entry): Form<Entry>) -> String {
    format!("{}: {}", page.page, entry.title)
}
```

Declare `axum::extract::Path<T>` directly in a handler to read matched path parameters into a scalar, tuple, or named struct. An `Option<Path<T>>` argument receives `None` when the route supplies no path parameters and the extractor needs a value. The application’s exception renderer returns 400 for a value that fails extraction and 500 for an incompatible parameter count. Use `Params<T>` to read both domain and path parameters.

Other Axum extractors can use `AxumParts<T>` for request metadata or `AxumBody<T>` for the body. Body extractors use the existing bounded body cache. The adapters retain an Axum rejection’s status, headers, and body. The application’s exception renderer handles errors raised before extraction, such as the request-body size limit. Add the framework's Axum version to your application's Cargo dependencies.

Handlers can declare `axum::extract::OriginalUri`, `axum::Extension<T>`, and `Option<axum::Extension<T>>` directly. `OriginalUri` retains the path and query before an outer Axum router strips a mount prefix. A missing optional extension yields `None`. A missing required extension returns Axum's 500 rejection.

Handlers also accept `axum::http::{Method, Uri, Version, HeaderMap}` and `axum::extract::ConnectInfo<T>` directly. `Uri` contains the current request target. When serving an Axum router that mounts OpenRust, use `into_make_service_with_connect_info::<SocketAddr>()` to make the TCP peer address available. Tests can supply `axum::extract::connect_info::MockConnectInfo`. A required `ConnectInfo<T>` returns Axum's 500 rejection when connection info is missing.

Use `axum::http::request::Parts` or `axum::http::Extensions` to take a snapshot of the request metadata. Both carry the matched path captures. `axum::extract::NestedPath` shows the outer mount prefix and returns Axum's 500 rejection when there is no mount. `axum::extract::State<T>` accepts types implementing `axum::extract::FromRef<()>`. Use the framework's `Inject<T>` for services registered with the application.

`axum::extract::RawPathParams` can also be a handler argument. It yields decoded values captured from the request path in route order. Custom Axum extractors, including those used by route middleware, can read the same captures through Axum’s path extractors. Direct `Path<T>` and `Option<Path<T>>` also apply defaults declared for path parameters.

Handlers can declare `axum::extract::MatchedPath` or `Option<axum::extract::MatchedPath>` directly to read the outer Axum route. A missing optional match yields `None`. A missing required match returns Axum's 500 rejection. Use `Request::current_route()` for the matched OpenRust route.

```rust
use axum::extract::Extension;
use openrust::{
    http::{AxumBody, AxumParts, RequestId},
    routing::Router,
};

async fn receive(
    AxumParts(Extension(id)): AxumParts<Extension<RequestId>>,
    AxumBody(message): AxumBody<String>,
) -> String {
    format!("{id}: {message}")
}

fn register_bridge(router: &mut Router) {
    router.post("/bridge", receive);
}
```

### Accept an owned request {#owned-request}

Put `Request` last in an async handler to read the body and request metadata together. Ordinary routes use bounded input buffering. A route configured with `streaming_body(limit)` gives the handler the one-shot body stream.

```rust
use openrust::{http::{HttpError, Json, Request}, routing::{Params, RoutingError}, support::facades::Route};
use serde_json::{Value, json};

async fn save(Params(id): Params<u64>, mut request: Request) -> Result<Json<Value>, HttpError> {
    Ok(Json(json!({"id": id, "message": request.input("message").await?})))
}

fn register_owned() -> Result<(), RoutingError> {
    Route::post("/owned/{id}", save)?;
    Ok(())
}
```

The HTTP pipeline retains its request metadata for middleware after the handler. Update the active web session through `request.session_mut()` and the pipeline saves it after the handler returns. Keep the request with a borrowed session inside the handler.

### Diagnosing a route handler {#debug-handler}

Add `#[debug_handler]` to an async function to check its signature at the definition. The compiler points to an unsupported argument or return type. Put an extractor that reads the body after arguments such as `Params<T>`. If the function holds a non-`Send` value across `.await`, the compiler highlights that value and where it crosses the await.

```rust
use openrust::{http::Json, routing::{Params, debug_handler}};

#[debug_handler]
async fn store(Params(id): Params<u64>, Json(title): Json<String>) -> String {
    format!("{id}: {title}")
}
```

## Route Groups

Groups share URI prefixes, name prefixes, domains, middleware and constraints. Register specific domain routes before a host-independent route with the same path. A domain placeholder is available through `request.route`, just like a path placeholder.

Chain the group configuration, then declare routes with the facade inside the callback. A GET route accepts HEAD, and automatic OPTIONS reports allowed methods for a matching path and domain.

```rust
use openrust::{routing::RoutingError, support::facades::Route, view::view};

fn register() -> Result<(), RoutingError> {
    Route::domain("{tenant}.example.test")
        .prefix("admin")
        .name("admin.")
        .r#where("id", "[0-9]+")?
        .group(|| {
            Route::get("/reports/{id?}", || view("welcome", ()))?
                .name("reports.show")?
                .defaults("id", "1")?;
            Ok(())
        })
}
```

A route file that receives an explicit Router can also start and chain a group with `prefix`, `domain`, or `middleware`. Nested groups inherit the outer prefix and middleware and can replace its domain.

```rust
use openrust::routing::Router;

fn catalog(router: &mut Router) {
    router
        .prefix("/v1")
        .prefix("/catalog")
        .domain("example.test")
        .group(|router| {
            router.get("/status", || "catalog");
        })
}
```

To exclude route middleware by type, chain `Router::without_middleware::<M>()` before `group`. The exclusion also applies to nested routes and middleware inherited from `web` or `api`. For one route, call `without_middleware_type::<M>()`. Existing name-based exclusions remain available. Global middleware stays in the HTTP pipeline.

```rust
use openrust::{
    foundation::http::middleware::PreventRequestForgery,
    routing::Router,
};

fn callbacks(router: &mut Router) {
    router
        .prefix("/callbacks")
        .without_middleware::<PreventRequestForgery>()
        .group(|router| {
            router.post("/provider", verify_callback);
        })
}
```

In this example, `verify_callback` is the application handler that verifies the provider signature.

### Groups without additional settings {#groups-inheriting-attributes}

Use `router.group(|router| { ... })` when the routes only inherit the enclosing group's settings. Use the chained builder to add a prefix, domain or middleware. If you already have a `RouteGroup` configuration value, pass it to `router.group_with(settings, register)`. Registration errors propagate to the caller. The `Route` facade still accepts `Route::group(settings, register)`. Use `try_group` for a closure that returns `Result<(), RoutingError>`.

```rust
use openrust::routing::Router;

fn register_report_routes(router: &mut Router) {
    router.prefix("/reports").group(|router| {
        router.group(|router| {
            router.get("/summary", || "summary");
        })
    })
}
```

## Accessing the Current Route

Route middleware and handlers can read the matched URI pattern, domain, handler and ordered parameters through `request.current_route()`, which returns `Option<&CurrentRoute>`. Clone the value to keep a snapshot after the request borrow ends. Direct view and redirect routes report their target in `handler()`. Global middleware before routing and requests that match no route have no current route.

```rust
if let Some(route) = request.current_route() {
    let uri = route.uri();
    let domain = route.domain();
    let post = route.param("post");
    let handled_by_comment = request.route_is(comment);
}
```

Pass the original handler function to `route_is` to compare its type. Continue to pass a borrowed list such as `&["posts.*"]` to match the resolved route name.

## Cross-Origin Resource Sharing (CORS)

Set the paths, origins, methods and headers in `config/cors.rs`. The global `HandleCors` middleware answers matching `OPTIONS` requests that include `Access-Control-Request-Method` with an empty HTTP 200. For a denied origin, the response omits `Access-Control-Allow-Origin`. The configured method and header rules still apply to the preflight response. CORS policy also applies to routed responses, including 404 errors.

`HandleCors` checks the origin before passing the request downstream. The resulting policy headers are applied to the response even when the route normalizes the request headers.

When `CORS_PATHS` is unset, `cors.paths` matches defaults, `api/*` and `sanctum/csrf-cookie`. The API route prefix and CORS paths are configured independently. If your API is mounted at `/v1`, set `CORS_PATHS=v1/*,sanctum/csrf-cookie` to allow CORS on those paths. Set `CORS_PATHS=*` to cover all paths or `CORS_PATHS=` to disable CORS. Cross-origin credentials are disabled by default. A path map can override paths by host, using numeric string keys for shared paths. Use `allowed_origins_patterns` for patterns supported by Rust's regex engine. The HTTP kernel loads and validates the policy during bootstrap. With an explicit origin allowlist, the `Origin` header must match even when the list contains one entry. Credentialed responses expose only explicitly named headers.

Inside `with_middleware`, use `middleware.skip_cors_when(|request| request.is("api/internal/*"));` to bypass CORS for matching requests in the current application. When a callback returns `true`, `HandleCors` passes the request to the remaining middleware and leaves the response headers untouched. This also applies to `OPTIONS` preflights.

```bash
curl -i -X OPTIONS http://127.0.0.1:8000/api/example \
  -H 'Origin: https://example.com' \
  -H 'Access-Control-Request-Method: GET'
```

## Defining Rate Limiters

Register a policy in a service provider’s boot hook, then attach it to a route with `middleware_name("throttle:uploads")`. Use `Limit::by` for separate buckets, `response` for a custom rejection, or `after` to count selected responses. Rejected requests return HTTP 429 with `Retry-After`, `X-RateLimit-Reset`, `X-RateLimit-Limit` and `X-RateLimit-Remaining`.

```rust
use openrust::{
    cache::{CacheResult, rate_limiting::Limit},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteGroup, RoutingError},
    support::facades::{RateLimiter, Route},
};

fn register_limits() -> CacheResult<()> {
    RateLimiter::r#for("uploads", |_| Limit::per_minute(5))
}

fn routes() -> Result<(), RoutingError> {
    Route::group(RouteGroup::new(), |router| {
        router.get("/uploads", upload).middleware_name("throttle:uploads");
        Ok(())
    })
}

fn upload(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::empty(StatusCode::NO_CONTENT)) })
}
```

Use `middleware_name("throttle:30,0.5,uploads:")` for 30 requests per 30 seconds. A bare `throttle` allows 60 requests per minute. `throttle:5|20,1,uploads:` allows five requests per minute for guests and twenty for authenticated users. Guests share a bucket by the declared route domain and peer IP. Authenticated requests share a bucket by their authentication identifier. Give policies different prefixes to keep their quotas separate.

Use `throttle:5|upload_limit,1,uploads:` to read the authenticated user’s `upload_limit` while retaining a fixed guest quota. Database-provider users expose their columns. An application model can expose its attributes through `Authenticatable::get_auth_attribute`, delegating to `Model::get_attribute_value` for accessors and casts. Quotas accept non-negative numbers and numeric strings within the signed 64-bit range. A missing or nonnumeric attribute is a configuration error.

### Throttling With Redis

Call `middleware.throttle_with_redis()` in `with_middleware` to resolve named and numeric throttle aliases through the default Redis connection. Processes sharing the same Redis connection settings and key prefix share their quota. Redis checks and charges the configured limits atomically. Limits using `after` are charged after the response.

With a [default Redis cluster](../database/redis.md#clusters), all counters for one named policy share a hash slot so Redis can check and charge them together. Different named policies can use different slots. Upgrading from the previous Cluster key layout starts a new window for named policies. The old counters expire at their original times.

## Route Model Binding

Use `Route::model::<Post>("post")?` to register an explicit binding in the application’s router. A route can also declare the model for its own parameter using the router’s `.model::<Post>("post")?` method. Read the resolved model from `request.route_model::<Post>("post")`. Missing models produce a 404. A route can supply a custom response with `missing`.

The model defaults to its primary key. Override `get_route_key_name` for a slug or use `{post:slug}` for one route. A nested custom-key binding scopes through the preceding bound model. Use `scope_bindings` to require that scope for default keys or `without_scoped_bindings` to disable it. Implement the child model’s `resolve_child_route_binding` with a typed relationship. Use `with_trashed` to include soft-deleted records. The default `web` and `api` groups run bindings before the handler.

Use `Router::scope_bindings()` to require parent scoping throughout a group, including bindings that use the default key. Call `without_scoped_bindings()` on a nested group to disable scoping even for custom keys. An explicit setting on a route takes precedence. Sibling routes keep their own settings.

```rust
router.scope_bindings().prefix("/group-models").try_group(|router| {
    router
        .get("/accounts/{account}/posts/{post}", lookup)
        .model::<Account>("account")?
        .model::<Post>("post")?;
    Ok(())
})?;
```

### Declared models as handler parameters {#declared-route-model}

A model declared with `#[model]` can be a handler parameter. Its snake_case type name identifies the route placeholder. The model uses its primary key by default. Set `route_key = "slug"` to use a different declared field, or specify a field for one route with `{article:slug}`. Custom key types must support deserialization.

In `/sections/{section}/articles/{article:slug}`, the router can use `Section::articles` to find the article under its section. The router tries the parent's plural relationship name, the child's relationship named after the parent placeholder, then the only relationship on the parent or child side, in that order. A single unfiltered relationship takes precedence over filtered alternatives on the same side. A parent or child outside the selected relationship returns 404. Ambiguous relationships return a configuration error. When no relationship connects the placeholders, the child uses its own query. Use `scope_bindings()` to also scope primary keys or `without_scoped_bindings()` to disable scoping for the route.

```rust
use openrust::{model::model, route, routing::{Router, UrlResult}};

#[model(route_key = "slug")]
struct Article {
    id: i64,
    slug: String,
    title: String,
}

async fn show(article: Article) -> String {
    article.title
}

async fn show_by_id(article: Article) -> String {
    article.title
}

# fn routes(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
router.get("/articles/{article}", show);
router.get("/admin/articles/{article:id}", show_by_id);
# Ok(())
# }

# fn links(article: &Article) -> UrlResult<(String, String)> {
let public = route!(show, article)?;
let admin = route!(show_by_id, article)?;
# Ok((public, admin))
# }
```

Pass the model itself or a reference to it to `route!`, `redirect!`, or the signed URL helpers. The destination determines which value to use. A placeholder such as `{article}` uses the model's default route key, and `{article:id}` uses the declared `id` field. A field alias from `#[column]` also works. A placeholder that selects an unknown field or a field whose type cannot fill a route parameter returns an error during URL generation.

### Looking up a record from a handler {#looking-up-a-record}

Implement `RouteModel` on an application record with a typed key. `Bound<T>` uses the parameter declared by `T::PARAMETER`. Use `request.model::<T>("name").await?` when the parameter name is supplied by the caller. Both share completed lookups within the request, including records already bound explicitly. An invalid key or a missing record returns 404. A missing parameter in the route declaration is a configuration error.

```rust
use openrust::routing::Bound;

use crate::catalog::Product;

async fn show(Bound(product): Bound<Product>) -> String {
    product.name
}
```

## Redirect routes {#redirect-routes}

For redirect templates without an explicit origin, leading slashes collapse to one after substitution. For example, `//files.example.test/archive` becomes the local path `/files.example.test/archive`. To redirect to another site, use an absolute URL such as `https://files.example.test/archive`.

Call `router.redirect(from, to)` for a 302, `router.permanent_redirect(from, to)` for a 301, or `router.redirect_with_status(from, to, status)` for another supported status.

```rust
router.redirect("/old/{id}", "/articles/{id}?from=archive");
router.permanent_redirect("/legacy/{*page}", "/guides/{*page}");
```

Use source parameters in the path, query, or fragment. An absent `{name?}` drops an entire optional path segment and becomes empty within a segment, query, or fragment. Write <code v-pre>{{</code> and <code v-pre>}}</code> for literal braces. An invalid target template fails during route registration.
