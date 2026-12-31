# Views

## Creating and Rendering Views

Store views under `resources/views`. The `view` helper returns a named view from a route. For example, `view("admin.profile", ())` looks for `admin/profile.blade.html` and `admin/profile.html` in each directory configured in `view.paths`, in order.

### Route links in Jinja views {#jinja-route-links}

Pass `--features minijinja` to Cargo when building the application to render plain `.html` views as Jinja templates. Without the feature, plain HTML files are returned verbatim. Blade views use the `.blade.html` extension.

```html
<a href="{{ route('posts::show', post, tab='comments') }}">Read post</a>
```

Use the full Rust handler path shown by `route:list`, or a suffix starting at a `::` boundary, such as `articles::show`. Positional arguments fill placeholders in order. Keyword arguments fill placeholders by name or become query entries. A mapping supplies its `id`, or the field named in a placeholder such as `{post:slug}`. If the handler path matches several handlers, specify more of its module path. HTML output escapes the URL for use in the attribute.

You can pass an integer view value directly to `route('posts::show', post_id)`. Unsigned integers up to `u64::MAX` retain their digits in the URL. Numeric view values also support template arithmetic.

### Template helpers in Jinja {#jinja-template-helpers}

Use `url(path)` or `vendor_asset(namespace, path)` for links, and `vite(...)`, `vite_react_refresh()`, `csp_nonce()` and `head()` for page assets and metadata.

On Web routes with a session, `session(key)`, `csrf_token()` and `csrf_field()` use that session. `old(key, fallback)` reads values passed to `with_input(...)` before flashed input. `error(field)` returns the first validation message. Use `error(field, form="login")` for a named error bag.

Use `view("form", ()).with_input(&request)` to repopulate a form directly, or `Redirect::back().with_input(&request)` to flash input for the next request. Both use the parsed input snapshot and exclude password fields and configured exclusions. If the body has not been loaded, call `request.load_input().await?` first. For a manually filtered map, replace `view.with_input(map)` with `view.with_input_map(map)`.

Custom engines read the default form's fields from `template.data_layers().request["errors"]` and all forms from `form_errors`. Replace `errors.default.email` with `errors.email`. Explicit request data takes precedence over session errors. Mail rendering does not inherit the request session.

You can loop over `errors.email` or `form_errors.login.email` directly. A missing field yields an empty list, and a missing form yields an empty error map. Looking up a missing key does not change the count or iteration order.

The MiniJinja helper `old("items.0.code")` and typed `Session::old` traverse nested objects and arrays. A literal key named `items.0.code` does not override the nested value. If the view lacks the path, `old()` checks the session before using the fallback.

HTML views escape ordinary values and render trusted `with_html(...)` bindings as markup. A plain-text mail view renders values without HTML escaping. A named block can be rendered on its own with `view(...).fragment("summary")`.

### Formatting dates, JavaScript, and attributes {#jinja-formatting-helpers}

The `date` filter accepts ISO timestamps, local date-times, dates, and Unix seconds. Pass a strftime pattern and an optional IANA timezone, as in `created_at|date("%H:%M", tz="America/Chicago")`. Use `for_humans` for relative dates and `compact_for_humans` for shorter output.

Use `value|js` to embed data as a JavaScript expression in a script or quoted attribute. The Rust equivalent is `openrust::view::js(value)`. Use `attributes(props).merge(class=["button", {"active": active}])` to combine attributes and conditional classes. The attribute bag supports `only`, `except`, `has`, and `get`.

In production, MiniJinja reuses compiled templates for each application, file extension, and output format. In debug mode, template changes are picked up on the next render. Each render uses its own session, old input, and view data. You can register `openrust::view::MiniJinja::new()` as an engine for another extension through `with_views`.

### Rendering a view as HTML {#rendering-a-view-as-html}

Call `render()` in the application scope to get an `Html` value. Rendering borrows the view, so it can be reused or cloned. Return the `View` itself when templates use asynchronous request or authorization helpers.

```rust
use openrust::{
    http::{Html, HttpError},
    view::view,
};

async fn receipt_total() -> Result<Html, HttpError> {
    let receipt = view("receipt", ())
        .with("title", "Income & expenses")
        .fragment("total");

    Ok(receipt.render()?)
}
```

## Passing Data to Views

Pass data with `with`. The [Blade template](./blade.md) can read this value as `$name`.

```rust
use openrust::{routing::RoutingError, support::facades::Route, view::view};

fn register() -> Result<(), RoutingError> {
    Route::get("/hello", || view("greeting", ()).with("name", "James"))?;
    Ok(())
}
```

### Native View Values {#native-view-values}

View data uses `ViewData`, an insertion-ordered map of `ViewValue` values. Numbers retain `INF`, `-INF`, `NAN` and negative zero while passing through arrays, includes, layouts, anonymous and class components, and registered directive callbacks. Use `.into()` to convert existing `serde_json::Value` inputs; values already replaced with null by JSON encoding cannot be recovered.

