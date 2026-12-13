# The Prelude

Import `openrust::prelude::*` in route and handler files to bring common HTTP types, routing, session access, and views into scope.

```rust
use openrust::prelude::*;

fn route(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::new((StatusCode::OK, Body::from("ready")))) })
}
```

Use `Route` for the scoped routing facade or `Router` for an explicit router. `Session` is the current request's session facade. Named views use `view("welcome", ())`. Import domain-specific types and traits from their own modules.

`Authenticated<U>` and `Valid<T>` also work in Axum handlers. Put `Valid<T>` last so it can read the request body. On a standalone Axum router, provide a `UserResolver` request extension for authentication. When running without an OpenRust application scope, validation uses the default validation factory, and field errors return a 422 JSON response.

Use `data!` to build view data from variables or explicit keys. It accepts native view values and values implementing `serde::Serialize`, including structures, arrays and nested `data!` expressions. Pass it as the second argument of `view`. Native Blade objects and non-finite numbers can be bound through `with_data`. Serialization errors are returned during rendering. The prelude also includes the string methods and model-list methods.

```rust
use openrust::prelude::*;

let users = vec!["Ada", "Grace"];
let page = view("users.index", data! { users, title => "Members" });
```

For a structure or map implementing `serde::Serialize`, call `view("users.index", page_data)`. Serialization failures are returned during rendering. `()` represents empty data.

The prelude also imports `DatabaseRules`. Import `Rule` from `openrust::validation` to call `Rule::exists(Category::ID)` or `Rule::unique_in::<String>("users", "email")`.

## Testing Prelude

Import `openrust::testing::prelude::*` in integration tests. It includes the application prelude, `TestApp`, `TestResponse`, `TestCommandResult`, and `json!`. Use `app.get("/hello").await?` to dispatch a request through a configured `TestApp`, and `app.artisan(["route:list"]).await` to run its Artisan entry.

`MakesConsoleRequests` adds `app.command("route:list --json").await` and `app.command_args(["route:list", "--json"]).await` to `Application`. With a `TestApp`, access its application via `app.app()`. The string form handles quotes and escapes without starting a shell. Use `command_args` to pass exact arguments, including values with spaces or literal quotes. Both return a `TestCommandResult` with the exit status, standard output, and standard error.
