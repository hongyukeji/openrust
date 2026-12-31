# Session

Use `SESSION_DRIVER=memory` for process-local sessions. Cloning `session::MemoryStore` shares its records, while separate instances are isolated. Reads and garbage collection use the application clock. Data is lost when the process exits.

Implement `session::SessionStore` and register a factory with `registrar.sessions().extend("custom", async |app| { ... })`. Set `SESSION_DRIVER=custom`. The application shares the store after successful initialization. Each write receives the request identity and lifetime. For `Write::Existing`, update only a record that still exists so a concurrent logout cannot be undone.

A missing server-side record starts a new session with a fresh ID. If a record exists but its payload cannot be decrypted, the session keeps the ID, discards all attributes and generates a new CSRF token. Storage read errors still propagate.

`SESSION_DRIVER=memory` uses the same process-local session storage as `array`. It does not share sessions across processes or persist them across restarts. Built-in and custom driver names are matched without regard to ASCII case. The application lowercases ASCII letters in `SESSION_DRIVER` before caching its configuration. The installer uses the same matching rule for the session drivers it supports. An unregistered driver returns `StartupError::Session` during boot.

## Configuration

The `session` configuration section uses named fields in an object. Arrays are rejected during application startup.

Use `SESSION_DRIVER=database` to persist sessions in the configured database and `sessions` table. Apply the application migration before serving session-backed routes. The `array` driver keeps data in the current application process. Set `SESSION_ENCRYPT=true` to encrypt the stored payload.

For the built-in database driver, `SESSION_TABLE` accepts a table name or `schema.table`. Each part must start with an ASCII letter or underscore and may then contain ASCII letters, digits and underscores. An invalid name causes `StartupError::Session` at startup. Before upgrading, rename any existing table with an invalid name in a migration and update `SESSION_TABLE` to match.

When an authentication guard is configured, the database driver writes the selected guard's user ID to `user_id` when the request ends. Guest requests write `NULL`. A custom session table must use a `user_id` column type that fits the application's user identifiers.

Use `SESSION_DRIVER=file` to keep sessions in `storage/framework/sessions`. Set `session.files` in application configuration to use another directory. The `native` driver is an alias for `file`. Use `SESSION_DRIVER=null` to expose session state for the current request and discard it when the request ends.

Use `SESSION_DRIVER=redis`, `memcached`, or `dynamodb` to store sessions in a cache backend. `SESSION_STORE` selects a named cache store and defaults to the driver name. For Redis, `SESSION_CONNECTION` selects a named Redis connection and defaults to `default`. The `session.prefix` configuration can override the Redis cache prefix for sessions. Session settings are applied to a dedicated Redis repository, so the ordinary cache keeps its own connection and prefix. The backend expires payloads after `SESSION_LIFETIME` minutes.

The built-in Redis backend requires the `redis` Cargo feature. If the feature is disabled, the application returns `StartupError::Session` during startup unless a custom session driver or cache driver is registered under `redis`.

`SESSION_DRIVER=cookie` stores `id`, `data` and `expires` in one encrypted session cookie. Keep `EncryptCookies` enabled for that name. Older two-cookie sessions are discarded. `SESSION_EXPIRE_ON_CLOSE` does not remove the payload expiry. The 4096-byte browser limit applies to the encoded `name=ciphertext` pair, excluding attributes. Oversized sessions fail in debug mode or the `testing` environment. Otherwise the application reports the error and sends the response, but the browser may keep the previous session. A copied cookie can be replayed until expiry. Session blocking requires a server-side driver.

The default `web` group starts the session before the handler when a session driver is configured. For custom groups, place `EncryptCookies` before `StartSession`. The Cookie driver also needs `AddQueuedCookiesToResponse` between them.

## Clearing expired sessions {#clearing-expired-sessions}

The database, file, and array drivers measure idle time with the application clock. A session is still readable exactly at `SESSION_LIFETIME` and becomes eligible for collection after that point. The database records activity in whole seconds. An encrypted session cookie expires at the start of its `expires` second. Use `travel_to` and `travel` to exercise these boundaries in tests.

Database session IDs are case-sensitive. Even if the database uses a case-insensitive unique index, a different ID cannot read, overwrite, or delete the original session. Creating a session with a conflicting ID returns a storage error.

```sh
./artisan session:garbage-collect
```

