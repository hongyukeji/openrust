# URL Generation

Handler URLs preserve empty segments in wildcard values. For example, passing `docs//user guide/` to `/files/{*path}` produces `/files/docs//user%20guide/`, including the trailing slash. The named-route facade `Url::route` preserves the inner empty segment and trims the trailing slash.

Handler URLs preserve the order of unused named parameters, including repeated keys and empty values. For example, two `tag` values, `Some("a b+c")` and `None`, produce `?tag=a+b%2Bc&tag=`. Signed handler URLs use the same encoding before signing.

Handler URLs accept references to any `RouteParam`, including optional values and custom scalar types. Pass a declarative model as `&post`. For a handwritten type implementing only `UrlRoutable`, replace `&post` with `openrust::url::model(&post)` so the destination can select a field such as `{post:slug}`.

References and `Some(model)` preserve the field selected by a placeholder. For `{post:slug}`, the URL uses the slug rather than the primary key. `None` omits an optional parameter.

For `{tenant}.example.test`, a request to `AcME.example.test` supplies `acme` as the tenant. Handler URLs use `to_route_param()` for domain values, not model field projection. Each label must contain one or more ASCII letters, digits, hyphens or underscores.

Each domain parameter must fill one complete label. Use `{region}.{tenant}.example.test` for two labels. Even a `.+` constraint on `{tenant}` cannot match `a.b`.

Double braces mark literal braces in route paths. For `/{{tag}}/item-{id}`, only `id` is a placeholder. Passing `id = 7` and `tag = "news"` generates `/%7Btag%7D/item-7?tag=news`.

Handler links resolve domain parameters before path parameters. Missing required values and gaps in optional parameters stop generation before query values are converted.

Handler links, including signed links, resolve each `RouteParam` against the destination placeholder before encoding it. A field selection error stops URL generation. Extra named arguments use `to_route_param()` and keep their order in the query string.

## Named route URLs

Use `Url::route` with a route name and ordered parameters. Pass `true` for an absolute URL or `false` for a path. A `RouteParameter` can be named or positional. Parameters left after substituting the route pattern become the query string.

Use `RouteParameter::model("article", &article)?` or `RouteParameter::positional_model(&article)?` to pass an Eloquent model. A placeholder such as `{article:slug}` reads `slug` through Eloquent, including its accessor or cast. A placeholder without a binding field uses the model’s route key. URL generation borrows the model and reads only the selected field, without querying the database. A missing required field returns `UrlError::MissingParameter`. A failed accessor or cast returns `UrlError::ModelAttribute`.

```rust
use openrust::{
    database::eloquent::Model,
    routing::{RouteParameter, UrlResult},
    support::facades::Url,
};

fn article_link(article: &impl Model) -> UrlResult<String> {
    Url::route("article", &[RouteParameter::model("article", article)?], true)
}
```

## URLs by Handler

Use `route!` from the prelude or `url::route` to link to a registered handler directly. Links follow the registered URI when it changes.

```rust
use openrust::{prelude::*, url};

let archive_url = route!(archive, 2026, None::<u8>)?;
let month_url = url::route(archive, (2026_u16, 10_u8))?;
let report_url = route!(report, tenant = "acme", id = 7, "utm-source" = "reports")?;
```

Position values fill domain placeholders first, followed by path placeholders. A required value or domain label must be supplied. Trailing optional values can be omitted or passed as `None`. Additional named arguments become the query string.

Pass a model by reference to use its route key or the field in a placeholder such as `{post:slug}`. Custom values can implement `url::RouteParam`. Generation fails when the handler is unregistered, points to different paths or domains, receives too many positional arguments, or skips an optional value before a later value.

## Signed URLs

Use `Url::signed_route` for a persistent link or `Url::temporary_signed_route` with a `SystemTime` deadline. Attach `signed` or `signed:relative` to the destination route to match the signing mode. A modified or expired link receives HTTP 403. Signing uses `APP_KEY` as configured. `APP_PREVIOUS_KEYS` allows existing links to survive key rotation.

Use `url::signed_route` or `url::temporary_signed_route` for handlers. The latter accepts any value convertible to `Moment`, including `SystemTime`, `Duration` and `30.minutes()` with `openrust::time::ToSpan` in scope. The signature covers the absolute origin, path and query. The names `signature` and `expires` are reserved. Expiry is appended to the query after path substitution.

