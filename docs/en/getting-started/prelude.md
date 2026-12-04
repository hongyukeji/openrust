# The Prelude

Import `openrust::prelude::*` in route and handler files to bring common HTTP types, routing, session access, and views into scope.

```rust
use openrust::prelude::*;

fn route(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::new((StatusCode::OK, Body::from("ready")))) })
}
```

Use `Route` for the scoped routing facade or `Router` for an explicit router. `Session` is the current request's session facade. Named views use `view("welcome")`. Import domain-specific types and traits from their own modules.

## Testing Prelude

Import `openrust::testing::prelude::*` in integration tests. It includes the application prelude, `TestApp`, `TestResponse`, `TestCommand`, and `json!`. Use `app.get("/hello").await?` to dispatch a request through a configured `TestApp`, and `app.artisan(["route:list"]).await` to run its Artisan entry.
