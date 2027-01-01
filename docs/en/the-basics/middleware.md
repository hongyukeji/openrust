# Middleware

The Web group registers `web.append(default_middleware)` in `bootstrap/app.rs`. The function in `app/http/middleware/mod.rs` passes the request to the next layer.

Packages can register middleware through `registrar.middleware()`. The application runs `with_middleware` during construction, so the callback can capture an `Rc`. When the HTTP kernel builds the stack, it applies package declarations in registration order, then applies the application's global, `web`, and `api` edits. For example, `middleware.remove::<Audit>()` removes direct registrations of `Audit` added by a package. The callback cannot inspect registrations that a provider will add during startup.

In `bootstrap/app.rs`, configure global middleware inside the `with_middleware` closure using `append` or `prepend`. Use `RouteGroup::middleware` for routes in a group and `Route::middleware` for a single route.

Global middleware wraps route matching, so it can also inspect 404 and 405 responses. On a matching route, the outer group runs before the inner group, followed by middleware attached to the route. Each layer can call `next.run(request).await` to pass control downstream and inspect the returned response. A layer can return its own response immediately to skip the remaining layers and the handler.

## Generating middleware {#generating-middleware}

```sh
./artisan make:middleware Admin/EnsureTenant
```

The command creates `app/http/middleware/admin/ensure_tenant.rs` and declares its Rust modules. The generated middleware forwards requests to the next layer. To activate it, attach an instance to a route or group, or call `middleware.append(std::sync::Arc::new(crate::app::http::middleware::admin::ensure_tenant::EnsureTenant))` inside `with_middleware`.

An existing source file is kept unless you pass `--force`. To customize the template, run `./artisan stub:publish` and edit `stubs/middleware.rs.stub`.

## Write middleware as an async function {#function-middleware}

An owned middleware function can extract `openrust::http::RequestId` before `Request`. It uses the ID installed by the application, falling back to the request header or a generated ID. With the `inertia` feature, use `openrust::inertia::Inertia` to require the request’s Inertia state, or `Option<Inertia>` to accept requests without it.

After `StartSession`, an owned `#[middleware]` function can take `openrust::session::Session` before `Request`. Use this handle instead of `request.session()` before and after `next.run(request).await`. While the downstream code runs, it has exclusive access to the store. Extraction fails if no session has started.

With an owned `Request`, `#[middleware]` declares a type named after the function. Register `pass_through` without parentheses. Parameters after `Next` become tuple fields. Parameters before `Request` use Axum’s `FromRequestParts<()>`; a rejection returns its response without calling the next layer. Return `Response` or `openrust::Result<Response>`.

```rust
use openrust::http::{Next, Request, Response, middleware};

#[middleware]
async fn pass_through(request: Request, next: Next) -> openrust::Result<Response> {
    Ok(next.run(request).await)
}
```

`make:middleware` generates an implementation of `openrust::http::Middleware`. Its `async fn handle(&self, request: Request, next: Next) -> openrust::Result<Response>` can pass `next` to a helper taking `Next`. For existing implementations that borrow the request, import `openrust::contracts::http::Middleware` and replace `Next<'a>` with `openrust::http::BorrowedNext<'a>`.

Use `#[middleware]` to turn a function into a typed middleware factory. Put route extractors and injected services before `&mut Request` and `BorrowedNext`. Put configuration values after them. The generated factory creates a middleware value, and each invocation clones its configuration values. The function can return `Response` or `Result<Response, HttpError>`.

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

The request, error renderer, and downstream continuation are shared with trait-based middleware. To exclude the example middleware by type, call `without_middleware_type::<MatchParity>()`.

## Default Locale Middleware {#locale-middleware}

