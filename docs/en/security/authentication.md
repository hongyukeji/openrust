# Authentication

Within an application request, handlers can extract `auth::guard::Auth<User>`, `auth::EmailVerification<User>` and `auth::Passwords<User>` directly or through `http::AxumParts<T>`. Cloning the guard shares the current request, not a snapshot of the user. Do not pass it to a background job. The login builders are exported as `auth::PendingAttempt` and `auth::PendingLogin`.

## Guards and User Providers

The `auth.guards` configuration selects a guard and its provider. The `session` guard uses the current web request’s session. Attach the `auth` middleware alias to protected routes and `guest` to routes for guests. Read the resolved identity with `Auth::guard(request, None)?.user().await?`. Each request has its own resolved identities and selected guard.

### Registering the session guard {#registering-the-session-guard}

Use `with_auth` on the application builder to select an Eloquent model for the session guard.

```rust
use openrust::model::Users;
use crate::app::models::User;

let builder = builder.with_auth(|auth, _config| {
    auth.session::<Users<User>>();
});
```

This configures the `web` guard and the `users` provider. It preserves other guards and provider options. An explicit default guard remains selected. By default, sessions issued by the typed guard are bound to the user’s current credential fingerprint. Enabling this on an existing application requires users with older unbound `web` sessions to sign in again.

### Registering a custom user provider {#registering-a-custom-user-provider}

Implement `auth::UserProvider` on a service in the application container and select it with `auth.session::<Members>()`. Its `User` can use the `Authenticatable` derive. On a matching session route, `Auth<U>` resolves the provider and reuses it within that request. Without a session, supply a matching request guard with `Authenticate::via`.

At startup, the framework collects duplicate page registrations and checks the marked GET routes with `auth::Pages::check_routes`. A reset link needs `{token}`; an email verification link needs both `{id}` and `{hash}`. Extensions can resolve `auth::Pages` from the container after route registration.

For a native user provider, resolve `auth::Registry` after route registration and call `registry.definition::<Member>()` to obtain its session definition. A different user type returns an error. `registry.pages` contains the marked pages.

`model::Users<User>` implements `auth::UserProvider` for a model that derives `Authenticatable`. It looks up logins by `email` or the field marked `#[auth(username)]`. Password and email verification updates run model hooks. Remember token updates only write the token. Use `auth::EloquentUserProvider::new` for explicit construction of the legacy provider.

With `#[auth(username)]` and `#[column("login_name")]` on `handle`, login queries use `login_name` and validation errors use `handle`. The authentication ID type must match the model key type. The derive also respects column mappings for the ID, email, password and remember token.

Return `Err(auth::unauthenticated())` to reject a guest. Browsers can redirect to the registered login page; JSON requests receive 401. `auth::signed(&encrypter, bytes, signature)` checks a full hexadecimal HMAC-SHA256 signature against the current and previous keys.

Session and remember-cookie fingerprints are signed using the current application key. Keep old keys in `app.previous_keys` during rotation. Users with legacy unsigned cookie digests or fingerprints computed from the literal base64 configuration string must sign in again.

If the stored session user no longer exists, the guard does not switch accounts using a remember cookie. A password change only renews a cookie that matched the same user, token and fingerprint before the change and whose token is still valid afterward.

`auth::UserProvider` and `auth::Provider<U>` return `openrust::Result`. Return `Ok(None)` for a missing user and propagate storage errors with `?`. Session users only need `auth::Authenticatable`. Session IDs may be strings, integers, JSON arrays or objects. For composite IDs, implement `auth::Authenticatable` manually and use a stable serialization. `Passwords<U>` and `EmailVerification<U>` do not require a separate legacy implementation. Derive `MustVerifyEmail` to enable verification. `attempt` and `validate` use `LOGIN_FIELD`. Users implementing only the legacy contract use `attempt_legacy`, `validate_legacy` and `login_legacy`.

```rust
use crate::app::auth::Members;

let builder = builder.with_auth(|auth, _| {
    auth.session::<Members>();
});
```

