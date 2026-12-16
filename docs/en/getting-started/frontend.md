# Frontend

## Support status {#support-status}

The default application uses Blade and API routes. Run `cargo run --locked --features inertia` or select `inertia` during interactive `install:init` and rebuild. The `install:full` preset includes it. The framework adds an adapter to the Web group unless you register your own Inertia middleware. With the feature disabled, no frontend installation is required and the starter skips Inertia environment settings.

The default Blade page runs without Node. To build the CSS bundle, run `npm ci`, `npm run types:check` and `npm run build` at the project root. React and Inertia use a separate lockfile. For `resources/js/app.tsx`, run `npm ci`, `npm --prefix resources/js ci`, `npm run types:inertia` and `npm run build:inertia` at the root. Both builds write to `public/build`. Deploy the build for your chosen page.

Run `npm run dev` to start the HTTP server, queue worker, and Vite together. The server and worker restart when application source, `.env`, Cargo files, migrations, or schema dumps change. Run the application's migrations before starting a database-backed worker. Run `npm run dev:inertia` to start the Inertia Vite server. For example, use it alongside `cargo run --locked --features inertia` and set `INERTIA_HOME=true` in `.env` to use the included `Welcome` page at `/`.

The welcome card displays the bundled framework version and links to the project source, documentation, and deployment guide. The links use translated guides where available and English otherwise. The artwork follows the browser’s reduced-motion preference.

With `INERTIA_HOME=true`, the skeleton also uses `resources/js/pages/Error.tsx` for Web errors, including unmatched pages. The response preserves the HTTP error status. API errors continue to use JSON.

The application’s Inertia middleware shares `name` from `APP_NAME` and `status` from the current session with Web pages. Flash a string under the `status` key to pass a one-request message to the next page. Pages receive `null` when there is no string status.

## Available entry points {#available-entry-points}

See [Views](../the-basics/views.md) for Blade and [Asset Bundling / Vite](../the-basics/vite.md) for asset manifests and development-server integration.

## Inertia pages {#inertia-pages}

Define the following handler and call `register` from your Web route registration. The route uses the Web group’s Inertia middleware and browser session.

```rust
use openrust::{
    head::{self, Head},
    inertia::{self, Page, props},
    routing::RoutingError,
    support::facades::Route,
};

async fn index() -> Page {
    head::merge(Head::new().title_template("%s").title("Example"));
    inertia::render("Pages/Index", props! { name => "Ada" })
}

pub fn register() -> Result<(), RoutingError> {
    Route::get("/pages", index)?;
    Ok(())
}
```

Put `{!! $inertia_head !!}` in the document head and `{!! $inertia !!}` in the body of `resources/views/app.blade.html`. The adapter renders that root view on the first visit and sends page JSON to Inertia clients on subsequent requests. The default asset version comes from the Vite manifest hash. Tests can inspect either response with `response.assert_inertia().component("Pages/Index").equals("name", "Ada")`.

The root Blade layout uses the active Web request, including query parameters and flashed input. Use `@csrf` when the layout includes a regular HTML form.

Implement `Middleware::share` with `&Request` for shared props. A custom `Middleware::root_view` returns `Result<Html, HttpError>` and can use `RootPage::body`, `RootPage::head` and `RootPage::view`. The body and head are trusted `Html` values and also render through ordinary Blade echo tags.

To customize shared props or the root view, implement `openrust::inertia::Middleware` on your own `HandleInertiaRequests` in an Inertia-enabled project. Register it with `web.append(openrust::inertia::middleware(HandleInertiaRequests))` in `bootstrap/app.rs`. This replaces the automatic adapter and keeps the Web group’s session and CSRF middleware.

Inertia middleware can register a callback with `Config::observe_page` inside `Middleware::configure`. It receives the resolved page object for the initial HTML response and later Inertia responses, including the props selected for a partial reload.

## Direct pages and prop modifiers {#page-props}

Use `Router::inertia` for GET and HEAD pages that need only shared props. To control how props are included, use `always` for every response, `once` for a value the client can reuse, and `deep_merge` for a nested value that should merge on partial reloads. Use `null` to send an explicit null.

```rust
use openrust::{
    inertia::{self, Page, props},
    routing::{Router, RoutingError},
};

pub fn extra_pages(router: &mut Router) -> Result<(), RoutingError> {
    router.inertia("/about", "Pages/About")?;
    router.get("/dashboard", dashboard);
    Ok(())
}

async fn dashboard() -> Page {
    inertia::render("Pages/Dashboard", props! {
        alerts => inertia::always(5),
        name => inertia::once(|| async { "Ada" }),
        layout => inertia::deep_merge(serde_json::json!({"columns": 2})),
        note => inertia::null(),
    })
}
```

### Composing a page response {#compose-page-response}

