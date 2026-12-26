# Request Lifecycle

The Tokio entry point passes `app::configure().try_create()` to `openrust::foundation::run_application`. The framework selects the entry point before creating the application. With no arguments it calls `Application::start()` for HTTP. With `artisan` as the first argument it calls [`Application::handle_command`](../digging-deeper/artisan.md).

In `bootstrap/app.rs`, `app::configure()` starts with `Application::configure()` and returns an `openrust::foundation::ApplicationBuilder`. Call `app::create()` for an application or use `try_create()` to propagate assembly errors to the process entry point. An independent host can specify its root with `Application::configure_at(base_path)`. Boot loads environment variables and configuration, runs every eager provider’s `register` before their `boot` hooks, and registers shared routes. Process environment variables take precedence over the environment file.

An absolute `APP_BASE_PATH` in the process environment takes precedence. Otherwise, source builds use the application crate directory recorded at build time, including when you run `cargo run --release`. Builds with the `standalone` feature use the executable’s directory as the application root. HTTP and Artisan both read `.env` from the selected root, regardless of the working directory.

Build with `cargo build --release --locked --features standalone` and place `target/release/main` (`target/release/main.exe` on Windows) in the deployment root. Include `resources/views/welcome.blade.html` at that relative path. The deployment directory can then be moved as a unit. For a deployment that keeps the executable outside the application root, set `APP_BASE_PATH` to that root’s absolute path. Include the contents of `public/` at the same relative path. With the default public disk mount, include any public storage files under `storage/app/public/` or at the configured location.

The HTTP kernel configures middleware when it is created and resolves each route’s middleware stack after boot. It completes both steps before binding the listener. The Console Kernel boots the same application and then registers commands.

The HTTP kernel runs [middleware](../the-basics/middleware.md) and dispatches the request through the framework [router](../the-basics/routing.md). The `home` route handles `GET /` with `HomeController::index`. Set `APP_HOME_URL` to configure `app.home_url` and send visitors to a valid path or absolute HTTP(S) URL. The redirect appends the original query after any configured query and before any fragment. `APP_HOME_URL` defaults to an empty string. If it is unset or blank, or if the target is invalid or redirects back to the current page, `HomeController::welcome` renders `resources/views/welcome.blade.html` directly on `/`. The Blade view reads the application name and version with `config()` and the current application language with `app()->currentLocale()`. Editing the template takes effect on the next request.

`bootstrap/mod.rs` calls `openrust::application_defaults!(crate)` to bind the source root, configuration loader, packages, providers, service discovery and seeders. `Application::configure()` uses these defaults. Use `configure_at(path)` for an independent host. The default application declares its migration list in `bootstrap/app.rs` with `openrust::db::migrations!(fn migrations = "database/migrations");`.

The default application loads Web, API and channel routes and the health path through `with_routing(|routing, _| { … })` in `bootstrap/app.rs`. Web routes use the [default Web middleware group](../the-basics/middleware.md). After providers register, the application discovers `#[command]` and `#[schedule::tasks]` in compiled modules. The default `routes/channels.rs` declares the private `default-channel` for authenticated users. Configure a broadcast driver to authorize subscriptions. Install gRPC separately. The `/up` handler returns `200 OK` after the application boots.


When routing or middleware returns an HTTP error, the kernel applies the [exception rendering policy](../the-basics/errors.md#rendering-exceptions-as-json) declared in `bootstrap/app.rs`.

Deferred providers are loaded by first service resolution. The Console Kernel loads all remaining deferred providers before command registration; the HTTP kernel leaves unused providers deferred. See [deferred providers](providers.md#deferred-providers) for ordering and asynchronous resolution.

## Startup Configuration and Service Initialization

The synchronous `create()` and `try_create()` methods select the environment and finalize startup configuration on the calling thread. For an Artisan process, OpenRust reads `--env` before creating the application. Package defaults belong in `ServiceProvider::config`. The hook runs in provider order for a fresh configuration, with application overrides taking precedence through `merge_startup_config`. A configuration cache supplies the already resolved values.

The `with_auth`, `with_routing`, and `with_middleware` callbacks run against this configuration in declaration order. They can capture `Rc` because they finish before the application is shared with another thread. Keep I/O and service binding initialization in the asynchronous `register` and `boot` hooks. Configuration changed during those hooks does not rerun startup callbacks. When building an embedded application with a specific environment, select it before creating the application.

## Serve the application with Axum {#serve-with-axum}

Use `Application::into_router()` to serve an OpenRust application from your own Axum listener. The first request boots the HTTP kernel. You can call `app.boot().await` before converting the application to surface provider or configuration errors before listening. The HTTP kernel still runs the application's routes and middleware. Your server manages its listener, connection timeouts, and shutdown.

If startup fails, the configured health endpoint responds with 503 to GET and HEAD requests. Other requests receive 500. The server log records the startup error. When a lifecycle callback fails during Artisan startup, the command reports the cause on standard error. A panic includes its source location when available.

```rust
let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
axum::serve(listener, app.into_router()).await?;
```

## Request completion events {#request-handled}

After middleware completes or an exception is rendered, the HTTP kernel dispatches `openrust::foundation::http::events::RequestHandled` in the application scope. Register listeners through the existing `Event::listen` or `Event::listen_class` API using `OpenRust\Foundation\Http\Events\RequestHandled`. The event contains `request` and `response` metadata (`RequestParts` / `ResponseParts`), a detached `attributes` map, `route_name`, and a monotonic `duration: Duration`. `response_content` contains shared bytes when a response was already buffered by JSON/text construction or `Response::set_content`; `Response::get_content` exposes that known content. Opaque bodies and streams yield `None`. Observation does not read or buffer a body: streamed responses remain streamed. The event observes response generation, before transport sends the body; it does not measure completed downloads. A cancelled request that has not produced a response does not emit it.

`RequestHandled.request_started_at` is the request start time in Unix milliseconds (`i64`), captured before middleware and error rendering. Its `duration` uses a monotonic clock; use the start timestamp directly for time-window membership.