Use `find` to decide which users can resume a session, and `find_for_login` to decide which users can sign in. Store the password hash using the old credentials on the supplied user as the write condition, so a stale request cannot replace a newer password. The session guard uses the same provider to save remember tokens.

## Retrieving a typed user {#retrieving-a-typed-user}

Use `Authenticated<User>` when the handler requires a signed-in user. The current guard resolves the user before the handler runs. A guest gets the application's unauthenticated response. Use the model returned by your guard. A model mismatch is a server error.

```rust
use openrust::{auth::Authenticated, contracts::auth::Authenticatable};
use crate::app::models::User;

async fn profile(Authenticated(user): Authenticated<User>) -> String {
    format!("User {}", user.get_auth_identifier())
}
```

For `unique(..., ignore = user)`, model providers use the model's primary key. A custom `UserProvider` defaults to `id`; override `__id_column()` for another column. A request guard for the same user type uses that column too. A different request user type uses `id`.

After verifying a user, middleware can call `RequestUser::insert(request.extensions_mut(), user)` to set a request-only identity. `Authenticated<U>` and the read methods of `Auth<U>` share this identity without creating a session. The user can implement just `openrust::auth::Authenticatable`.

Route injection and `Auth::<U>::of(request.parts()).await?` share the current request's guard handle. When holding a mutable request, use `request.with_container(auth.id()).await?` to read the identity. Parts from a different request are rejected.

Within an OpenRust HTTP request, `AxumParts` can extract `Auth<U>`, `EmailVerification<U>`, and `Passwords<U>`. These extractors use the same request scope as native route injection, including the active session and matched verification route.

`check_password` uses the model's `auth_password()` and returns false for a guest or a user without a password. For dynamic users, migrate to `check_legacy_password` to preserve hash driver errors.

For a route that also accepts guests, call `request.user_as::<User>(None).await?` on the current request. It returns `None` for guests. Pass a guard name to use that guard explicitly.

### Deriving a user identity {#deriving-an-authenticatable-user}

Use `#[derive(Authenticatable)]` on a named struct with an ID, password hash and remember token. The credential fields can be optional for users without a password or remember token. The derive uses `id`, `password` and `remember_token` by convention. Mark different field names with `#[auth(...)]`. Login uses the field marked `username` or the email field.

The derive also implements `openrust::contracts::auth::Authenticatable`. If a model supplies that contract itself for password reset, email verification or dynamic attributes, add `#[auth(manual_contract)]` to keep the typed derive alongside the explicit implementation. The default `User` uses this setup.

```rust
use openrust::{
    auth::{Authenticatable, RememberToken},
    hash::PasswordHash,
};

#[derive(Clone, Authenticatable)]
pub struct Member {
    #[auth(id)]
    pub member_key: String,
    #[auth(username)]
    pub handle: String,
    pub password: Option<PasswordHash>,
    pub remember_token: Option<RememberToken>,
}
```

The session guard generates 60-character alphanumeric remember tokens. With `model::Users`, rotating the token on logout leaves `updated_at` unchanged and invalidates the previous remember cookie. Writing the remember token does not fire the model’s `Updating` or `Updated` events.

With a declared user model, `Auth::update_password` uses the model update lifecycle and writes `updated_at` when configured. The write checks the previous password hash and any configured credential version. A stale write does not dispatch `Updated`.

If an update hook restores the old password hash, the password change fails and the hook’s other changes are not written.

When `auth.session_credential_version_attribute` applies to the user table, the model provider also selects that column even if the model does not declare it. A version change between reading and writing rejects the password change even when the hash has not changed.

`auth_id()` retains the field's Rust type. A derived user can be returned to the existing request guard and accessed as `Authenticated<Member>`. The existing guards store signed and unsigned integer IDs, and store strings, UUIDs and ULIDs as text.

For a typed guard, `auth.id().await?` returns `Option<U::Id>` without converting the model's ID to a storage value. Use `auth.identifier().await?` for the previous `Option<AuthIdentifier>` result or for users that implement only the dynamic authentication contract. Dynamic guards keep their existing `id()` method.

Read the web session user ID with `auth::USER_ID_KEY` (`_auth.web.id`). Existing `login_web` sessions are not migrated. For other guards use `SessionGuard::storage_key(name)`. `TestResponse` checks the saved session, not a temporary `acting_as` identity.