Use `Response::new` to combine a page with a status code and headers. The Inertia middleware still resolves asynchronous props and selects HTML or protocol JSON.

```rust
use openrust::{
    http::{Response, StatusCode},
    inertia::{self, props},
};

fn queued_report() -> Response {
    Response::new((
        StatusCode::ACCEPTED,
        [("cache-control", "no-store"), ("x-report-state", "queued")],
        inertia::render("Reports/Queued", props! { ready => false }),
    ))
}
```

## Infinite scroll {#infinite-scroll}

Pass a native paginator to `inertia::scroll`. Use `scroll_with` if loading the page should wait until the prop is requested. Length-aware, simple, and cursor pagination retain their query parameter names and supply the previous and next page markers to the client.

```rust
use openrust::{
    inertia::{self, Page, props},
    pagination::Paginator,
};

pub fn directory(users: Paginator<String>) -> Page {
    inertia::render("Pages/Directory", props! {
        users => inertia::scroll(users),
    })
}
```

## Live props {#live-props}

`inertia::on(&event)` subscribes to all channels returned by `Broadcast::broadcast_on`, using the runtime event name. Channel errors propagate, and an empty channel list is an error. `on_channel` uses the derived name without constructing an event. Legacy `ShouldBroadcast` events can still implement `BroadcastName` for `on_channel`.

Replace explicit `inertia::on::<OrderUpdated>(&event)` calls with `inertia::on(&event)` so the event determines the error type. For local development, configure the Reverb connection, run `./artisan reverb:start`, and configure the frontend to reload the matching props when the event arrives.

```rust
use openrust::{
    broadcast::Channel,
    event::Event,
    inertia::{self, Page, props},
};

#[derive(Event)]
#[event(broadcast(private = "orders", name = "order.updated"))]
pub struct OrderUpdated;

pub fn orders() -> openrust::Result<Page> {
    Ok(inertia::render("Orders/Show", props! {
        order => inertia::live("shipped", inertia::on(&OrderUpdated)?),
        metrics => inertia::lazy(|| async { 42 })
            .live(inertia::on_channel::<OrderUpdated>(Channel::private("orders")?)),
    }))
}
```

### Push new prop values {#broadcast-prop-values}

Implement `ShouldBroadcast::broadcast_props` to send updated property values with an event. The client applies values for matching live props without an extra HTTP request. An empty map leaves the event payload unchanged and the client uses its normal partial reload. Every subscriber on a channel receives the same payload. Use Inertia 3.11 or later and configure its `live` transport, such as `live: echo()` with Reverb.

```rust
use openrust::{
    broadcasting::{BroadcastChannel, BroadcastPayload, BroadcastResult},
    contracts::{broadcasting::ShouldBroadcast, events::Event},
};
use serde_json::json;

pub struct OrderStatus {
    pub status: Option<&'static str>,
}

impl Event for OrderStatus {
    fn name(&self) -> &str {
        "OrderStatus"
    }
}

impl ShouldBroadcast for OrderStatus {
    fn broadcast_on(&self) -> Vec<BroadcastChannel> {
        vec!["orders".into()]
    }

    fn broadcast_props(&self) -> BroadcastResult<BroadcastPayload> {
        Ok(self.status.into_iter().map(|status| ("order".into(), json!(status))).collect())
    }
}
```

## Validation errors {#validation-errors}

Use the normal Web validation pipeline for form requests. Redirected validation errors become the Inertia page’s `errors` prop. Incoming `X-Inertia-Error-Bag` can scope the default bag, and named form bags retain their names. The default sends the first message per field. Use `config.all_errors(true)` in `Middleware::configure` to receive every message.

```rust
use openrust::http::{HttpError, Response};

pub async fn reject_duplicate_email() -> Result<Response, HttpError> {
    openrust::invalid!(email => "This email is already registered.");
}
```

## Exception pages {#error-pages}

Return a component from `Middleware::error_page` to use it for errors on routes that run the Inertia middleware. The page keeps the HTTP status and receives an `error` prop with its `status` and `message`. A Web fallback registered with the same middleware also covers unmatched URLs. JSON errors and debug pages keep the application’s existing exception policy.

```rust
impl Middleware for Pages {
    fn error_page(&self) -> Option<&str> {
        Some("Pages/Error")
    }
}
```

Custom exception renderers can call `request.inertia()` to render a different component. A route handler can also take `Inertia` as a typed argument.

### Errors from deferred props {#prop-errors}

A fallible prop can return `openrust::Result<T>`. The exception handler keeps the error status and headers when it builds the error page. Diagnostic context on the error stays in the reporting and debug path.

```rust
use openrust::{
    Error, Result,
    inertia::{self, props, Page},
};

async fn load_report() -> Result<String> {
    Err(Error::new(410, std::io::Error::other("The report is archived."))
        .context("report lookup")
        .with_header("x-report-state", "archived"))
}

async fn archived_report() -> Page {
    inertia::render("Reports/Show", props! {
        report => inertia::try_lazy(load_report),
    })
}
```

