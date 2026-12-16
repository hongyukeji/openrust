# Concurrency

## In-process tasks {#in-process-tasks}

Use `openrust::task::join!`, `try_join!`, and `select!` for concurrent work in the caller. `task::map(items, limit, operation)` limits the number of concurrent operations, preserves input order and cancels remaining work on the first error. `task::sleep(500.milliseconds())` waits without blocking. `task::timeout(3.seconds(), operation)` returns an application error with HTTP status 504 and `task::TimedOut::limit()` when time expires. `task::background(async { ... })` starts best-effort work immediately in the caller application and tracing scope. Shutdown waits until the configured deadline, then cancels unfinished work. Errors and panics are reported, and new work is rejected with 503 during shutdown.

## Registered ticks {#registered-ticks}

Declare periodic callbacks with `ApplicationBuilder::with_ticks` or `Registrar::ticks`. Use `ticks.every(10.seconds(), callback).name("flush")` with an async callback returning `()` or `openrust::Result<()>`. Dependencies such as `Inject<T>` are resolved in the application. `app.tick("flush").await?` runs a named callback explicitly and returns its error or panic as an application error. HTTP services, terminal queue workers, and commands registered with `with_ticks()` run registered ticks repeatedly. `foundation::host()` returns the current server, worker connection and queue list, or the name of an opted-in command. The interval starts after the preceding execution finishes, `immediately()` runs the first tick at startup, and `when(|host| host.is_server())` selects the server host. `run_on_shutdown()` runs a final tick after active work drains within the shutdown deadline.

## Running concurrent tasks {#running-concurrent-tasks}

Use `Concurrency` from `openrust::support::facades` inside an application. Register typed handlers in an application provider and send tasks with `Task::new(name, input)`. The default `process` driver starts the application executable through a hidden Artisan command for each task. Register the same provider in the entry point that serves HTTP and Artisan.

`run` returns results in submission order. `run_named` takes an `IndexMap` and keeps its keys and order. The process driver accepts an optional `Duration` timeout for each child. Task errors are returned after the children are collected. Dropping an in-flight process run cancels its children. The `sync` driver runs tasks sequentially in the current process. Set `CONCURRENCY_DRIVER` or the `default` value in `config/concurrency.rs` to select the default driver. Process tasks use the application root and the environment file selected by Artisan's `--env` option. OpenRust uses managed processes for parallel execution.

```rust
use openrust::{
    concurrency::{Manager, Registry, Task},
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

struct Tasks;

impl ServiceProvider for Tasks {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container().make::<Registry>()?.register("math:double", |value: u64| async move {
                Ok::<_, std::convert::Infallible>(value * 2)
            })?;
            Ok(())
        })
    }
}

let mut app = Application::configure_at(std::env::current_dir()?)
    .with_providers(vec![Box::new(Tasks)])
    .try_create()?;
app.boot().await?;

let manager = app.container().make::<Manager>()?;
let result = manager.driver(Some("sync"))?
    .run([Task::new("math:double", 21)?, Task::new("math:double", 6)?], None)
    .await?;
assert_eq!(result, vec![serde_json::json!(42), serde_json::json!(12)]);
```

## Deferring concurrent tasks {#deferring-concurrent-tasks}

Call `Concurrency::defer(tasks)?` to register tasks whose results you do not need. The application runs them at the end of the current lifecycle:

- **HTTP** runs deferred tasks after sending a response with a status below 400.
- **Artisan** runs them after a command returns exit status zero.
- **Queue workers** run them after `JobAttempted` when the attempt completes without failure or an unhandled exception. An explicit release without an exception counts as a successful attempt. Jobs on the `sync` and `deferred` queue connections follow the enclosing HTTP or Artisan lifecycle.

Call `always()` on the returned handle to include error responses, unsuccessful commands and failed job attempts that reach their completion boundary. A job process killed before returning its outcome loses tasks registered in that process. Once a hard-timeout job returns its outcome, the parent worker runs the deferred tasks outside the job's time limit.

The `process` driver starts one independent Artisan child per task at the lifecycle boundary. The initiating process can exit once the children are launched, even while tasks are running. Child input is sent through stdin. The parent reports launch failures, and each child reports its own task failure through the application's exception handler. If you need results or want to wait for completion, call `run`.

The `sync` driver runs the tasks in submission order in the current process before that lifecycle finishes.

Tasks receive the public and hidden Context visible when their deferred callback runs. An isolated job captures its final Context when handing its callbacks to the parent worker, which starts them after `JobAttempted`. Changes made after registration and before either boundary are included.
