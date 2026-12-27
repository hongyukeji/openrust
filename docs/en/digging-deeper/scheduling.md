# Task Scheduling

Call `task::Ticks::validate()` before installing a group of process-local ticks to check for zero intervals, jitter at least as long as the interval, and empty or duplicate names. Application startup also checks names across groups and injected services.

## Defining schedules

Define scheduled tasks with `#[schedule::tasks]` in a compiled application module such as `app/console/mod.rs`. The application skeleton discovers these functions automatically. If a function needs the resolved application configuration, add a second parameter of type `&dyn openrust::contracts::config::Repository`.

The `inspire` schedule is off by default. Run `./artisan inspire` to print a quote on demand. To run it hourly, uncomment the example in `app/console/mod.rs`. Check the result with `./artisan schedule:list --json`. Run `./artisan schedule:run` every minute to execute due tasks.

```rust
use openrust::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(#[allow(unused_variables)] schedule: &mut Schedule) {
    // schedule.command("inspire").hourly();
}
```

Use `with_schedule` on the application builder to read the final configuration while defining tasks. Providers can register tasks through `app.register_services` and `registrar.schedule()`. Artisan collects provider tasks first, followed by discovered application tasks and the builder callback.

During `boot()`, the application checks declared task settings and injected services after the `booted` callbacks. Invalid declarations return `openrust::foundation::StartupError::Schedule`.

```rust
use openrust::Application;

let builder = Application::configure_at(".".into()).with_schedule(|schedule, config| {
    if config.boolean("reports.enabled").unwrap_or_default() {
        schedule.command("reports:send").hourly();
    }
});
```

Use `with_schedule_fallible` to propagate errors from task registration.

```rust
use openrust::Application;

let builder = Application::configure().with_schedule_fallible(|schedule| {
    schedule.command("reports:send").daily_at("08:30")?.without_overlapping();
    Ok(())
});
```

Use `call` with a reusable async function or closure that returns `()` or `openrust::Result<()>`. Its arguments can include `Inject<T>` and `Section<T>`. The scheduler resolves them from the application each time the task runs. Use `call_with_output` for callbacks that take `&Application` and `&mut Output`.

```rust
use openrust::schedule::{self, Schedule};

#[schedule::tasks]
fn define_heartbeat(schedule: &mut Schedule) {
    schedule.call(|| async {}).name("heartbeat").every_minute();
}
```

Pass an Artisan command line to `command`. The scheduler splits quoted words and preserves literal values such as `$HOME`. Malformed lines and built-in scheduler commands fail task validation. Artisan checks command names after static and dynamic commands are registered. Use `args` to append values exactly as supplied. Outside the testing environment, the scheduled Artisan command runs in a separate process.

Use `exec` for an executable and `shell` for a trusted script that needs redirection or pipes. Both start from the application base path.

```rust
schedule.command("reports:send 'weekly digest'").args(["--format=csv"]);
schedule.exec("node").args(["scripts/report.js"]);
schedule.shell("node scripts/report.js > storage/logs/report.txt");
```

Use a registered command name or an explicit alias with `command()`. Interactive abbreviations are not accepted. You can schedule application commands such as `schedule:probe`, but neither `command()` nor `command_args()` can invoke built-in scheduler commands.

### Scheduling queued jobs

Pass a typed job to `schedule.job(job)`. Each run serializes the job again and allocates a new job ID. `on_connection` and `on_queue` override the job's routing. Use `job_payload` to schedule a manually constructed payload.

```rust
schedule.job(SendDigest { account_id: 42 })
    .on_connection("database")
    .on_queue("reports")
    .daily();
```

Use `cron` for a five-field expression, `daily_at` for a daily wall-clock time, and `every_minute` or a sub-minute frequency such as `every_ten_seconds` for repeated tasks. The scheduler uses `app.schedule_timezone`, then `app.timezone`, then UTC. Use `timezone` to override it for one task. `environments`, `when` and `skip` filter execution. At daylight-saving transitions a local time can occur twice or be skipped.

### Async task conditions

Use `when` to run a task when a condition returns `true`. Use `skip` to exclude a task when its condition returns `true`. Both accept async predicates returning `bool` or `openrust::Result<bool>`, and resolve any `Inject<T>` and `Section<T>` arguments from the application. The scheduler checks time windows, then the `when` conditions, then the `skip` conditions. A condition error fails that task before it starts and leaves other tasks eligible to run.