`StartSession` applies `session.lottery` only after saving the session. Precognitive requests skip automatic cleanup. If cleanup fails, the application logs a warning and keeps the response. The manual command reports failures directly.

The command immediately clears expired sessions from the configured database table or file directory and reports the number removed. It uses the configured lifetime and leaves active sessions in place. Cache drivers such as Redis expire records through their backend, so the command reports that no manual cleanup is needed. Custom session drivers require their own maintenance entry point.

## Interacting with the Session

A route stack with `EncryptCookies` followed by `StartSession` exposes the loaded store through `request.session()` and `request.session_mut()`. The middleware saves the store and attaches the session cookie after the route returns. Import the `Session` trait to use the store methods.

```rust
use openrust::{
    contracts::session::Session,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
};

fn remember(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let session = request.session_mut()?;
        session.put("profile.name", "Ada".into())?;
        session.flash("message", "Saved".into())?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}
```

`only` selects top-level keys. `except` removes keys or dotted paths from a copy. `exists` and `missing` distinguish an explicitly null value from an absent key, while `has` and `has_any` require a non-null value. Use `remember` with a fallible closure to compute and store a value only when the key is absent or null.

Use `push` to append to an array or associative array. `increment` and `decrement` take an explicit integer amount and return the new JSON value. An invalid input returns an error and preserves the original entry.

Use `put_many` to set multiple keys, including dotted paths. `replace` updates the supplied keys and keeps the other attributes. Use `has_old_input(Some(key))` to check for a non-null flashed field, or `has_old_input(None)` to check whether the old input bag has any entries.

## Typed session argument {#typed-session-argument}

Capture the context inside `request.with_container(...)` and await child tasks using `Context::scope` before returning. They can access the session through `Session::of` during that borrow. An expired context cannot access a later borrow.

Authentication extensions can import `openrust::session::SessionInternals`. `Session::of(&context)` requires a matching active request with a borrowable session. `destroy_other_sessions` schedules cleanup after a successful save on supported stores. It does not verify credentials; application code should use the authentication guard.

For in-process requests, insert `openrust::session::SessionSeed(values)` into the request extensions. `openrust::session::StartSession` consumes this JSON map after loading the session. The values are saved like ordinary session data. Never populate the map from untrusted headers or form fields.

Accept `openrust::session::Session` in a handler on a route that starts a session, such as the `web` group. The handler, its cloned session handles, and the `openrust::support::facades::Session` facade all access the same session. A route without session middleware returns 500 before invoking the handler. Import the facade from `support::facades` for static calls.

```rust
use openrust::{http::HttpError, session::Session};

pub async fn show(session: Session) -> Result<String, HttpError> {
    Ok(session.get::<String>("cart.item").unwrap_or_default())
}
```

Typed session reads return values or `Option`; writes such as `put` and `flash` return `()`. On failure these methods log the error and return the default value. For authorization or explicit error handling use `try_get`, `try_put` and the other `try_*` methods. Call `session.regenerate()?` to keep the data or `session.invalidate()?` to clear it. Both rotate the ID and CSRF token immediately. When saving, the driver removes only the original ID, even after multiple rotations. If an array already exists, writing at its next index appends the item, and forgetting an index leaves `null` at that position.

For a matched GET navigation, `StartSession` captures the URL and query string before downstream middleware can rewrite them. It updates `session.previous_url()` after the response returns. AJAX, prefetch, and confirmed precognitive requests do not replace the previous page.

Use `openrust::session::csrf_token()?` to read the current token and `openrust::session::csrf_field()?` to generate an escaped hidden `_token` input. Both require an active session. After rotating the session, call the helper again to get the new token.

## Flash Data

Reserve `_flash` for the session store. If a stored list of flash keys contains a non-string value, the store ignores that entire list instead of expiring a subset of the keys.

`Redirect::with`, `with_input` and `with_errors` attach data to the redirect. `StartSession` saves it when the response returns. Middleware inside `StartSession` that replaces the response must transfer the `openrust::session::Flash` extension to retain those values.

`flash` makes a value available immediately and on the next request. Use `keep` for selected keys or `reflash` for all flash data to retain it for another request.

## Regenerating the Session ID

`regenerate(true)` removes the previous ID from storage, preserves attributes and rotates the CSRF token. Use `invalidate()` to clear attributes and rotate the ID.