Passing `signature` or `expires` as a named argument returns `UrlError::ReservedSignatureParameter` before handler lookup or custom parameter conversion.

```rust
use std::time::Duration;
use openrust::url;

let link = url::signed_route(secured, [("id", 7), ("z", 2), ("a", 1)])?;
let temporary = url::temporary_signed_route(secured, Duration::from_secs(60), 9)?;
```

### Verifying signatures on the request {#validating-signed-route-requests}

Use `request.has_valid_signature()` to verify an absolute link generated for a handler. To enforce this on a route, attach `openrust::http::middleware::ValidateSignature`. Use `ValidateSignature::ignore(["utm_source"])` for a route-specific exception, or set `APP_SIGNED_URL_IGNORE` to a comma-separated list that also applies to the request method. The middleware returns HTTP 403, with `openrust::url::InvalidSignature::Incorrect` or `Expired` available to exception renderers.

```rust
use openrust::http::{HttpError, HttpFuture, Request, Response, StatusCode};

fn unsubscribe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if !request.has_valid_signature() {
            return Ok(Response::empty(StatusCode::FORBIDDEN));
        }
        Response::json(StatusCode::OK, request.query("email")?)
    })
}
```

Use `try_has_valid_signature(true)` or `has_valid_relative_signature()` when verifying links through the named-route API.

Use `has_valid_signature_while_ignoring(&["page", "order"], true)` or `has_valid_relative_signature_while_ignoring(&["page", "order"])` to permit changes to selected query keys. Ignored values are not protected. A signature covers the URL, not JSON or form input: read signed values with `request.query(...)`, even for GET requests. `input(...)` may return an unsigned body value instead.

## Request and asset URLs

The `Url` facade uses an explicit `APP_URL` first, then the current request scheme and authority, then the listener-derived `app.url`. Artisan uses `app.url` directly. See [configuration](../getting-started/configuration.md) for the listener fallback. `Url::asset` honors `ASSET_URL`. Use `Url::to`, `Url::current` or `Url::query` for ordinary URLs.

`Url::current()` returns the current URL without the query. `Url::full()` removes trailing path slashes and includes a normalized query string (sorted keys and canonical escaping), matching `request.full_url()`. A root URL with a query keeps `/?`; without a query it has no trailing slash. `Url::previous(request, fallback)` resolves a same-origin Referer, the previous session URL or the fallback. `Url::previous_path(request, fallback)` returns only the path, with the application's base path and trailing slash removed. On a web route, `request.session()?.previous_route()` returns the last recorded route name. `previous_uri()` on the same session returns a parsed `openrust::support::Uri` when a previous URL exists.

### Joining a URL path {#joining-a-url-path}

`url::to` uses the current request's scheme and authority. In Artisan or another booted application scope without a request, it uses `app.url`. It trims the slashes around the path and preserves the query string. Absolute URLs, scheme-relative URLs and fragments pass through. Use `url::encode_segment` to encode a single path segment.

```rust
use openrust::url;

let about = url::to("/about/?lang=en");
let segment = url::encode_segment("sales/2025");
```

### Package asset URLs {#package-asset-urls}

Use `url::vendor_asset` with a registered namespace in a request or a booted application scope. It uses the request origin, or `APP_URL` in Artisan. Registered files receive a content hash in `?id=`. A missing file or namespace produces the URL without a version.

```rust
let stylesheet = openrust::url::vendor_asset("theme", "css/site.css");
```

In Blade, call the same helper.

```blade
{{ vendor_asset('theme', 'css/site.css') }}
```

See [compiled package assets](../digging-deeper/packages.md#compiled-package-assets) for registration and serving order.

## Request-wide URL defaults {#default-values}

Call `Url::defaults` before generating links, typically in route middleware. Successive calls merge the defaults for that request. A later request starts with its own defaults. Explicit named and positional parameters can override defaults. Use a key such as `"article:slug"` when the route uses a custom binding field. Defaults also apply to action URLs, signed links and route redirects. To set defaults for a single generator in Artisan, use `Url::generator()?.with_defaults(...)` and import `openrust::contracts::routing::UrlGenerator` to call its methods.

```rust
use openrust::{http::Request, routing::UrlResult, support::facades::Url};

fn articles_url(request: &mut Request, locale: &str) -> UrlResult<String> {
    Url::defaults(request, &[("locale", locale)]);
    Url::route("articles.index", &[], true)
}
```

## Controller action URLs {#urls-for-controller-actions}

Set a stable action identifier on the route that registers the Rust handler. Use `Url::action` to generate a URL and `Redirect::action` to redirect. The same parameter rules apply as for named routes.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteParameter, Router, RoutingError},
    support::facades::Url,
};

