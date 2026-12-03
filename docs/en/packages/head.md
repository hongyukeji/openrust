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
                    view("head-demo")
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

## Scope {#scope}

The Inertia response and SSR hooks are tracked separately.