```rust
schedule.command("reports:daily")
    .when(|| async { true })
    .skip(|| async { false });
```

Use `when_app` and `skip_app` for synchronous conditions taking `&Application`. The scheduler checks all `when` and `when_app` conditions before it checks `skip` or `skip_app`, including conditions inherited from a group.

Use `between("23:00", "04:00")` to run within an inclusive UTC time window and `unless_between("23:00", "04:00")` to skip it. Windows may cross midnight and use the minute in which `schedule:run` started, including sub-minute repetitions. Conditions accumulate within schedule groups. Invalid window times cause Artisan schedule registration to fail.

Use `every_two_minutes()` through `every_thirty_minutes()`, `hourly()`, `hourly_at(15)`, or `every_two_hours()` through `every_six_hours()` for common minute and hour intervals. The weekday methods `weekdays()`, `weekends()`, and `sundays()` through `saturdays()` compose with these frequencies and with sub-minute repeats. For example, `weekdays().hourly_at(15)` runs at minute 15 on weekdays. The same frequency and weekday methods can be used as schedule group attributes.

For calendar frequencies, use `weekly()`, `weekly_on(Weekday::Monday, "08:00")`, and `days([Weekday::Monday, Weekday::Wednesday])` with `openrust::console::scheduling::Weekday`. Use `monthly()`, `monthly_on(15, "08:00")`, `days_of_month([1, 15]).at("09:30")`, `twice_monthly(1, 15, "08:00")`, or `last_day_of_month("08:00")` for monthly schedules. `quarterly()` and `yearly()` run on the first day of their respective periods at midnight, while `quarterly_on(4, "14:00")` and `yearly_on(6, 1, "17:00")` specify the date and time. These methods use the task's configured time zone. `twice_daily(1, 13)` retains the earlier default hours, and `twice_daily_at(1, 13, 15)` sets the minute as well.

### Maintenance mode {#maintenance-mode}