const SHOW: &str = "ArticleController@show";

fn show(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::empty(StatusCode::NO_CONTENT)) })
}

fn register(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/articles/{article}", show).set_action(SHOW)?;
    Ok(())
}

fn article_url() -> Result<String, openrust::routing::UrlError> {
    Url::action(SHOW, &[RouteParameter::named("article", "42")], true)
}
```

Domain routes take precedence. Among active routes of the same kind, the first registration wins. The identifier is explicit because Rust registers compiled handlers.
## Generation Policies

Clone the request's `UrlGenerator` before applying `force_scheme`, `force_https`, `force_root_url`, `format_host_using`, or `format_path_using`. These methods take mutable access to that generator; they do not mutate another request's policies. Pass `None` to clear forced scheme/root settings. Formatters affect generated paths and named routes, including signed URLs. Verify signatures against the same absolute/relative mode used to generate them. Configure trusted proxies separately so request-derived origins use the intended forwarded host and scheme.


## Resource origins and defaults

Use `UrlGenerator::use_origin(Some(root))` to override the origin for generated URLs and pass `None` to restore the request or configured origin. `use_asset_origin(Some(root))` overrides the asset origin; `None` clears the asset origin, including the configured CDN. These changes belong to that generator instance and its clones. `secure_asset(path)` requests HTTPS while retaining an explicitly configured asset origin. `asset_from(root, path, secure)` uses a custom root with the selected request or forced scheme. `get_default_parameters()` reads the generator’s named defaults. The `Url` facade also exposes `secure_asset`, `asset_from`, and `get_default_parameters`.

## Query filtering and expired links

The request instance and facade also accept `SignatureQueryFilter::Predicate(&callback)`. The callback decides which query keys to ignore; their values are not authenticated. Existing array, slice and Vec arguments remain supported. Register an exception renderer in `bootstrap/app.rs` to customize invalid signed routes; return None for normal fallback.

```rust
use openrust::{http::{HttpError, Request, Response, StatusCode}, routing::SignatureQueryFilter};

fn valid_link(request: &Request) -> Result<bool, HttpError> {
    let ignore = |key: &str| key == "page" || key.starts_with("tracking_");
    request.has_valid_signature_while_ignoring(SignatureQueryFilter::Predicate(&ignore), true)
}

fn exceptions(exceptions: &mut openrust::foundation::configuration::Exceptions) {
    exceptions.render::<HttpError>(|error, _| {
        matches!(error, HttpError::InvalidSignature)
            .then(|| Response::empty(StatusCode::FORBIDDEN))
    });
}
```

## URL defaults and middleware priority {#url-defaults-middleware-priority}

In `with_middleware`, call this function with the type of your defaults middleware. Register the middleware on the route or group as usual. Relative priority does not register a middleware by itself. `prepend_to_priority_list` inserts before the earliest matching type; `append_to_priority_list` inserts after the latest. An absent target appends the type; a type already present is not inserted twice. These relative entries are applied after `priority(...)`, regardless of configuration call order.

```rust
use std::any::TypeId;
use openrust::{
    contracts::http::Middleware,
    foundation::configuration,
    routing::middleware::SubstituteBindings,
};

fn prioritize_url_defaults<T: Middleware + 'static>(middleware: &mut configuration::Middleware) {
    middleware.prepend_to_priority_list(
        [TypeId::of::<SubstituteBindings>()],
        TypeId::of::<T>(),
    );
}
```

## Fluent URI objects {#fluent-uri-objects}

`Uri::to`, `route`, `action`, `signed_route` and `temporary_signed_route` use the same URL service and request defaults. Component methods return a new value and validate the changed components; they do not mutate the original URI. Use `with_scheme`, `with_host`, `with_port`, `with_path`, `with_query` and `with_fragment` to compose the result.

```rust
use openrust::{routing::RouteParameter, support::Uri};

fn article_uri() -> Result<Uri, Box<dyn std::error::Error + Send + Sync>> {
    Ok(Uri::route("article", &[RouteParameter::named("article", "42")], false)?
        .with_query(&serde_json::json!({"sort": "new"}))?
        .with_fragment("part")?)
}
```