The framework automatically installs `openrust::http::middleware::SetLocale`. It runs after Cookie decryption and queuing on protected Web routes, before ordinary Web Session; stateless APIs use no preference Cookie. See [Automatic and fixed language](../digging-deeper/localization.md#locale-preference) and [Custom locale selection](../digging-deeper/localization.md#custom-locale-selection) for persistence, disabling, execution order and callbacks. [URL selection](../digging-deeper/localization.md#locale-query) and [`app.locale_header`](../digging-deeper/localization.md#locale-header) can be configured or disabled independently. At startup, its default candidates come from [application translation resources](../digging-deeper/localization.md#available-locales); explicit candidate lists take precedence.

## Named groups and priority

Use `middleware.web` or `middleware.api` in `with_middleware` to configure the default group. `append` and `prepend` add entries. `remove::<M>()` removes direct middleware entries of the type `M`, including registered aliases. `replace` replaces all entries of the same type at their first position and leaves the group unchanged when the type is absent. The operations follow their call order.

`contains::<M>()`, `names()` and `is_empty()` inspect the configured group as it is being edited. They report direct, resolvable middleware types. The Web defaults include the session stack, which is activated when the application configures a session driver.

In `with_middleware`, register named groups with `group` and individual instances with `alias`. A group accepts `MiddlewareEntry::Instance` or `MiddlewareEntry::named`. The latter can refer to another group or an alias. Attach a name to a route or route group with `middleware_name`. A missing name or a cyclic reference fails application startup before the listener opens.

Use `priority` with an ordered list of concrete `TypeId` values such as `TypeId::of::<Authenticate>()`. The framework expands groups first and moves an earlier-ranked middleware ahead of the preceding later-ranked middleware when their order conflicts. Unranked entries keep their relative order. The same instance reached through multiple references runs once. Priority applies to the route stack. Global middleware keeps its configured order and wraps the route stack.

By default, `Authenticate::via::<G>()` uses the priority of `Authenticate` so the rate limiter sees the authenticated user. To set a separate priority for a specific guard, include `TypeId::of::<openrust::auth::AuthenticateVia<G>>()` in `priority`.

Use `without_middleware("name")` on a route or group to exclude a named alias or group. Exclusions also apply to instances reached through nested groups. Global middleware still runs.

## Terminable Middleware

Implement `TerminableMiddleware` to receive request and response metadata after the HTTP transport releases the response body. In `with_middleware`, use `append_terminable`, `prepend_terminable` or `alias_terminable`. For a concrete entry in a group, use `MiddlewareEntry::terminable`.

The kernel calls the selected route hooks in resolved order, then the global hooks. The same registered instance handles both phases. A stream may keep the hook pending while the transport consumes it. Hooks also run when a client disconnects and the transport drops the body.

An application using `Kernel::handle` directly must call `Kernel::terminate` with the request and response parts after its transport finishes. The built-in HTTP server handles this automatically.

On graceful shutdown, the built-in HTTP server stops accepting new connections and waits for open connections and pending termination hooks before the process exits.

## Default Web and API Groups

With a configured session driver, the default `web` group runs `EncryptCookies`, `AddQueuedCookiesToResponse`, `StartSession`, `ShareErrorsFromSession`, `PreventRequestForgery` and `SubstituteBindings` in that order. The default `api` group runs `SubstituteBindings`.

### API rate limiting

The default `api` group does not enable rate limiting. Register a named limiter in a service provider's `boot` method as described in [routing](routing.md#defining-rate-limiters), then enable it in `with_middleware`:

```rust
.with_middleware(|middleware, _| {
    middleware.throttle_api(Some("api"), false);
})
```

Arguments are explicit: `Some("api")` selects the `api` policy and `false` keeps the current backend. Pass another policy name to select it, or `None` to disable throttling in the default API group. The last policy selection takes effect; the policy must be registered separately.

Passing `true` as the second argument calls `throttle_with_redis()`, switching the `throttle` alias to Redis for API and other routes. A subsequent call with `false` does not undo that switch.

In the default API group, stateful session middleware enabled by `stateful_api()` runs first, followed by throttling and `SubstituteBindings`. Explicitly replacing the group with `group("api", ...)` takes precedence over `throttle_api`, regardless of call order.

## Append to an existing group {#append-existing-group}

During route registration, including a Provider's `load_routes_from` callback, use `Route::push_middleware_to_group` to append to an existing group without replacing its native Cookie, Session or priority configuration. A missing group is created; repeating the same named entry or the same instance does not add a duplicate. `Router::push_middleware_to_group` is also available when a group callback already holds the router. Registration errors are returned normally. Group exclusions and resolved route metadata include these entries.

```rust
use openrust::{routing::MiddlewareEntry, support::facades::Route};

Route::push_middleware_to_group("web", MiddlewareEntry::named("auth.session"))?;
```

## Edit the application middleware stacks {#edit-application-middleware}

Use `middleware.trust_only_hosts(["shop.example.com", "*.partner.test"])` for literal names. Matching ignores case and ports. `*.partner.test` accepts subdomains but not `partner.test` itself. An empty list rejects all hosts. The default `TrustHosts` policy uses `APP_URL` and its subdomains. Host checks are skipped in `local` and `testing`. Keep using `trust_hosts(patterns, subdomains)` for regular expressions.

The global `openrust::http::middleware::SecurityHeaders` middleware supplies `X-Frame-Options: SAMEORIGIN` and `X-Content-Type-Options: nosniff` when absent, including on error responses. Explicit headers such as `X-Frame-Options: DENY` win. To apply these defaults only to the Web group, use `middleware.remove::<SecurityHeaders>().web(|web| { web.prepend(SecurityHeaders); });`.

Use `MiddlewareConfig::remove::<M>()` or `replace(...)` inside `with_middleware` to edit matching entries in the global, Web, and API stacks. Use the same methods inside `web` or `api` to edit just that group. A replacement uses the first matching position in each stack and removes the other matches. For `contains` and `remove`, you can name a Tower layer by its type or by `Layer<L>`. To edit the contents of a custom named group, edit its registration.

Use `insert_before::<M>(...)` or `insert_after::<M>(...)` to place middleware next to a type in the global stack. Use `replace_global::<M>((first, second))` to replace that type with a tuple of middleware in the given order. An absent type leaves the stack as it is. To surround a replacement, call `replace_global` first, then insert before or after the same type. Repeated before calls put the latest items first, and repeated after calls put the latest items last.

`TrimStrings::except` keeps the default password exceptions and adds the given paths. Use `trim.extend_exceptions(paths)` on an existing instance. Trimming removes only leading and trailing Unicode whitespace and NUL characters.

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

## Method spoofing {#spoof-methods}

The global `SpoofMethods` middleware allows a POST form to select PUT, PATCH, or DELETE before routing. Use a hidden `_method` field or set `X-HTTP-Method-Override` in a client. A text header takes precedence. The original transport method remains available through `get_real_method()`.

```html
<form method="post" action="/reports/1">
    <input type="hidden" name="_method" value="PATCH">
</form>
```

For multipart forms, place `_method` before the first file. For URL-encoded forms without a declared length or larger than the global buffered-body budget, use the header or query parameter. Use `MethodOverride::new` only when an application needs an explicit policy.

## Tower layers {#tower-layers}

Use `MiddlewareGroup::apply_to_router(router)` to run middleware before Axum matches a route, including misses. Pass concrete instances to standalone groups. Unresolved names and uninitialized stateful API middleware cause a panic during assembly. For native Tower middleware, implement `openrust::http::Around`, wrap it in `AroundLayer`, and forward requests with `call_next(next, request).await`.

Reusing a configured Web or API group preserves its default entries and edits. Regular routes resolve names during application assembly. Standalone routers expand nested groups from the configuration available at the time of the call and reject circular references.

Wrap an infallible Tower layer with `openrust::http::layer` to apply it to a route, route group, resource action, or the application's global stack. Register global layers in `with_middleware` with `prepend` or `append`. They also wrap routing error responses. GET and HEAD health probes bypass the global stack. When a layer forwards the native HTTP request, the handler runs in the same application. Use the layer type with `without_middleware_type` to exclude an inherited route layer.

A layer can call its inner service again after a response, for example with Tower’s `RetryLayer`. The retry policy supplies a fresh body for each replay. Global and route layers can also call their inner service concurrently. Each call has its own request and session state. The response selected by the layer carries that call’s state and queued cookies back to outer middleware. The selected branch’s session writes and invalidations take effect when the layer returns its response. With session blocking enabled, branches of the same incoming request share the lock for a given session until the selected branch finishes writing.

A layer receives the prepared file response, including byte-range headers, or the rendered error when the file is unavailable. A streaming response still supplies its body in chunks.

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

## Request body limits {#request-body-limits}

Use `LimitBody` for ordinary bodies and the combined bytes of multipart text fields. Use `LimitUploads` for the whole multipart body, including files and boundaries. Limits set on a route take precedence over its group and global middleware. A declared length over the effective limit produces HTTP 413 before route middleware runs. Bodies without a declared length are checked while being read.

For JSON, the combined byte length of object keys and array indexes, including their parent paths, can be at most ten times the effective `LimitBody`. Exceeding this budget returns HTTP 413. `LimitBody::none()` also removes this budget. `TrimStrings` and `ConvertEmptyStringsToNull` use the same route policy when normalizing JSON.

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

Both types accept `bytes(..)` for an exact limit or `none()` to remove that limit. Add a global setting with `Arc::new(...)` in the middleware configuration. The defaults are 2 MiB for ordinary bodies and 16 MiB for multipart bodies. Registered signed local uploads also use the upload budget. Set `APP_REQUEST_BODY_LIMIT` to apply a custom application-wide fallback in bytes.

## Handler timeouts {#handler-timeouts}

Handlers have 30 seconds to return a response by default. When this deadline expires, the framework drops the handler future, reports a `TimedOut` error, and sends HTTP 503. The clock starts at the handler, and a response stream can continue after the handler returns.

Configure the deadline with `Timeout::after`. The route setting takes precedence over its group, followed by the global middleware setting. Use `Timeout::none()` on a route that needs to wait indefinitely.

```rust
use openrust::{http::middleware::Timeout, support::facades::Route, time::ToSpan};

Route::get_with("/reports/export", export_report, |route| {
    route.middleware(Timeout::after(2.minutes()));
    Ok(())
})?;
```

Use `TimedOut::after()` in an exception reporting callback to read the configured standard-library duration. To set the global timeout, pass `Arc::new(Timeout::after(duration))` to the application middleware configuration.
