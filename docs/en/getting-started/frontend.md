# Frontend

## Support status {#support-status}

Blade, public files, and JSON responses are available by default. Enable the optional `inertia` feature to return Inertia pages from Web routes.

## Available entry points {#available-entry-points}

See [Views](../the-basics/views.md) for Blade and [Asset Bundling / Vite](../the-basics/vite.md) for asset manifests and development-server integration.

## Inertia pages {#inertia-pages}

Enable `inertia` in your project’s Cargo features. Define the following handler and call `register` from your Web route registration. The route uses the Web group for browser sessions.

```rust
use openrust::{
    head::{self, Head},
    inertia::{self, Middleware, Page, props},
    routing::RoutingError,
    support::facades::Route,
};

struct Pages;

impl Middleware for Pages {}

async fn index() -> Page {
    head::merge(Head::new().title_template("%s").title("Example"));
    inertia::render("Pages/Index", props! { name => "Ada" })
}

pub fn register() -> Result<(), RoutingError> {
    Route::get("/pages", index)?.middleware(inertia::middleware(Pages))?;
    Ok(())
}
```

Put `{!! $inertia_head !!}` in the document head and `{!! $inertia !!}` in the body of `resources/views/app.blade.html`. The adapter renders that root view on the first visit and sends page JSON to Inertia clients on subsequent requests. The default asset version comes from the Vite manifest hash. Tests can inspect either response with `response.assert_inertia().component("Pages/Index").equals("name", "Ada")`.

## Scope {#scope}

Install and configure your chosen frontend client separately. The application skeleton ships no frontend scaffold or installer. The framework integration covers root views, shared and optional props, partial reloads, version negotiation, redirects, and session flash. SSR defaults and exception pages still require separate verification.