```rust
use openrust::view::{ViewData, ViewValue};

let mut data = ViewData::new();
data.insert("number".into(), f64::INFINITY.into());
data.insert("items".into(), vec![f64::NAN, -0.0].into());
data.insert("profile".into(), serde_json::json!({"name": "James"}).into());
let value = ViewValue::Object(data);
assert!(value.to_json().is_err());
```

`ViewValue::to_json()` and Serde serialization reject non-finite numbers recursively. Handle their `Result` at the JSON boundary. An ordinary Blade echo can render the same value without JSON encoding.

## Sharing Data With All Views

Use `with_views` on the application builder to share values and register template directories. A package can declare defaults through `registrar.views()` during provider registration. The application's declarations take precedence over provider defaults, including those registered by a deferred provider, and data passed to an individual view takes precedence over shared values.

```rust
builder.with_views(|views, config| {
    views
        .share("app_name", config.get("app.name"))
        .namespace("reports", "resources/reports");
})
```

The namespace resolves `reports::summary` under `resources/reports`, relative to the application root. With the `minijinja` feature enabled, use `views.minijinja(|env| { ... })` to add filters and functions. MiniJinja environment callbacks from packages run before application callbacks, including after a deferred provider registers a callback.

### Custom engines and embedded views {#custom-engines-embedded-views}

Implement `openrust::view::Engine` and register it with `views.engine("md", Markdown)` inside `with_views` or `registrar.views()`. Read the template with `template.source()?` and return `Html`. For views without an explicit extension, the finder tries registered extensions in reverse registration order. Use a path such as `reports::monthly/summary.md` to select a specific extension.

Use `views.namespace("reports", openrust::embed!("resources/reports"))` to bundle the directory with the binary. Files in `resources/views/vendor/reports` take precedence. With application debug mode enabled and the original directory present, the app reads it live. With MiniJinja enabled, embedded HTML supports named includes within the namespace.

### Data and errors in a custom engine {#custom-engine-context}

Use `template.data()` for the merged values. `template.data_layers()` keeps application defaults, request data, view data, and trusted markup separate. Each layer overrides the preceding ones. Read a request session with `template.session()` when the request has one. Engines can read explicit old input from `template.old_input()` and distinguish plain-text mail with `template.is_plain_text()`. Use `template.format()` when generating the text version of a Markdown mail.

Return `TemplateError::new(message, template.path()).line(number).contents(template.source()?)` to show the failing line in the development error page. The source can come from an embedded template.

## View Composers

Register a composer in the service provider's `boot` method. It runs immediately before the matching view renders. The name can contain a `*` wildcard. Use `View::creator` when the callback should run as the view is created.

```rust
use openrust::{support::facades::View, view::ViewResult};

fn configure_views() -> ViewResult<()> {
    View::share("site", "Example Site")?;
    View::composer("dashboard", |view| {
        view.data_mut().insert("title".into(), "Dashboard".into());
        Ok(())
    })
}
```

## View Contracts {#view-contracts}

Resolve the current application factory with `View::contract()` or request `dyn contracts::view::Factory` from the container. The view retains its factory and can be rendered again after updating its data. Data passed to `make` or `file` takes precedence over merge data.

```rust
use openrust::view::{ViewData, ViewResult};

fn render_card(factory: &dyn openrust::contracts::view::Factory) -> ViewResult<String> {
    let mut view = factory.make("contract_card", ViewData::new(), ViewData::new())?;
    view.with("title", "<card>".into());
    view.render()
}
```

Use `file` with a path inside a configured view directory. Relative paths search application view directories in order. Use `add_namespace` and `replace_namespace` to manage namespace directories. The factory’s creators and composers accept a list of view names or wildcard patterns. Explicit files may use `.blade.html`, `.html`, or `.css`.

The Engine contract takes an explicit view root for file access. Rendering through these contracts is synchronous. In an async handler, run direct rendering on a blocking worker, or return a view from the handler and let the framework render it.

## Optimizing Views

Blade templates compile on first use. When the source changes, the Blade compiler regenerates the compiled artifact in `view.compiled`, which defaults to `storage/framework/views`. To precompile views or clear the generated artifacts, run:

```sh
./artisan view:cache
./artisan view:clear
```
## Conditional and Collection Rendering

`View::render_when` renders only when its condition is true; `render_unless` reverses it. `render_each(view, data, iterator, empty)` accepts key/value pairs, exposes each key as `key` and each value under the iterator name, and concatenates rendered views. An empty collection renders the empty view, or returns the text following `raw|`. Item views inherit shared data, not arbitrary parent-view locals. `get_shared` returns an owned snapshot. Boot-time `share` values are defaults; changes inside a request or queue scope stay in that scope, and explicit view data overrides shared keys.
