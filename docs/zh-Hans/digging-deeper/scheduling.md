# 任务调度

安装进程内周期任务前，可调用 `task::Ticks::validate()` 检查本组任务的间隔是否为零、抖动是否达到或超过间隔、名称是否为空或重复。应用启动时还会检查跨组重名和注入的服务。

## 定义调度

在 `app/console/mod.rs` 等参与编译的应用模块中，用 `#[schedule::tasks]` 定义调度任务。应用骨架会自动发现这些函数。定义需要读取已装配的应用配置时，将 `&dyn openrust::contracts::config::Repository` 作为第二个参数。

`inspire` 的调度默认关闭。可手动运行 `./artisan inspire` 查看引语。如需每小时运行一次，取消 `app/console/mod.rs` 中示例的注释。用 `./artisan schedule:list --json` 核对清单，每分钟运行 `./artisan schedule:run` 执行到期任务。

```rust
use openrust::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(#[allow(unused_variables)] schedule: &mut Schedule) {
    // schedule.command("inspire").hourly();
}
```

在应用 Builder 上调用 `with_schedule`，可以在定义任务时读取最终配置。Provider 可调用 `app.register_services`，再用 `registrar.schedule()` 登记任务。Artisan 依次收集 Provider 任务、自动发现的应用任务和 Builder 回调。

应用在 `boot()` 中执行完 `booted` 回调后，检查已声明任务的配置及注入的服务。无效声明返回 `openrust::foundation::StartupError::Schedule`。

```rust
use openrust::Application;

let builder = Application::configure_at(".".into()).with_schedule(|schedule, config| {
    if config.boolean("reports.enabled").unwrap_or_default() {
        schedule.command("reports:send").hourly();
    }
});
```

如需传播任务注册错误，使用 `with_schedule_fallible`。

```rust
use openrust::Application;

let builder = Application::configure().with_schedule_fallible(|schedule| {
    schedule.command("reports:send").daily_at("08:30")?.without_overlapping();
    Ok(())
});
```

用 `call` 登记可重复执行的异步函数或闭包，返回 `()` 或 `openrust::Result<()>`。回调可接收 `Inject<T>` 和 `Section<T>`，调度器在每次执行时从应用解析参数。接收 `&Application` 和 `&mut Output` 的回调使用 `call_with_output`。

```rust
use openrust::schedule::{self, Schedule};

#[schedule::tasks]
fn define_heartbeat(schedule: &mut Schedule) {
    schedule.call(|| async {}).name("heartbeat").every_minute();
}
```

向 `command` 传入 Artisan 命令行。调度器按引号拆分参数，保留 `$HOME` 等字面值。任务检查会拒绝语法错误及内置调度命令，Artisan 在静态和动态命令登记后校验目标名称。用 `args` 原样追加参数。测试环境之外，调度的 Artisan 命令在独立进程中运行。

用 `exec` 运行可执行程序。需要重定向或管道时，用 `shell` 运行可信脚本。两种任务均从应用根目录启动。

```rust
schedule.command("reports:send 'weekly digest'").args(["--format=csv"]);
schedule.exec("node").args(["scripts/report.js"]);
schedule.shell("node scripts/report.js > storage/logs/report.txt");
```

`command()` 只接受已注册的完整命令名或显式别名，不能使用交互式缩写。可以调度应用自定义的 `schedule:probe` 等命令，但 `command()` 和 `command_args()` 都不能调用内置调度命令。

### 调度队列任务

用 `schedule.job(job)` 调度类型化任务。每次执行时重新序列化任务并生成新 ID。用 `on_connection` 和 `on_queue` 覆盖任务路由。手工构造的载荷用 `job_payload` 调度。

```rust
schedule.job(SendDigest { account_id: 42 })
    .on_connection("database")
    .on_queue("reports")
    .daily();
```