## Redirects and history {#inertia-navigation}

Use `inertia::location` for a full browser navigation. An Inertia request receives HTTP 409 and `X-Inertia-Location`; a normal browser request receives a 302 redirect. Before a redirect, `clear_history`, `preserve_fragment` and flash data carry to the next page through the Web session. `encrypt_history` sets the current page’s policy and a page-level setting takes precedence. Register `expired` with `exceptions.render_async::<TokenMismatch>(expired)` inside `with_exceptions` to return a 303 and a one-time session notice for an Inertia CSRF failure. Expose that notice through `Middleware::share` as `props.status`.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Redirect, Request, Response, StatusCode, middleware::TokenMismatch},
    routing::RedirectOptions,
    support::facades::Redirect as RedirectFacade,
    inertia,
};

pub fn checkout() -> Result<Response, HttpError> {
    inertia::location("https://checkout.example/pay")
}

pub fn finish() -> Result<Redirect, HttpError> {
    inertia::clear_history()?;
    inertia::preserve_fragment()?;
    inertia::flash("notice", "saved")?;
    Ok(Redirect::to("/complete"))
}

pub fn expired<'a>(
    _: &'a TokenMismatch,
    request: &'a mut Request,
) -> HttpFuture<'a, Result<Option<Response>, HttpError>> {
    Box::pin(async move {
        if !request.headers().contains_key("x-inertia") {
            return Ok(None);
        }
        let options = RedirectOptions {
            status: StatusCode::SEE_OTHER,
            ..Default::default()
        };
        let redirect = RedirectFacade::back(request, Some("/complete"), options)?
            .with(request, "status", serde_json::json!("Please try again."))?;
        Ok(Some(redirect.into()))
    })
}
```

`Inertia::back()` and `back_with_errors()` use a same-origin `Referer` first, followed by the previous page from the session and then `/`. OpenRust uses the same order for empty `200` Inertia responses that it converts into redirects.

The asset version and the root view use the same Vite build manifest. The standard `public/build/.vite/manifest.json` path is checked first, with the plugin’s `public/build/manifest.json` as a fallback. In production, successfully loaded manifests are reused until restart. With `APP_DEBUG=true`, rebuilding the manifest reloads its entries and version, so a client holding the previous version receives a full-page reload.

## Inertia DevTools {#inertia-devtools}

Set `INERTIA_DEVTOOLS_ENABLED=true` in `.env` and restart the application. Open the app on `localhost` or `127.0.0.1` with the Inertia DevTools browser extension installed. Recording requires `APP_ENV=local` and a loopback connection. The recorder keeps up to 128 entries in memory for ten minutes. It captures resolved page props, status and route metadata with sensitive props redacted. It omits request bodies and credential headers.

## Testing a page {#inertia-page-testing}

Pass a page from `response.assert_inertia()` to the assertions below. `scope`, `first`, and `each` work inside nested data. An assertion scope checks for extra keys unless it ends with `etc()`. `load_deferred_groups` reuses the original test request context and requests just the specified group.

```rust
pub async fn assert_delivery(page: &openrust::inertia::AssertablePage) {
    page.component("Pages/Delivery")
        .has_any(&["records", "totals"])
        .scope("records", |records| {
            records
                .has_count_in("data", 1..=2)
                .contains("recent", 2)
                .each("data", |row| row.satisfies("id", |id: u64| id > 0).etc())
                .etc()
        })
        .first("records.data", |row| row.equals("title", "Arrival").etc())
        .deferred("summary", &["totals"])
        .deferred("sidebar", &["tasks"])
        .flash("ready", true)
        .has_flash("ready")
        .missing_flash("other");

    let deferred = page.load_deferred_groups(&["sidebar"]).await;
    deferred.equals("tasks", 2).missing("totals").missing("records");
}
```

## Server-side rendering {#server-side-rendering}

Set `INERTIA_SSR=true` to enable server-side rendering. During `npm run dev:inertia`, the adapter uses the development server’s `/__inertia_ssr` endpoint while the Vite hot file exists. If WSL misses file changes on a mounted Windows drive, run `CHOKIDAR_USEPOLLING=1 npm run dev:inertia` from the WSL shell. For deployment, run `npm run build:ssr` to generate both `public/build` and `bootstrap/ssr/app.js`, then run `npm run ssr` alongside the application. The default production renderer listens at `127.0.0.1:13714`. A missing bundle, unreachable renderer or failed render falls back to the normal browser-rendered page.

## Scope {#scope}

The application skeleton includes a React starter. Follow your client’s installation and configuration instructions when using another frontend. The framework integration covers root views, shared and optional props, partial reloads, version negotiation, redirects, and session flash.
