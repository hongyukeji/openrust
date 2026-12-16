# 并发

## 进程内任务 {#in-process-tasks}

使用 `openrust::task::join!`、`try_join!` 和 `select!` 在调用任务内执行并发操作。`task::map(items, limit, operation)` 限制并发数量、保持输入顺序，并在首次错误时取消其余操作。`task::sleep(500.milliseconds())` 非阻塞等待。`task::timeout(3.seconds(), operation)` 超时后返回 HTTP 状态为 504 的应用错误，可通过 `task::TimedOut::limit()` 获取时限。`task::background(async { ... })` 在调用应用与 tracing 作用域内立即启动后台工作。应用关停时等待至配置的期限，然后取消未完成的工作。异常与 panic 由异常处理器报告，关停期间新任务返回 503。

## 周期任务注册 {#registered-ticks}

使用 `ApplicationBuilder::with_ticks` 或 `Registrar::ticks` 声明周期任务。通过 `ticks.every(10.seconds(), callback).name("flush")` 登记异步回调，回调可返回 `()` 或 `openrust::Result<()>`。`Inject<T>` 等依赖在应用内解析。`app.tick("flush").await?` 显式执行具名回调，并将错误或 panic 转换成应用错误。HTTP 服务、终端队列 Worker 和通过 `with_ticks()` 注册的命令运行已注册的周期任务。`foundation::host()` 返回当前服务、Worker 连接及队列列表或启用周期任务的命令名称。每次执行结束后开始计算下次间隔，`immediately()` 在启动时立即运行，`when(|host| host.is_server())` 筛选 HTTP 服务。`run_on_shutdown()` 在在途工作结束后、关停期限内执行最后一次。

## 运行并发任务 {#running-concurrent-tasks}

在应用内使用 `openrust::support::facades` 中的 `Concurrency`。在应用 Provider 中注册类型化任务，用 `Task::new(name, input)` 提交。默认 `process` 驱动为每个任务通过隐藏 Artisan 命令启动应用可执行文件。HTTP 和 Artisan 入口需要装配同一个任务 Provider。

`run` 按提交顺序返回。`run_named` 接收 `IndexMap` 并保留键和顺序。进程驱动支持为每个子进程设置可选 `Duration` 超时。收齐子进程结果后返回任务错误。丢弃尚在运行的进程调用会取消其子进程。`sync` 驱动在当前进程顺序运行任务。可通过 `CONCURRENCY_DRIVER` 或 `config/concurrency.rs` 的 `default` 选择默认驱动。进程任务沿用应用根目录和 Artisan 的 `--env` 所选环境文件。OpenRust 用受管进程执行并行任务。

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

## 延迟执行并发任务 {#deferring-concurrent-tasks}

调用 `Concurrency::defer(tasks)?` 可登记无需读取返回值的任务。应用在当前生命周期的结束阶段执行这些任务。

- **HTTP** 在发送状态码低于 400 的响应后执行。
- **Artisan** 在命令以状态码 0 返回后执行。
- **队列 worker** 在 `JobAttempted` 派发后执行，条件是本次尝试未失败且没有未处理的异常。任务主动释放且没有异常时，本次尝试也视为成功。`sync` 和 `deferred` 队列连接中的任务沿用外层 HTTP 或 Artisan 生命周期。

调用返回句柄的 `always()` 可覆盖错误响应、非零退出及已到达结束阶段的失败队列尝试。如果任务子进程在交回结果前被终止，该进程内登记的任务随之丢弃。硬超时队列任务交回结果后，由父 worker 执行延后任务，执行时间独立于原任务的超时预算。

在生命周期结束时，`process` 驱动为每项任务启动独立的 Artisan 子进程。子进程启动后，发起进程即可退出，任务仍可继续执行。子进程通过 stdin 接收输入。发起进程报告启动失败，子进程通过应用异常处理器报告各自的任务失败。如果需要结果或要等待任务完成，请使用 `run`。

`sync` 驱动在生命周期结束前，在当前进程按登记顺序完成任务。

任务接收延后回调实际执行时的公开和隐藏 Context。隔离任务在向父 Worker 交回回调时保存最终 Context，父 Worker 在 `JobAttempted` 后启动任务。登记后、到达相应边界前的变更会随任务传入。
