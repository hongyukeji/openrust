# Context

Use `openrust::context` within a request, command, job or application scope to attach serializable values to the current execution. Public values are included in log context. Hidden values are only available through `get_hidden`.

```rust
use openrust::context::{self, Context};

async fn record_tenant() {
    context::add("tenant", 42_u64);
    context::add_hidden("token", "secret");
    let scope = Context::current().expect("application context");
    tokio::spawn(scope.scope(async {
        assert_eq!(context::get::<u64>("tenant"), Some(42));
        assert!(context::has("tenant"));
        context::forget_hidden("token");
    })).await.unwrap();
}
```

`Context::current()` returns `None` outside the application. Cloned contexts share the execution scope, and `is_request()` identifies an HTTP request. The value helpers panic outside an application scope. `get` and `get_hidden` return `None` for missing values or values that cannot deserialize to the requested type. A stored JSON null can be read as `Some(None)` with `get::<Option<T>>`. A serialization failure is logged and preserves the previous value. `all` returns public values, and `forget` removes public keys.

`Application::scope` boots the application on first use and runs an async closure or a future in a fresh execution scope. It panics if startup fails. Call `boot().await` first when you need to handle the startup error. Each scope has independent context values, memoized results, and scoped services, including when opened during an HTTP request. Capture `Context::current()` and call its `scope` method to continue in an existing context.

```rust
let url = app.scope(async || {
    openrust::url::to("/users")
}).await;
```

## Memoized values

Use `openrust::once` to compute and reuse an async result at the same call site within a request, command, job or application scope. Use `once_for` for values that depend on a key. The functions are also available under `openrust::context`.

```rust
async fn squared(number: u64) -> u64 {
    openrust::once_for(number, |number| async move { number * number }).await
}
```

Closures must not capture external variables. Results must be cloneable, including any errors returned as `Result`. Concurrent callers share the computation. If every waiter cancels, the next call starts a new computation. A panic is propagated to waiting callers and the next call can retry. Both functions require an application context.

Apply `#[openrust::once]` to an async function to memoize its result using all of its arguments as the key. The arguments must implement `Hash` and be owned or have a static lifetime. Associated functions without a receiver are supported.

```rust
#[openrust::once]
async fn display_name(id: u64, name: String) -> String {
    format!("{id}: {name}")
}
```

## Capturing Context

Use the `Context` facade inside an HTTP request or Artisan command to attach data to the current execution. For example, middleware can call `Context::add("trace_id", trace_id.into())?`. Use `add_many` to add a map or `add_if` to keep an existing entry. Context keys are exact strings.

`get` returns `None` for a missing key or JSON null. Use `has` to distinguish a stored null from a missing key. Use `only` and `except` for subsets, `forget` to remove a key, and `pull` to read and remove it in one operation. The stack APIs `push`, `pop` and `stack_contains` operate on JSON lists with strict equality. Counters use checked integer arithmetic.

## Scoped Context

`Context::scope(future, data, hidden).await` overlays temporary data on the current context. Use `scope_sync` for a synchronous callback. Outer fields are restored on completion, error, cancellation or panic. Concurrent child scopes have independent overlays.

An application task can run inside `Container::scope` and resolve `openrust::log::context::Repository` from the container. Each separate lifecycle gets its own repository. Automatic transfer to queued jobs and the hydration events belong to the queue integration.

```rust
use openrust::log::{LogContext, context::Repository};

fn main() {
    let context = Repository::default();
    context.add("trace_id", "outer".into());
    context.add_hidden("job_token", "secret".into());

    context.scope_sync(
        || assert_eq!(context.get("trace_id"), Some("inner".into())),
        LogContext::from_iter([("trace_id".into(), "inner".into())]),
        LogContext::new(),
    );
    assert_eq!(context.get("trace_id"), Some("outer".into()));
    assert!(context.get("job_token").is_none());
    assert_eq!(context.get_hidden("job_token"), Some("secret".into()));
}
```

## Hidden Context

Use `add_hidden`, `get_hidden` and the corresponding hidden methods for values that should stay out of log metadata. Log records carry public Context fields in a second JSON object, after the fields passed to the individual log call. Only the individual fields participate in placeholder substitution.

Use `openrust::container::attributes::Context::<T>::new(key)` in compiled injection metadata. Add `.hidden()` to read hidden context, and `.with_default(value)` or `.with_default_using(factory)` for missing or null values. Values must deserialize to the declared Rust type. [Logging](../the-basics/logging.md)

## Queue context

`Queue::dispatch` captures public and hidden context before enqueueing. The worker hydrates it in a fresh execution scope for every attempt. Hidden fields stay out of log output. They are still part of the queue payload unless a `dehydrating` hook removes them. Register `dehydrating` and `hydrated` callbacks during application boot.

```rust
use openrust::support::facades::Context;

fn configure_queue_context() -> Result<(), openrust::log::context::ContextError> {
    Context::dehydrating(|context| context.forget_hidden("secret"))?;
    Context::hydrated(|context| context.add("hydrated", serde_json::json!(true)))?;
    Ok(())
}
```
