# Head

## Support status {#support-status}

Author page metadata in [Blade layouts and components](../the-basics/blade.md). Application HTTP tests can inspect the rendered HTML head.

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

## Scope {#scope}

Assertions require a complete HTML response and inspect only head elements. The page-metadata builder, default and route-level metadata, and assertions for Inertia responses are tracked separately.
