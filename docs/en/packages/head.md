# Head

## Support status {#support-status}

Configure defaults with `ApplicationBuilder::with_head`. Use the same `with_head` method on a router, a group, or an individual route. The handler can apply the page’s metadata with `head::merge`.

## Available entry points {#available-entry-points}

`TestResponse::assert_head()` returns `head::AssertableHead`. Chain `title`, `meta`, `link`, `schema`, `has` and `missing` to check the actual response. The title assertion requires exactly one title. `schema` checks a JSON-LD object’s `@type`.

```rust
use openrust::{Application, testing::MakesHttpRequests};

fn application() -> Application {
    app::testing::configure()
        .with_env("APP_NAME", "Example Application")
        .create()
        .unwrap()
}

#[openrust::test(app = application)]
async fn welcome_includes_page_metadata(app: Application) {
    MakesHttpRequests::get(&app, "/")
        .await
        .assert_ok()
        .assert_head()
        .title("Example Application")
        .meta("viewport", "width=device-width, initial-scale=1")
        .missing("robots");
}
```

## Rendering metadata {#rendering-head}

Add the helper to the Blade layout’s `<head>`. The renderer escapes tag values and protects JSON-LD script content. Test the resulting HTML using `assert_head`.

```html
<!doctype html>
<html><head>{!! head() !!}</head><body>About</body></html>
```

```rust
use openrust::{
    Application,
    foundation::configuration::Routing,
    head::{self, Head},
    routing::Router,
    testing::MakesHttpRequests,
    view::view,
};

fn application_with_head() -> Application {
    app::testing::configure()
        .with_head(|settings, _| {
            settings.defaults(Head::new().title_template("%s | Example").canonical());
        })
        .with_routing(Routing::default().routes(|router: &mut Router| {
            router
                .get("/article", || {
                    head::merge(Head::new().title("About"));
                    view("head-demo", ())
                })?
                .with_head(Head::new().description("About this application"));
            Ok(())
        }))
        .create()
        .unwrap()
}

#[openrust::test(app = application_with_head)]
async fn article_has_metadata(app: Application) {
    MakesHttpRequests::get(&app, "/article")
        .await
        .assert_ok()
        .assert_head()
        .title("About | Example")
        .meta("description", "About this application");
}
```

Defaults, outer groups, inner groups, the route and the handler apply in that order. Error metadata can override each layer. Automatic canonical URLs on normal pages omit query parameters unless you list them with `canonical_with_query`.

## Pagination links {#head-pagination}

Pass a length-aware, simple, or cursor paginator to `Head::paginated`. The canonical URL retains the paginator's query parameter, including a custom cursor name. The head includes the available previous and next links. If a cursor exceeds the encoding limit, its link is omitted and the other metadata remains available.

```rust
use openrust::{head::{self, Head}, pagination::CursorPaginator};

fn attach_pagination<T>(page: &CursorPaginator<T>) {
    head::merge(Head::new().paginated(page));
}
```

## Package and resource defaults {#head-registrar-resources}

During a provider’s registration, use `Registrar::head()` to set package defaults. Application `with_head` callbacks run later and may override them. `ResourceController::with_head` and the resource Facade’s `with_head` apply to each registered action. Individual route settings can override them.

```rust
use openrust::{
    Application,
    foundation::configuration::Routing,
    head::Head,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider, facades::Route},
    testing::MakesHttpRequests,
    view::view,
};

struct CatalogProvider;

impl ServiceProvider for CatalogProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(app.register_services(|services| {
            services.head().defaults(Head::new().description("Package description"));
        }))
    }
}

fn catalog_application() -> Application {
    app::testing::configure()
        .with_providers(vec![Box::new(CatalogProvider)])
        .with_head(|settings, _| {
            settings.defaults(Head::new().description("Application description"));
        })
        .with_routing(Routing::default().web(|| {
            Route::with_head(Head::new().meta("section", "Catalog")).group(|| {
                Route::get("/catalog", || view("head-demo", ()))?
                    .with_head(Head::new().exact_title("Catalog"))?;
                Ok(())
            })
        }))
        .create()
        .unwrap()
}

#[openrust::test(app = catalog_application)]
async fn catalog_uses_application_defaults(app: Application) {
    MakesHttpRequests::get(&app, "/catalog")
        .await
        .assert_ok()
        .assert_head()
        .title("Catalog")
        .meta("section", "Catalog")
        .meta("description", "Application description");
}
```

## Inertia pages {#inertia-pages}

Stable Head tags are included in the first HTML response and in the Inertia `head` prop. A partial reload returns those tags only when requested. To use a different prop name, set the frontend client’s `serverHead` option to the same value.

```rust
use openrust::foundation::configuration::ApplicationBuilder;

pub fn configure_head(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_head(|head, _| {
        head.inertia_prop("_metadata");
    })
}
```

[Frontend setup](../getting-started/frontend.md#inertia-pages)

## Scope {#scope}

The first SSR response keeps the framework Head tags and any renderer tags with different keys. See [server-side rendering](../getting-started/frontend.md#server-side-rendering).