When the session cookie points to an expired or missing record, the next HTTP request starts a fresh session with a new ID and CSRF token. A valid stored session keeps its ID even if its attributes are empty.

When a request loads a session from the database, file, array, or Redis driver, its save updates the existing record. If that record has since been removed, the save leaves it absent. A request that starts a new session or regenerates its ID can create a record. Custom drivers can implement `SessionHandler::write_with_mode` to apply the same condition atomically for `Write::Existing`.

## Session Cache {#session-cache}

The application skeleton already defines the `session` store in `config/cache.rs`. If you replace the cache configuration, keep a `cache.stores.session` entry with `driver: "session"`.

Use `request.session()?.cache()?` on a route that starts a session. It resolves the same repository as `Cache::store(Some("session"))`. Entries follow the active session and support the usual cache operations and TTLs. `flush()` clears that cache namespace while preserving ordinary session attributes and other cache namespaces. Regenerating the ID preserves cached values, and invalidating the session clears them.

```rust
use openrust::{
    cache::Ttl,
    contracts::cache::Repository as _,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
};

fn cache_banner(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let cache = request.session()?.cache()?;
        cache.put("dashboard.banner", &"ready".into(), Some(Ttl::Seconds(300))).await?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}
```

`SESSION_CACHE_KEY` selects the namespace and defaults to `_cache`. The session driver persists the entries along with session data. Cache operations require an active HTTP session, so `./artisan cache:clear session` cannot clear these entries. For requests that must serialize writes to the same session, use session blocking with a lock-capable store.

## Session Blocking

By default, requests using the same session can run concurrently. Call `block(lock_seconds, wait_seconds)` when registering a session route to serialize requests that use the same session ID.

```rust
use openrust::support::facades::Route;

Route::get_with("/profile", remember, |route| {
    route.block(10, 10);
    Ok(())
})?;
```

The first argument is the lock lifetime and the second is the maximum time to wait for a held lock. The middleware acquires the lock before reading the session and releases it after saving it. A lock timeout goes through the exception handler and returns HTTP 500 by default.

Set `SESSION_BLOCK=true` to apply blocking to every route that starts a session. Configure the defaults with `SESSION_BLOCK_LOCK_SECONDS` and `SESSION_BLOCK_WAIT_SECONDS` (both 10 seconds). A route's explicit settings override the defaults. `without_blocking()` clears the route-specific settings. When global blocking is enabled, the route still uses the global settings.

Set `SESSION_BLOCK_STORE` to a cache store that supports atomic locks, such as `redis`. The default cache store is used when this option is unset. Use a shared store across application processes. The `array` cache only coordinates requests within one process.

## Adding Custom Session Drivers

Implement `SessionHandler` to read, write, destroy and collect session records. The handler stores bytes supplied by the framework. Register a factory with `Session::extend` in a service provider's `boot` method. It receives the current container and request, and creates a handler for that request.

```rust
use std::time::Duration;
use openrust::{
    foundation::Application,
    http::HttpFuture,
    session::ArraySessionHandler,
    support::{ProviderResult, ServiceProvider, facades::Session},
};

struct AppSessionProvider;

impl ServiceProvider for AppSessionProvider {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            let storage = ArraySessionHandler::new(Duration::from_secs(120 * 60));
            Session::extend("app_memory", move |_, _| Ok(storage.clone()))?;
            Ok(())
        })
    }
}
```

Register this provider with the application and set `SESSION_DRIVER=app_memory`. The example keeps records in the application process. A shared backend can persist records across processes.

## Default cookie name

The default is `Str::slug(APP_NAME) + "-session"`: `My App` becomes `my-app-session`, while `ExampleStore` becomes `examplestore-session`. Upgrading changes the old default cookie name and makes existing browser sessions unavailable. Set `SESSION_COOKIE` explicitly to retain the old name. Cache and Redis prefixes use the same slug; set `CACHE_PREFIX` and `REDIS_PREFIX` explicitly to retain existing namespaces.


## Inspecting session configuration

`SessionManager::should_block()` reads `session.block`; `block_driver()` reads `session.block_store`. `default_route_block_lock_seconds()` and `default_route_block_wait_seconds()` return the configured lock and wait durations, each defaulting to 10 seconds. `get_session_config()` returns the configuration snapshot used when assembling this manager, including custom keys. Changes to the configuration repository after assembly do not update this snapshot.