The authenticated validation rule and per-user throttles prefer the request guard over the session. Throttles distinguish users by type and JSON ID, so different user types with the same ID have separate counters. Numeric throttles start new counters after this key change.

## Marking authentication pages {#marking-authentication-pages}

Mark the login and authenticated home handlers, then register their GET routes. An unauthenticated browser request goes to the marked login page. A GET request with a session retains its full URL for `Redirect::intended`. Requests expecting JSON still receive the unauthorized response.

```rust
use openrust::{auth::page, routing::{Router, RoutingError}};

#[page(login)]
async fn sign_in() -> &'static str {
    "Sign in"
}

#[page(home)]
async fn dashboard() -> &'static str {
    "Dashboard"
}

fn web(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/sign-in", sign_in).middleware_name("guest");
    router.get("/dashboard", dashboard).middleware_name("auth");
    Ok(())
}
```

Attach `guest` to the login page to send authenticated users to the marked home page. Explicit middleware redirect targets still take precedence.

If a linked package supplies authentication pages, you can require its marked handlers to be mounted by selecting its Rust crate name in `with_auth`. Each selected handler needs a GET route. This also works when the closure declares no session guard, and selecting the same crate twice has no additional effect.

```rust
let builder = builder.with_auth(|auth, _config| {
    auth.discover("account_pages");
});
```

Use `#[auth::page(reset_password)]` for the [reset form](./passwords.md) and `verification_notice` or `verify_email` for the [email verification pages](./verification.md).

## Signing in with a typed guard {#typed-guard-sign-in}

In an async handler, take `Auth<User>` from `auth::guard`. This handle uses the guard selected for the request. Use it with an owned input extractor such as `Valid<Login>`.

```rust
use openrust::{auth::guard::Auth, hash::Password, prelude::*};
use crate::app::models::User;

#[openrust::input]
#[validate(anyone)]
pub(crate) struct Login {
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

pub(crate) async fn login(auth: Auth<User>, Valid(form): Valid<Login>) -> Result<Redirect, HttpError> {
    auth.attempt(&form.email, &form.password)
        .remember(form.remember)
        .await?;
    Ok(Redirect::to("/dashboard"))
}
```

An unsuccessful attempt returns a validation error for the login field. `validate` returns the matching user without signing them in. Pass that user to `login(&user).await` when the application is ready to start the session. Read the current identity with `user`, `id`, or `check`, and end the session with `logout`. The `auth::Auth` facade remains available for explicit request-based calls.

Override `Authenticatable::username_field` on the model to use a login field other than `email`.