用 `cron` 设置五字段表达式，用 `daily_at` 设置每日的本地时间，用 `every_minute` 或 `every_ten_seconds` 等子分钟频率运行重复任务。调度时区依次取 `app.schedule_timezone`、`app.timezone`、UTC。用 `timezone` 覆盖单个任务的时区。用 `environments`、`when` 和 `skip` 限制执行条件。夏令时切换时，同一本地时间可能出现两次，也可能被跳过。

### 异步调度条件

`when` 的条件返回 `true` 时允许执行任务，`skip` 的条件返回 `true` 时跳过任务。两者接收返回 `bool` 或 `openrust::Result<bool>` 的异步谓词，并从应用解析 `Inject<T>` 和 `Section<T>`。调度器依次检查时间窗口、`when` 和 `skip`。条件错误会在任务启动前报告失败，调度器继续处理其他任务。

```rust
schedule.command("reports:daily")
    .when(|| async { true })
    .skip(|| async { false });
```

接收 `&Application` 的同步条件用 `when_app` 或 `skip_app`。调度器先检查所有 `when` 和 `when_app`，再检查 `skip` 和 `skip_app`。从任务组继承的条件也遵循这个顺序。

用 `between("23:00", "04:00")` 限制任务在包含端点的 UTC 时间窗口内运行，用 `unless_between("23:00", "04:00")` 跳过窗口内的运行。窗口可以跨午夜，以 `schedule:run` 启动时的分钟为准，子分钟重复执行也沿用该分钟。调度组内条件累积。无效的窗口时间会导致 Artisan 调度注册失败。

使用 `every_two_minutes()` 至 `every_thirty_minutes()`、`hourly()`、`hourly_at(15)` 或 `every_two_hours()` 至 `every_six_hours()` 设置常用分钟和小时频率。`weekdays()`、`weekends()`、`sundays()` 至 `saturdays()` 可与这些频率及子分钟重复执行组合。例如 `weekdays().hourly_at(15)` 在工作日的每小时第 15 分钟运行。这些频率和星期方法也可作为调度组属性。

日历频率使用 `weekly()`、`weekly_on(Weekday::Monday, "08:00")` 和 `days([Weekday::Monday, Weekday::Wednesday])`，其中 `Weekday` 从 `openrust::console::scheduling` 导入。月度调度可用 `monthly()`、`monthly_on(15, "08:00")`、`days_of_month([1, 15]).at("09:30")`、`twice_monthly(1, 15, "08:00")` 或 `last_day_of_month("08:00")`。`quarterly()` 和 `yearly()` 在对应周期第一天的午夜运行，`quarterly_on(4, "14:00")` 和 `yearly_on(6, 1, "17:00")` 可指定日期和时间。这些方法使用任务配置的时区。原先每天两次的默认时段使用 `twice_daily(1, 13)`，`twice_daily_at(1, 13, 15)` 还可指定分钟。

### 维护模式 {#maintenance-mode}