By default, scheduled tasks are skipped while the application is in [maintenance mode](../getting-started/configuration.md#maintenance-mode). To keep a task eligible during maintenance, add `even_in_maintenance_mode()` inside `Schedule::configure`.

```rust
schedule.command("inspire").even_in_maintenance_mode();
```

When a sub-minute run observes maintenance mode, ordinary tasks stay suspended until that run ends. After `./artisan up`, the next `./artisan schedule:run` can run ordinary tasks again.

### Pausing scheduled tasks {#pausing-scheduled-tasks}

Pause the scheduler with `./artisan schedule:pause`. Resume it with `./artisan schedule:resume` or its alias `./artisan schedule:continue`. The pause is stored in the application's default cache, so use a shared default cache and namespace when separate scheduler processes must see the same state. Use `schedule.use_cache(...)` to select the store for scheduling mutexes.

Add `even_when_paused()` inside `Schedule::configure` to keep a task eligible while the scheduler is paused.

```rust
schedule.command("inspire").even_when_paused();
```

Sub-minute runners observe both pause and resume during the same run. A pause lets a running task finish. To disable pausing for an application, call `schedule.do_not_allow_pausing()` inside `Schedule::configure`. Listen for `SchedulePaused`, `ScheduleResumed`, and `ScheduledTaskSkipped` from `openrust::console::events`.

### Schedule groups {#schedule-groups}

Apply shared scheduling attributes to multiple tasks with `group` inside `Schedule::configure`. Set at least one attribute before opening a group.

```rust
schedule
    .timezone(openrust::support::Date::timezone("Asia/Tokyo").expect("known IANA time zone"))
    .daily_at("17:00")?
    .group(|schedule| {
        schedule.command("inspire");
        Ok(())
    })?;
```

Nested groups inherit the outer settings. A nested group or individual task can override settings such as time zone and frequency. Conditions accumulate. Attributes configured for a single task apply to its next registration. Registrations after the group resume the surrounding settings.

## Preventing overlaps and selecting one server

For a named foreground async callback, `event.without_overlapping_renewing(30.seconds())?` checks ownership before the hooks and renews the lease every ten seconds. A timeout, cache error or lost lease stops polling the callback and fails the task. This cannot interrupt blocking code, detached work or effects already sent. Use a database fence for writes that must reject stale owners. This option does not cover commands, background processes or queued jobs.

`without_overlapping()` holds a cache lock during execution and releases it on completion, including task errors. Its default lease is 24 hours. Import `openrust::time::ToSpan` and call `without_overlapping_for(10.minutes())?` to set a different lease. Standard durations and integer minutes are also accepted. The lease must be positive. `on_one_runner()` elects one runner for an event in each minute. Give a callback or job a stable, distinct `name` before enabling either mutex.

When both options are enabled, the scheduler checks the overlap lock before electing a runner. If an earlier execution still holds the lock at that check, a later invocation in the same minute can claim the election once the lock is released.

`on_one_server()` remains an alias. Use `environments(["production", "staging"])` on a task or a group to restrict where it runs. An empty list allows all environments.

The election and overlap lock keys now include the sub-minute interval. Stop all old runners and let active tasks finish before starting the new runners. Old and new versions use different keys.

All runners must use the same shared cache store and namespace for cross-server locking. Use the application's default shared store or select one with `schedule.use_cache("redis")`.

## Running the scheduler

Call `./artisan schedule:run` each minute from your process scheduler, or run `./artisan schedule:work` from a terminal. The worker starts a fresh `schedule:run` process at the start of each minute, even when the previous process is still running. On SIGTERM or Ctrl+C it stops starting processes and waits for those already running. Use `./artisan schedule:list` to see expressions and upcoming run times. `schedule:run --silent-when-idle` hides the message when no task runs. `--whisper` is an alias.

To filter the list, pass `--environment` once per environment. A task appears if it can run in any requested environment, and tasks without an environment restriction always appear. Use `--next` to sort by the next run. By default, times use `app.timezone`. Set `--timezone` to an IANA timezone to change the displayed timestamps. The list converts each cron expression using the timezone offset at the next cron occurrence. An expression can produce several rows when times cross a day boundary. When a conversion cannot preserve the calendar rules, the list keeps the original expression. The task itself still runs on its configured schedule.

```sh
./artisan schedule:list --environment=staging --environment=production --next --timezone=Asia/Kolkata
```

Use `--json` to return an array with each expression, command, description, next due date, timezone, mutex state, repeat interval, environments, and single-server flag. An empty schedule returns `[]`.

```sh
./artisan schedule:list --json --next --timezone=UTC
```

The terminal list shows relative due times, repeat intervals, and whether a task holds a mutex. Use `-v` for the absolute timestamp with its timezone offset and the task description. For Artisan tasks, verbose mode shows the running binary followed by `artisan`. Pass `--no-ansi` to remove terminal colors. JSON output is always plain.

```sh
./artisan schedule:list -v --no-ansi
```

Sub-minute tasks keep `schedule:run` active through the end of the current minute. `./artisan schedule:interrupt` signals repeat loops in that minute through the selected cache store. Task failures go to the exception reporter and remaining due tasks still run. `schedule:run` exits with status 1 if any task fails. A failed run leaves the standalone worker running for the next minute.

Use `./artisan schedule:test --name=reports:daily` to run a selected task immediately in the foreground. With an interactive terminal, omit `--name` to select from the registered tasks. Use `./artisan schedule:clear-cache` to remove overlap locks for registered tasks, including locks in the shared Redis store.

### Running tasks in order {#running-tasks-in-order}

Due tasks start in registration order and can run concurrently. Call `blocking()` on a task to delay the start of later tasks until it and its hooks finish. Tasks already running continue. Call `blocking()` on a schedule group to apply it to each task in the group.

```rust
schedule.call(refresh_catalog).blocking();
schedule.call(publish_catalog);
```

If a sub-minute task is still running when its next interval arrives, the scheduler skips that occurrence. On shutdown, the scheduler waits for tasks that have already started.

### Testing scheduled tasks {#testing-scheduled-tasks}

The scheduler uses the `TestApp` clock to decide when tasks are due and to compute the next times shown by `schedule:list`. An explicit `Schedule::use_clock` takes precedence. In an active repeat minute, `schedule:list` shows the next seconds boundary. Sub-minute timers still measure elapsed time. See [Testing time](../testing/mocking.md#interacting-with-time).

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

## Task output {#task-output}

Use `send_output_to` to replace a file or `append_output_to` to append to it. Both capture stdout and stderr from scheduled Artisan commands and executables, including commands that exit unsuccessfully. Relative paths are resolved from the application root.

```rust
schedule.command("reports:daily").send_output_to("storage/logs/daily.log");
schedule.command("reports:audit").append_output_to("storage/logs/audit.log");
```

Use `emailOutputTo(["ops@example.com"])` to send nonempty output after a run. `emailOutputOnFailure(["ops@example.com"])` sends only on a failed run, including failures without output. Both use the application mailer.

## Task hooks {#task-hooks}

Attach `before`, `after`, `on_success`, and `on_failure` to a task or a schedule group. `before` takes an async callback with optional `Inject<T>` and `Section<T>` arguments. Completion hooks take `Event<TaskResult>` first, followed by any injected services or configuration sections.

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

An error from `before` prevents the task from running. The scheduler still calls typed completion hooks selected by the task outcome. They run in registration order and each sees the original result, even if an earlier completion hook failed. `TaskResult` exposes `succeeded()`, `exit_code`, `error`, `duration`, and the configured output file with `path()`, `text()`, `bytes()`, and `stream()`. Nested groups inherit the outer hooks.

Use `before_io`, `after_io`, `on_success_io`, and `on_failure_io` for callbacks taking `&Application` and `&mut Output`. `then` is an alias for `after_io`.

Use `then_with_output`, `on_success_with_output`, or `on_failure_with_output` for a hook that receives captured bytes as its third argument. Pass `true` as the second argument to skip empty output. An explicit output file supplies its full contents, including earlier runs in append mode.

### Pinging URLs {#pinging-urls}

Use `ping_before`, `then_ping`, `ping_on_success`, and `ping_on_failure` to send HTTP GET requests at the corresponding hook. Their `If` variants take a boolean followed by the URL. Failed requests are reported and the scheduler continues.

## Background tasks {#background-tasks}

Call `run_in_background()` on a scheduled command or executable. OpenRust runs the task and its after hooks in a separate instance of the application binary. The parent runs the before hooks and can exit while the task continues. Use a shared cache store such as file or Redis with `without_overlapping()`.

Use `user("account")` on a task or group to run scheduled Artisan commands and executables under that account on Unix. The scheduler's account needs non-interactive `sudo` permission to switch to the selected account. Give the selected account access to the application directory and write access to configured output files. For background tasks, this account also runs the completion hooks and must be able to reach the shared cache. Callbacks and queued-job dispatch run in the scheduler process. On Windows, commands use the scheduler's account.

`ScheduledBackgroundTaskFinished` is dispatched by the child after completion and lock release. It carries the task and exit code, including on failure. Register listeners for `console.scheduled_background_task_finished` during application assembly.

On Windows ARM64, the background child uses the same application executable. File and Redis caches both support releasing the overlap lock after success, a nonzero command exit, or a failed after hook. When the parent exits, callers capturing its stdout and stderr can read EOF while the background task is still running.

## Events {#events}

Listen for typed events from `openrust::schedule::events` with `Event<ScheduledTaskFailed>` or another lifecycle event. `ScheduledTaskStarting` and `ScheduledTaskSkipped` expose `task`. `ScheduledTaskFinished` exposes `result` after completion hooks and lock release. A failed task then emits `ScheduledTaskFailed` with the same result. A filter or lock acquisition error emits only `ScheduledTaskFailed`. A typed listener error fails the run without stopping other tasks.

The following events use `openrust::console::events`.

Import the scheduling event types from `openrust::console::events`. Register a listener in the application assembly scope. This example assumes a `ScheduleEvents` listener and a `console_error` adapter that converts registration errors to `ConsoleError`.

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

A foreground task emits `ScheduledTaskStarting` before execution. A completed command emits `ScheduledTaskFinished`, followed by `ScheduledTaskFailed` if the exit status is nonzero. An execution error emits `ScheduledTaskFailed` after the starting event. The finished and failed events include the elapsed `Duration`. The failed event also carries the exception.

A task skipped by a filter, pause, server election, or overlap lock emits `ScheduledTaskSkipped`.

## Long-running task callbacks

Use `Schedule::when_task_runs_longer_than(Duration, callback)` for finished or failed tasks whose runtime is strictly greater than the threshold. Equality does not trigger it, nor does a failure without runtime. The callback receives the task and duration; it uses existing lifecycle events. Distinguish the background parent’s finish event from the child’s later completion event.