Use `auth.check_password(&password).await?` to check the current password. It returns `false` for a guest or a user without a password. To require recent confirmation, use the [password confirmation flow](#password-confirmation).

### Changing a password {#changing-a-password}

Use `update_password` from an authenticated Web handler. Validate the current password and the new password before calling it. The guard updates the stored hash and rotates this device's session ID and CSRF token. It also refreshes any existing remember cookie. Other devices presenting the old session or remember cookie lose authentication. This requires the session credential fingerprint enabled by `with_auth`.

The database and array session stores remove matching old sessions after saving the current device's session. A record containing a login for another guard stays in storage. The old credentials still fail the fingerprint check when a store cannot remove its old sessions directly.

```rust
use crate::app::models::User;
use openrust::{auth::guard::Auth, hash::Password, http::HttpError, prelude::*};

#[openrust::input]
#[validate(authenticated)]
pub struct ChangePassword {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, password, confirmed)]
    password: Password,
}

pub async fn update(auth: Auth<User>, Valid(form): Valid<ChangePassword>) -> Result<Response, HttpError> {
    auth.update_password(&form.password).await?;
    Ok(Response::no_content())
}
```

If the provider can no longer find the user after writing the password, `update_password` returns the result of logging out and invalidating the session. Check `auth.check().await?` before continuing with actions that require an authenticated user.

## Manually Authenticating Users

Build `Credentials` from application-selected lookup columns and a password. `attempt` verifies credentials, rehashes the password when configured, and rotates the session ID and CSRF token on success. Use `attempt_throttled` in a login handler and supply a key derived from the normalized account identifier and a trusted client address. The limiter atomically charges attempts, returns 429 with `Retry-After` when exhausted, and clears the counter after verification.

```rust
use openrust::{
    auth::{AuthResult, Credentials},
    http::Request,
    support::facades::Auth,
};

async fn sign_in(
    request: &mut Request,
    credentials: &Credentials,
    throttle_key: &str,
    remember: bool,
) -> AuthResult<bool> {
    Auth::session_guard(request, None)?
        .attempt_throttled(credentials, remember, throttle_key, 5, 60)
        .await
}
```

## Remembering Users and Logging Out

Pass `true` for remember to issue an encrypted, HTTP-only cookie. The guard can restore a session using the persisted remember token and a fingerprint of the current password hash. `logout` removes the current guard and rotates the token. Use `logout_and_invalidate` when the application also needs to discard the entire session and rotate its CSRF token.

When reading or writing a remember token through a typed model column, use `auth::RememberToken`. It binds as text and hides its content in debug output. Use `RememberToken::try_from(value)` when reading a returned database value.

## HTTP Basic Authentication {#http-basic-authentication}

Attach `auth.basic` to a web route to authenticate with a session guard. The default lookup field is `email`. Use `auth.basic:web,username` to select a guard and a different field. Invalid or missing credentials produce HTTP 401 with `WWW-Authenticate: Basic`. An existing valid session also satisfies the middleware.

```rust
use openrust::{routing::RoutingError, support::facades::Route, view::view};

fn register_basic_routes() -> Result<(), RoutingError> {
    Route::get_with("/profile", || view("profile", ()), |route| {
        route.middleware_name("auth.basic");
        Ok(())
    })?;
    Route::get_with("/profile/by-name", || view("profile", ()), |route| {
        route.middleware_name("auth.basic:web,username");
        Ok(())
    })
}
```

Call `Auth::once_basic(request, "email", &[]).await?` in an API handler for request-only authentication. Use HTTPS when sending Basic credentials.

## Authentication events {#authentication-events}

The application dispatcher emits `Attempting` before a credential attempt and `Validated` after the provider accepts the credentials. Persistent login emits `Login` then `Authenticated`. Resolving a session emits `Authenticated`. Restoring a remembered session emits `Login` with `remember = true`. A failed attempt emits `Failed`, which can include the user found by the provider. `Logout` and `CurrentDeviceLogout` identify how authentication ended.

Synchronous listeners for `Attempting` and `Failed` can access the borrowed credentials through `credentials(context)`. Keep passwords out of logs. A `Validated` listener can borrow the typed user through `user::<T>(context)`.

A throttled login emits `Lockout` with its guard and retry delay. A synchronous listener can borrow the request metadata through `request(context)`.

```rust
use std::sync::Arc;

use openrust::{
    auth::events::{Lockout, Login},
    contracts::events::{Dispatcher as _, Event},
    events::{Delivery, Dispatcher, EventContext, EventFuture, EventResult, ListenerResponse},
};

fn record_auth_event<'a>(
    event: &'a dyn Event,
    _: &'a mut EventContext<'_>,
) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
    Box::pin(async move {
        if let Some(login) = event.downcast_ref::<Login>() {
            eprintln!("login guard={} remember={}", login.guard, login.remember);
        } else if let Some(lockout) = event.downcast_ref::<Lockout>() {
            eprintln!("lockout guard={} retry_after={}", lockout.guard, lockout.retry_after);
        }
        Ok(None)
    })
}

fn register_auth_events(dispatcher: &Dispatcher) -> EventResult<()> {
    dispatcher.listen("Login", Arc::new(record_auth_event), Delivery::Sync)?;
    dispatcher.listen("Lockout", Arc::new(record_auth_event), Delivery::Sync)
}
```

## Invalidating sessions on other devices {#invalidating-sessions-on-other-devices}

Add `auth.session` after `auth` on routes that should enforce session invalidation. To sign out other devices, validate the request in an authenticated Web handler and call `Auth::logout_other_devices(request, password).await?`. The guard verifies the current password, updates its stored hash, refreshes the current remember cookie if needed, and emits `OtherDeviceLogout`. Other sessions carrying the previous fingerprint are rejected when they next visit a protected route.

```rust
use openrust::{routing::RoutingError, support::facades::Route, view::view};

fn register_account_routes() -> Result<(), RoutingError> {
    Route::get_with("/account", || view("account", ()), |route| {
        route.middleware_name("auth").middleware_name("auth.session");
        Ok(())
    })
}
```

## Password confirmation {#password-confirmation}

Protect sensitive Web routes with `password.confirm` after `auth`. The middleware uses `auth.password_timeout` in seconds (10,800 by default). Use `password.confirm:password.confirm,300` to override the confirmation route and timeout. When confirmation is required, browsers are redirected to the named route and the intended URL is saved in the session. JSON requests receive HTTP 423.

Make the confirmation form a CSRF-protected POST. `Auth::confirm_password` verifies the current account through its user provider and records the successful confirmation. A custom confirmation handler can verify the password itself and call `request.session_mut()?.password_confirmed()?`.

```rust
use openrust::{
    auth::Auth,
    http::{HttpError, HttpFuture, Request, Response, StatusCode, abort},
    routing::{RouteGroup, RoutingError},
    support::facades::{Redirect, Route},
    view::view,
};

fn confirm(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let password = request.input(Some("password")).await?;
        let password = password.as_ref().and_then(serde_json::Value::as_str)
            .ok_or(HttpError::InvalidRequest)?;
        if !Auth::confirm_password(request, password).await? {
            return Err(abort(StatusCode::UNPROCESSABLE_ENTITY, "Invalid password.", Default::default()));
        }
        Ok(Redirect::intended(request, "/settings", Default::default())?.into())
    })
}

fn register_password_routes() -> Result<(), RoutingError> {
    Route::get_with("/confirm-password", || view("auth.confirm-password", ()), |route| {
        route.name("password.confirm").middleware_name("auth");
        Ok(())
    })?;
    Route::group(
        RouteGroup::new().middleware_name("auth").middleware_name("throttle:6,1"),
        |router| {
            router.post("/confirm-password", confirm);
            Ok(())
        },
    )?;
    Route::get_with("/settings", || view("settings", ()), |route| {
        route.middleware_name("auth").middleware_name("password.confirm");
        Ok(())
    })
}
```

## Custom Guards and Providers

Authentication models are selected in `config/auth.rs`, following `auth.providers` configuration. `openrust::auth::model!` is the Rust counterpart of a PHP model class reference: it returns the class name and retains its compiled factory. Neither `AppServiceProvider` nor `bootstrap/app.rs` needs model registration:

```rust
let user = openrust::auth::model!(crate::app::models::User);
let admin = openrust::auth::model!(crate::app::models::Admin);

let providers = serde_json::json!({
    "users": {"driver": "eloquent", "model": user},
    "admins": {"driver": "eloquent", "model": admin},
});
```

Declare `Admin` in your application's models module before using it. Adding a model class reference requires rebuilding. `AUTH_MODEL` can select any referenced, compiled model; an unknown class fails when its Eloquent provider is resolved. The linker retains factories even when configuration caching skips the loader. Factories are resolved lazily without querying user tables, and mutable authentication state stays within its application. An explicit second argument, such as `model!(Admin, "app::models::Admin")`, sets a stable class alias. `AuthManager::register_model` remains available for explicit runtime extensions. Alternatively, configure a `database` provider with a table and column names. Register a provider implementation with `provider` and a stateless request resolver with `via_request`. The built-in `token` guard reads the Bearer header and supports hashing tokens before database lookup.

For the Eloquent provider, the token guard reads the configured `storage_key` column even when the user model omits it. The default column is `api_token`. The provider hides that column when serializing the authenticated model.

With read/write splitting, the built-in database and Eloquent token guards read credentials from the writer so a lagging replica cannot restore a revoked token. Sanctum also loads the token owner from the writer. Custom providers choose their own read connection.

For an identity registered with `AuthManager::register_model`, `manager.user_morph_class(user)?` returns its actual Eloquent morph discriminator, including the model’s connection and custom `get_morph_class` behavior. This Rust adapter preserves morph-map errors and returns `None` for unregistered identities. Configure non-model causers explicitly instead of guessing a table or type name.

Synchronous callbacks can use `manager.resolved_user(None)` or `Auth::resolved_user(None)?` to read an identity already resolved in the current HTTP request, without enabling log listeners. `None` follows `should_use` and the default guard; `Some("web")` selects that guard explicitly. These Rust adapters do not run asynchronous authentication or query a user provider. An unresolved guard, guest, or call outside the owning request scope returns `None`; callbacks needing lazy authentication must resolve the guard first in asynchronous middleware.

### Typed request guards {#typed-request-guards}

Use `auth::user_id(request).await?` with a mutable request to get the current user's JSON ID and column name, or `None` for a guest. A request guard takes precedence. Its user uses the session model's ID column only when the user types match; otherwise the column is `id`. The `ignore_user()` uniqueness rule uses the same identity.

Implement `auth::guard::RequestGuard` on a container service and attach `Authenticate::via::<G>()` to the route. The guard can use the request headers and return a user for that request. Every successful resolution is reused for that user type during the request. The guard borrows `&mut Request` across asynchronous work because the streaming request body is not `Sync`.

Use `request.authenticated().await?` to check sign-in without naming a model. This check and `#[validate(authenticated)]` prefer the request guard. An unqualified `current_password` checks that identity only. If it has no password, validation fails even when a session user has a password. Numeric throttles distinguish request users by model type and ID.

```rust
use std::sync::Arc;

use openrust::{
    auth::{Authenticate, Authenticated, guard::RequestGuard},
    container::{Inject, singleton},
    http::Request,
    routing::RoutingError,
    support::facades::Route,
};

use crate::app::{models::ApiAccount, services::ApiKeyStore};

#[singleton]
pub struct ApiKeys {
    #[inject]
    keys: Inject<ApiKeyStore>,
}

impl RequestGuard for ApiKeys {
    type User = ApiAccount;

    async fn user(&self, request: &Request) -> openrust::Result<Option<ApiAccount>> {
        let Some(key) = request.bearer_token() else {
            return Ok(None);
        };
        Ok(self.keys.find(key).await?)
    }
}

async fn current(Authenticated(account): Authenticated<ApiAccount>) -> String {
    account.id.clone()
}

pub fn register() -> Result<(), RoutingError> {
    Route::get("/key-account", current)?
        .middleware(Arc::new(Authenticate::via::<ApiKeys>()))?;
    Ok(())
}
```

`Authenticated<ApiAccount>`, `Auth<ApiAccount>` and `Request::user_as::<ApiAccount>(None)` read the route identity. Passing an explicit guard name still uses that configured guard. Session operations require a session guard configured for the same user type. The existing named request guard is also available through `AuthManager::via_request`.

## Request authentication caches {#request-auth-cache}

After committing an identity change, reset resolved guards before resolving the user again:

```rust
use openrust::support::facades::Auth;

Auth::forget_guards(request)?;
let current = Auth::user(request).await?;
```

This follows the pinned `AuthManager::forgetGuards` contract. Rust keeps these caches on the supplied request, preserving the selected `should_use` guard, application default and in-progress resolver protection. Cached users and cached guests are resolved again on demand; other requests and applications are unaffected. `AuthManager::forget_guards` is also available directly. The operation itself does not log out a session, rotate CSRF/Cookies or revoke tokens. Account actions perform those changes explicitly, then reset the cache.

`Auth::has_resolved_guards(request)` reports whether the manager has constructed a guard for this request. It becomes true before any user lookup and resets when `forget_guards` runs. The same check is available on `AuthManager`.

Register a shared application callback through `Auth::resolve_users_using` or `AuthManager::resolve_users_using` using the typed `UserResolver`. Request and Gate use it, and the current identity can be injected asynchronously as `dyn Authenticatable` while the request is lent to the container. The callback receives the current mutable request and the requested guard. A request-local override takes priority for Request, and `should_use` restores guard-based identity for that request.