应用进入[维护模式](../getting-started/configuration.md#maintenance-mode)后，默认跳过调度任务。需要在维护期间执行的任务，可在 `Schedule::configure` 中调用 `even_in_maintenance_mode()`。

```rust
schedule.command("inspire").even_in_maintenance_mode();
```

子分钟调度检测到维护模式后，会在本次运行余下的时间继续跳过普通任务。执行 `./artisan up` 后，下一次 `./artisan schedule:run` 可以重新执行普通任务。

### 暂停调度任务 {#pausing-scheduled-tasks}

运行 `./artisan schedule:pause` 暂停调度器，运行 `./artisan schedule:resume` 或别名 `./artisan schedule:continue` 恢复。暂停状态保存在应用的默认缓存中。多个进程需要共享暂停状态时，使用同一默认缓存和命名空间。调度互斥锁可通过 `schedule.use_cache(...)` 选择缓存。

在 `Schedule::configure` 中调用 `even_when_paused()`，可让指定任务在暂停期间仍符合执行条件。

```rust
schedule.command("inspire").even_when_paused();
```

子分钟调度在同一轮中可感知暂停和恢复，已经开始的任务会继续执行。可在 `Schedule::configure` 中调用 `schedule.do_not_allow_pausing()` 禁用应用的暂停功能。可监听 `openrust::console::events` 中的 `SchedulePaused`、`ScheduleResumed` 和 `ScheduledTaskSkipped`。

### 调度组 {#schedule-groups}

在 `Schedule::configure` 中用 `group` 为多个任务设置共同的调度属性。创建调度组前至少设置一个属性。

```rust
schedule
    .timezone(openrust::support::Date::timezone("Asia/Tokyo").expect("known IANA time zone"))
    .daily_at("17:00")?
    .group(|schedule| {
        schedule.command("inspire");
        Ok(())
    })?;
```

嵌套组继承外层设置。嵌套组和单个任务都可覆盖时区、频率等设置。过滤条件会累积。临时设置的属性仅应用于下一次任务注册。退出调度组后恢复外围设置。

## 防止重叠与单机执行

具名前台异步回调可用 `event.without_overlapping_renewing(30.seconds())?`，在前置钩子前复核所有权，每十秒续租。超时、缓存报错或丢失租约时停止轮询回调，并将任务标记为失败。阻塞代码、独立启动的任务和已经发出的外部操作无法随之停止。需要拒绝旧持有者写入时请配合数据库栅栏。此选项不适用于命令、后台进程或队列任务。

`without_overlapping()` 在执行期间持有缓存锁，任务完成或报错后释放。默认租期为 24 小时。导入 `openrust::time::ToSpan` 后可用 `without_overlapping_for(10.minutes())?` 调整。也支持标准库时长和整数分钟，租期必须大于零。`on_one_runner()` 为每个事件在每分钟选出一个执行者。回调或队列任务启用互斥前，需要用 `name` 设置稳定且唯一的名称。

同时启用这两个选项时，调度器在选举前检查重叠锁。如果检查时上一次执行仍持有锁，同一分钟内的后续调度可以在锁释放后参与选举。

`on_one_server()` 仍可作为别名使用。任务和任务组都可以通过 `environments(["production", "staging"])` 限定运行环境，空列表表示不限制。

选举锁和防重叠锁的键现在包含分钟内的重复间隔。新旧版本的锁键不同，升级时先停止所有旧调度器，等待在途任务结束，再启动新版本。

跨实例互斥要求所有执行者使用同一共享缓存存储及命名空间。可以使用应用默认的共享存储，或用 `schedule.use_cache("redis")` 指定。

## 运行调度器

在系统调度器中每分钟调用 `./artisan schedule:run`，也可以在终端运行 `./artisan schedule:work`。常驻进程在每分钟开始时启动一个新的 `schedule:run` 进程，即使上一轮仍在运行。收到 SIGTERM 或 Ctrl+C 后停止启动新进程，并等待已启动的进程结束。用 `./artisan schedule:list` 查看表达式和下一次执行时间。`schedule:run --silent-when-idle` 隐藏没有任务运行时的提示，`--whisper` 是其别名。

要筛选列表，可为每个环境传一次 `--environment`。能在任意指定环境运行的任务都会显示，未限制环境的任务也会显示。用 `--next` 按下次运行时间排序。时间默认按 `app.timezone` 显示，可用 `--timezone` 指定 IANA 时区。列表用任务下次 cron 触发时的时区偏移转换表达式。跨日时，一个表达式可能拆成多行。转换无法保留日历规则时，列表显示原表达式。任务仍按原调度配置触发。

```sh
./artisan schedule:list --environment=staging --environment=production --next --timezone=Asia/Kolkata
```

使用 `--json` 输出数组，包含表达式、命令、描述、下次触发时间、时区、互斥锁状态、重复间隔、适用环境和单服务器标记。空调度表输出 `[]`。

```sh
./artisan schedule:list --json --next --timezone=UTC
```

终端列表显示相对触发时间、重复间隔及任务是否持有互斥锁。使用 `-v` 查看带时区偏移的绝对时间和任务描述。Artisan 任务在详细模式下会显示当前二进制路径及 `artisan`。用 `--no-ansi` 去掉终端颜色。JSON 输出始终是纯文本。

```sh
./artisan schedule:list -v --no-ansi
```

有子分钟任务时，`schedule:run` 持续到当前分钟结束。`./artisan schedule:interrupt` 通过所选缓存存储通知当前分钟的重复循环退出。任务错误交给异常报告器，其他到期任务继续执行。只要有一个任务失败，`schedule:run` 就会以状态码 1 退出。独立的常驻调度器继续等待下一分钟。

用 `./artisan schedule:test --name=reports:daily` 在前台立即运行选定任务。在交互式终端中可省略 `--name`，从已登记任务中选择。用 `./artisan schedule:clear-cache` 清理已登记任务的重叠锁，包括共享 Redis 中的锁。

### 按顺序运行任务 {#running-tasks-in-order}

到期任务按登记顺序启动，默认可以并发运行。对任务调用 `blocking()` 后，调度器会等该任务及其钩子完成，再启动后续任务。已启动的任务继续执行。在调度组上调用 `blocking()` 会将其应用到组内每个任务。

```rust
schedule.call(refresh_catalog).blocking();
schedule.call(publish_catalog);
```

子分钟任务到达下次运行时间时，如果上一次仍在执行，调度器会跳过本次触发。调度器收到关闭信号后等待已启动的任务结束。

### 测试调度任务 {#testing-scheduled-tasks}

调度器使用 `TestApp` 时钟判断任务是否到期，并计算 `schedule:list` 显示的下次运行时间。显式设置的 `Schedule::use_clock` 优先。分钟内重复任务正在生效时，`schedule:list` 显示下一次秒级触发时间。分钟内重复任务仍按实际经过时间计时。详见[控制测试时间](../testing/mocking.md#interacting-with-time)。

```rust
use openrust::{support::facades::Schedule, testing::TestApp};

#[tokio::test]
async fn runs_a_task_with_a_frozen_clock() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| {
        builder.with_artisan_commands(|_| Schedule::configure(|schedule| {
            schedule.do_not_allow_pausing();
            schedule.call_with_output(|_, output| Box::pin(async move {
                output.stdout.push_str("scheduled task ran\n");
                Ok(())
            })).every_minute();
            Ok(())
        }))
    })?;

    app.freeze_second().await?;
    app.artisan(["schedule:run"]).await
        .assert_successful()
        .expects_output("scheduled task ran");
    Ok(())
}
```

## 任务输出 {#task-output}

用 `send_output_to` 覆盖文件，用 `append_output_to` 追加。两者均捕获调度 Artisan 命令与系统可执行程序的标准输出和标准错误，包括非零退出时的输出。相对路径以应用根目录为基准。

```rust
schedule.command("reports:daily").send_output_to("storage/logs/daily.log");
schedule.command("reports:audit").append_output_to("storage/logs/audit.log");
```

用 `emailOutputTo(["ops@example.com"])` 在任务运行后发送非空输出。用 `emailOutputOnFailure(["ops@example.com"])` 仅在任务失败时发送，即使输出为空也会发送。两者使用应用邮件器。

## 任务钩子 {#task-hooks}

用 `before`、`after`、`on_success` 和 `on_failure` 为单个任务或调度组注册钩子。`before` 接收异步回调，可带 `Inject<T>` 和 `Section<T>` 参数。完成钩子的首个参数是 `Event<TaskResult>`，其后可接收注入的服务或配置段。

```rust
use openrust::{event::Event, schedule::TaskResult};

schedule
    .command("inspire")
    .send_output_to("storage/logs/quote.log")
    .after(|result: Event<TaskResult>| async move {
        if let Some(output) = &result.output {
            let text = output.text().await?;
            assert!(!text.is_empty());
        }
        Ok(())
    });
```

`before` 失败时跳过任务，调度器仍按任务结果调用类型化完成钩子。完成钩子按注册顺序运行，前一个完成钩子失败后，后续钩子仍读取原始任务结果。`TaskResult` 提供 `succeeded()`、`exit_code`、`error`、`duration` 以及已配置的输出文件。输出文件支持 `path()`、`text()`、`bytes()` 和 `stream()`。嵌套组继承外层钩子。

接收 `&Application` 和 `&mut Output` 的回调使用 `before_io`、`after_io`、`on_success_io` 和 `on_failure_io`。`then` 是 `after_io` 的别名。

用 `then_with_output`、`on_success_with_output` 或 `on_failure_with_output` 让钩子的第三个参数接收输出字节。第二个参数传入 `true` 时跳过空输出。指定输出文件时，钩子读取完整文件，追加模式也包含之前运行的内容。

### URL 探测 {#pinging-urls}

用 `ping_before`、`then_ping`、`ping_on_success` 和 `ping_on_failure` 在对应钩子发送 HTTP GET 请求。`If` 变体依次接收布尔值和 URL。请求失败会报告异常，调度继续执行。

## 后台任务 {#background-tasks}

对调度命令或可执行程序调用 `run_in_background()`。OpenRust 在同一应用二进制的独立进程中执行任务及后置钩子。父进程先运行前置钩子，可在任务仍运行时退出。与 `without_overlapping()` 一起使用时，选择文件或 Redis 等共享缓存。

在任务或任务组上调用 `user("account")`，可在 Unix 上以指定账户运行 Artisan 命令和可执行程序。调度器的账户需要通过非交互式 `sudo` 切换到指定账户的权限。指定账户需要能访问应用目录并写入配置的输出文件。后台任务的结束钩子也以该账户运行，需要能访问共享缓存。回调和派发队列任务在调度器进程中运行。Windows 使用调度器的账户执行命令。

子进程完成任务并释放锁后派发 `ScheduledBackgroundTaskFinished`。事件携带任务和退出码，也覆盖任务失败。应用装配时为 `console.scheduled_background_task_finished` 注册监听器。

在 Windows ARM64 上，后台子进程使用同一个应用可执行文件。命令成功、非零退出或后置钩子失败后，文件缓存和 Redis 缓存均可释放重叠锁。父进程退出后，调用方即可从其 stdout 和 stderr 读到 EOF，后台任务可以继续执行。

## 事件 {#events}

通过 `Event<ScheduledTaskFailed>` 等类型监听 `openrust::schedule::events` 中的调度事件。`ScheduledTaskStarting` 和 `ScheduledTaskSkipped` 提供 `task`。完成钩子和解锁之后，`ScheduledTaskFinished` 提供 `result`，任务失败时随后以相同结果派发 `ScheduledTaskFailed`。过滤器或申请锁报错只派发 `ScheduledTaskFailed`。类型化监听器报错会使调度命令失败，但不会中断其他任务。

下文介绍 `openrust::console::events` 中的事件。

从 `openrust::console::events` 导入调度事件类型，并在应用装配作用域注册监听器。示例使用自定义的 `ScheduleEvents` 监听器和将注册错误转为 `ConsoleError` 的 `console_error`。

```rust
let listener = Arc::new(ScheduleEvents::default());
for name in [
    "console.scheduled_task_starting",
    "console.scheduled_task_finished",
    "console.scheduled_task_failed",
    "console.scheduled_task_skipped",
] {
    Event::listen(name, listener.clone(), Delivery::Sync).map_err(console_error)?;
}
```

前台任务执行前派发 `ScheduledTaskStarting`。命令执行结束时派发 `ScheduledTaskFinished`，退出码非零时接着派发 `ScheduledTaskFailed`。执行抛错时，开始事件之后派发失败事件。完成和失败事件携带耗时 `Duration`，失败事件还携带异常。

任务因过滤条件、暂停、单机选举或重叠锁被跳过时派发 `ScheduledTaskSkipped`。

## 长任务回调

用 `Schedule::when_task_runs_longer_than(Duration, callback)` 监听运行时间严格大于阈值的已完成或失败任务。相等不触发，失败事件没有 runtime 时也不触发。回调接收任务和 Duration；不会增加另一套计时器。后台父进程完成事件与后台子进程的后续完成事件应按实际事件分别处理。