## Session facade {#session-facade}

Import `support::facades::Session` to access the session already loaded for the current HTTP request. Reads, writes, flash data, old input, CSRF tokens, and ID rotation use the same Store as `StartSession`; middleware still persists it at the end of the request. Calls without an active request or configured session return an error instead of creating an empty session.

```rust
use openrust::{
    http::HttpError,
    support::facades::{Route, Session},
};

Route::get("/visits", || async {
    let visits = Session::increment("visits", 1)?;
    Session::flash("message", serde_json::json!("Saved"))?;
    Ok::<_, HttpError>(visits)
})?;
```

`get` returns `Option<Value>`. `get_or` applies its default only to a missing key; an explicit `null` remains `null`. `all`, `only`, and `except` return owned copies rather than references escaping the request borrow. `regenerate`, `migrate`, `invalidate`, `start`, and `save` are asynchronous. Handlers borrowing `&mut Request` should use that instance or lend it safely through `request.with_container(async { ... }).await` before calling the facade.

## Read-only database session metadata {#database-session-metadata}

For authorized account-management code, `SessionManager::database_handler()` creates a fresh native database handler using the configured connection, table and lifetime. It returns an error for other session drivers or a custom replacement registered under `database`.

`DatabaseSessionHandler::sessions_for(user_id)` reads unexpired candidates through the `user_id` index and returns their ID, IP address, User-Agent and Unix-second activity time, newest first. Treat them as candidates: a shared `user_id` does not establish the authenticated Guard or user identity.

Load each candidate with `SessionManager::read_database_session(&id).await?`. This uses native decryption and Store decoding without saving, refreshing activity, collecting garbage or replacing the current request's session. Invalid IDs are rejected; missing, expired or undecodable JSON sessions have no authenticated login attributes. Check `SessionGuard::session_belongs_to_user(config, guard, user, &attributes)?` before selecting a candidate. It requires the matching Guard login identity and current credential fingerprint; missing, forged or stale fingerprints fail.

These lower-level APIs return sensitive internal IDs and attributes to trusted server code. A public device response needs its own authorization and opaque identifiers; never serialize a complete session or expose its raw ID, CSRF token or login fingerprint. Device revocation and account-management routes are separate lifecycle operations.

## Conditional database session removal {#conditional-session-removal}

After authorization and excluding the current device, call `SessionManager::destroy_database_session_if(&id, user_id, matches).await?` to revoke one native database session. Pass a database value for `user_id` and a synchronous predicate that takes a reference to the decoded attributes. Check the Guard identity and fingerprint with `SessionGuard::session_belongs_to_user` and reject removal when `SessionGuard::session_has_other_guard(guard, attributes)` is true. Keep raw session IDs on the server.

Only a successful deletion returns `true`. An expired or missing session, a rejected predicate, a mismatched user index or a payload changed after verification returns `false`. This operation does not cancel requests already running or rotate remember tokens.

## Additional session identity policies {#session-identity-policies}

Register an application-owned asynchronous policy through `Auth::add_session_validator("device-policy", callback)?`. The callback receives the actual Guard name, resolved user and read-only native Store, and returns `AuthFuture<AuthResult<bool>>`. The normal password/credential checks still run. `false` rejects authentication with 401 and clears the resolved device state; an error propagates without a permissive fallback. The callback also runs for remember recovery before the session ID is regenerated, so it can inspect the original session.

Names make registration idempotent: replacing a name retains its registration position, different names run in order and stop on rejection or error. `Auth::remove_session_validator("device-policy")?` returns whether a policy was removed. Registration, replacement and removal affect only that application's AuthManager. Callbacks are cloned out of the registry before awaiting; a request retains its normal cached identity after successful resolution. This is an authentication boundary for new resolutions, not retroactive cancellation of executing requests.

The policy is applied to session Guards created by AuthManager. A low-level `SessionGuard::new` constructed directly has no application registry. No configured policy preserves native behavior. These hooks provide the connection point for durable device rules; applications must still implement authorized persistent state and transaction rules for revocation.

A custom policy rejection logs out only the affected Guard and preserves other Guards and unrelated session data. A native credential-fingerprint failure retains its existing full-session cleanup behavior.
