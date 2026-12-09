# The Prelude

Import `openrust::prelude::*` in route and handler files to bring common HTTP types, routing, session access, and views into scope.

```rust
use openrust::prelude::*;

fn route(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::new((StatusCode::OK, Body::from("ready")))) })
}
```

Use `Route` for the scoped routing facade or `Router` for an explicit router. `Session` is the current request's session facade. Named views use `view("welcome")`. Import domain-specific types and traits from their own modules.

Use `data!` to build view data from variables or explicit keys. It accepts native view values and values implementing `serde::Serialize`, including structures, arrays and nested `data!` expressions. Pass it to `with_data` on a view. Serialization errors are returned during rendering. The prelude also includes the string methods and model-list methods.

```rust
use openrust::prelude::*;

let users = vec!["Ada", "Grace"];
let page = view("users.index").with_data(data! { users, title => "Members" });
```

For a structure or map implementing `serde::Serialize`, call `view("users.index").with_serialized_data(page_data)`. Serialization failures are returned during rendering. `()` represents empty data.

## Testing Prelude

Import `openrust::testing::prelude::*` in integration tests. It includes the application prelude, `TestApp`, `TestResponse`, `TestCommand`, and `json!`. Use `app.get("/hello").await?` to dispatch a request through a configured `TestApp`, and `app.artisan(["route:list"]).await` to run its Artisan entry.
