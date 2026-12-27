use std::{
    borrow::Cow,
    error::Error,
    ffi::OsString,
    fmt::Write as _,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, SystemTime},
};

use clap::{Arg, ArgAction};
use futures_util::stream::{FuturesUnordered, StreamExt as _};
use jiff::{SignedDuration, Timestamp, Zoned, tz::TimeZone};
use tokio::time::{Instant, sleep_until};
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;

use crate::{
    cache::{Repository, Ttl, Value},
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output, OutputVerbosity,
        events::{
            SchedulePaused, ScheduleResumed, ScheduledBackgroundTaskFinished, ScheduledTaskFailed,
            ScheduledTaskFinished, ScheduledTaskSkipped, ScheduledTaskStarting,
        },
    },
    container::EnvironmentResult,
    contracts::cache::Repository as _,
    contracts::{container::Container as _, foundation::Application as _},
    foundation::{
        Application,
        observability::{self, Operation as ObservedOperation, Outcome as ObservedOutcome},
    },
    support::facades::{Cache, Event as Events},
};

use super::{
    CacheEventMutex, CacheSchedulingMutex, Event, EventMutex, Schedule, SchedulingMutex, TaskInfo,
    TaskOutput, TaskResult, cron_expression_timezone_converter, error,
    event::{Action, console_error},
    schedule_list_output::{ListedEvent, display_json, display_text},
    task_process,
};

const PAUSED: &str = "illuminate:schedule:paused";

enum TaskOutcome {
    Succeeded,
    NonZeroExit(Option<i32>, ConsoleError),
}

#[derive(PartialEq, Eq)]
enum AttemptOutcome {
    Skipped,
    Succeeded,
    Failed(&'static str, Option<i32>),
}

use crate::schedule::events as lifecycle;

struct Executed {
    outcome: Result<TaskOutcome, ConsoleError>,
    result: TaskResult,
}

async fn emit(app: &Application, event: impl Send + Sync + 'static) -> bool {
    let dispatched =
        crate::errors::panic::catch(false, async move { crate::event::dispatch(event).await })
            .await
            .unwrap_or_else(|panic| Err(panic.into_error()));
    if let Err(error) = dispatched {
        let _ = app.report(&console_error(error)).await;
        return true;
    }
    false
}

async fn emit_finished(
    app: &Application,
    mut result: TaskResult,
    release: &Result<(), ConsoleError>,
) -> bool {
    if let Err(error) = release {
        result
            .error
            .get_or_insert_with(|| crate::Error::from(error.clone()));
    }
    let failed = emit(
        app,
        lifecycle::ScheduledTaskFinished {
            result: result.clone(),
        },
    )
    .await;
    if result.error.is_some() {
        emit(app, lifecycle::ScheduledTaskFailed { result }).await;
        return true;
    }
    failed
}

struct TaskCompletion {
    outcome: Result<TaskOutcome, ConsoleError>,
    captured: Vec<u8>,
    run_legacy: bool,
}

impl TaskCompletion {
    fn failed(error: ConsoleError) -> Self {
        Self {
            outcome: Err(error),
            captured: Vec::new(),
            run_legacy: false,
        }
    }
}

async fn complete_task(
    app: &Application,
    output: &mut Output,
    event: &Event,
    completion: TaskCompletion,
    duration: Duration,
    recorded_timezone: Option<&TimeZone>,
    scheduler_command: &'static str,
) -> Executed {
    let TaskCompletion {
        outcome,
        captured,
        run_legacy,
    } = completion;
    let (exit_code, error) = match &outcome {
        Ok(TaskOutcome::Succeeded) => (Some(0), None),
        Ok(TaskOutcome::NonZeroExit(code, error)) => (*code, Some(error)),
        Err(error) => (None, Some(error)),
    };
    let result = crate::event::Event::__new(Arc::new(TaskResult {
        task: task_info(event),
        exit_code,
        error: error.map(|error| {
            error
                .source()
                .and_then(crate::Error::from_boxed_ref)
                .unwrap_or_else(|| crate::Error::from(error.clone()))
        }),
        duration: duration.into(),
        output: event
            .destination
            .as_ref()
            .map(|destination| TaskOutput(app.base_path().join(&destination.path))),
    }));
    let hooks = event
        .call_after_hooks(
            app,
            output,
            &result,
            run_legacy.then_some(captured.as_slice()),
            recorded_timezone,
            scheduler_command,
        )
        .await;
    let mut result = (*result).clone();
    if let Err(error) = &hooks {
        result
            .error
            .get_or_insert_with(|| crate::Error::from(error.clone()));
    }
    Executed {
        outcome: hooks.and(outcome),
        result,
    }
}

fn task_info(event: &Event) -> TaskInfo {
    let (command, arguments) = match &event.action {
        Action::Command(args) | Action::Exec(args) => match args.split_first() {
            Some((command, arguments)) => (Some(command.to_string_lossy().into_owned()), arguments),
            None => (None, &[][..]),
        },
        Action::Shell(script) => (Some(script.clone()), &[][..]),
        _ => (None, &[][..]),
    };
    TaskInfo {
        name: event.get_summary_for_display(),
        command,
        arguments: arguments
            .iter()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect(),
        expression: event.cron_text.clone(),
    }
}

async fn trace_task(
    app: &Application,
    event: &Event,
    task: ConsoleFuture<'_, Executed>,
) -> Executed {
    let name = match (&event.description, &event.action) {
        (Some(name), _) => Cow::Borrowed(name.as_str()),
        (None, Action::Callback(..)) => Cow::Borrowed("Closure"),
        (None, Action::Job(payload, _)) => Cow::Borrowed(payload.name()),
        (None, Action::Command(args) | Action::Exec(args)) => args
            .first()
            .map_or(Cow::Borrowed(""), |program| program.to_string_lossy()),
        (None, Action::Shell(script)) => Cow::Borrowed(script.as_str()),
    };
    let span = tracing::info_span!(
        target: "schedule",
        "scheduled_task",
        task = name.as_ref(),
        otel.name = name.as_ref(),
        otel.status_code = tracing::field::Empty,
        sentry.name = name.as_ref(),
        sentry.op = "schedule.task",
        error.type = tracing::field::Empty,
    );
    let result = observability::begin(
        app.container(),
        ObservedOperation::ScheduledTask { name: &name },
    )
    .run(task, |result| match &result.outcome {
        Ok(TaskOutcome::Succeeded) => ObservedOutcome::Command(0),
        Ok(TaskOutcome::NonZeroExit(code, _)) => ObservedOutcome::Command(code.unwrap_or(1)),
        Err(_) => ObservedOutcome::Failed,
    })
    .instrument(span.clone())
    .await;
    if !matches!(result.outcome, Ok(TaskOutcome::Succeeded)) {
        span.record("otel.status_code", "ERROR");
        #[cfg(feature = "opentelemetry")]
        match &result.outcome {
            Ok(TaskOutcome::NonZeroExit(Some(code), _)) => {
                observability::failure::exit(&span, *code)
            }
            Ok(TaskOutcome::NonZeroExit(None, _)) => {
                observability::failure::record(&span, "signal", "the process exited with a signal")
            }
            Err(error) => observability::failure::error(&span, error, "scheduled task failed"),
            _ => {}
        }
    }
    result
}

#[derive(Clone, Copy)]
enum Operation {
    Run,
    List,
    Interrupt,
    Work,
    Pause,
    Resume,
    Background,
    ClearCache,
    Test,
}

/// Runs events registered during Artisan bootstrap.
pub struct ScheduleRunCommand {
    definition: CommandDefinition,
    schedule: Arc<Schedule>,
    artisan: Arc<Artisan>,
    operation: Operation,
}

const SCHEDULER_COMMANDS: &[(Operation, &str, &str)] = &[
    (
        Operation::Run,
        "schedule:run",
        "Run the scheduled tasks that are due",
    ),
    (Operation::List, "schedule:list", "List all scheduled tasks"),
    (
        Operation::Interrupt,
        "schedule:interrupt",
        "Interrupt running scheduler loops",
    ),
    (
        Operation::Work,
        "schedule:work",
        "Run the scheduler continuously",
    ),
    (Operation::Pause, "schedule:pause", "Pause the scheduler"),
    (Operation::Resume, "schedule:resume", "Resume the schedule"),
    (
        Operation::ClearCache,
        "schedule:clear-cache",
        "Remove cached scheduler locks",
    ),
    (Operation::Test, "schedule:test", "Run a scheduled command"),
    (
        Operation::Background,
        "schedule:finish",
        "Complete a background scheduled task",
    ),
];

pub(super) fn checked_command_name(task: &Event) -> Result<Option<&str>, ConsoleError> {
    let Action::Command(arguments) = &task.action else {
        return Ok(None);
    };
    let name = arguments
        .first()
        .and_then(|name| name.to_str())
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| error("调度命令名不能为空且必须是有效的 UTF-8"))?;
    if name == "schedule:continue"
        || SCHEDULER_COMMANDS
            .iter()
            .any(|(_, builtin, _)| name == *builtin)
    {
        return Err(error(format!("调度任务不能调用调度命令 {name}")));
    }
    Ok(Some(name))
}

pub(crate) fn register(artisan: &mut Artisan, schedule: Schedule) -> Result<(), ConsoleError> {
    for task in schedule.events() {
        let Some(name) = checked_command_name(task)? else {
            continue;
        };
        // command_args 使用进程内的命令快照，允许在列出计划时延迟解析。
        if task.command_line.is_some() {
            let resolved = artisan
                .resolve_exact(name)
                .ok_or_else(|| error(format!("调度命令 {name} 未注册，请使用完整命令名或别名")))?;
            if !artisan.is_implemented(resolved) {
                return Err(error(format!("命令 {name} 无法作为调度任务运行")));
            }
        }
    }
    let commands = Arc::new(artisan.clone());
    let schedule = Arc::new(schedule);
    for &(operation, name, description) in SCHEDULER_COMMANDS {
        let mut syntax = clap::Command::new(name).about(description);
        if matches!(operation, Operation::Run) {
            syntax = syntax
                .arg(
                    Arg::new("silent-when-idle")
                        .long("silent-when-idle")
                        .alias("whisper")
                        .action(ArgAction::SetTrue)
                        .help("Suppress the message when no tasks run"),
                )
                .arg(
                    Arg::new("manual-id")
                        .long("manual-id")
                        .help("按登记标识触发一个允许手动执行的调度任务"),
                );
        }
        if matches!(operation, Operation::List) {
            syntax = syntax
                .arg(
                    Arg::new("status-json")
                        .long("status-json")
                        .conflicts_with("json")
                        .action(ArgAction::SetTrue)
                        .help("Show scheduler state and task metadata without command arguments"),
                )
                .arg(
                    Arg::new("environment")
                        .long("environment")
                        .action(ArgAction::Append)
                        .help("Display tasks scheduled for these environments"),
                )
                .arg(
                    Arg::new("timezone")
                        .long("timezone")
                        .help("The timezone that times should be displayed in"),
                )
                .arg(
                    Arg::new("next")
                        .long("next")
                        .action(ArgAction::SetTrue)
                        .help("Sort the listed tasks by their next due date"),
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .action(ArgAction::SetTrue)
                        .help("Output the scheduled tasks as JSON"),
                );
        }
        if matches!(operation, Operation::Background) {
            syntax = syntax
                .hide(true)
                .arg(
                    Arg::new("index")
                        .required(true)
                        .value_parser(clap::value_parser!(usize)),
                )
                .arg(Arg::new("key").required(true))
                .arg(Arg::new("owner").long("owner"));
        }
        if matches!(operation, Operation::Test) {
            syntax = syntax.arg(
                Arg::new("name")
                    .long("name")
                    .value_name("NAME")
                    .help("The name of the scheduled command to run"),
            );
        }
        if matches!(operation, Operation::Resume) {
            syntax = syntax.visible_alias("schedule:continue");
        }
        let definition = CommandDefinition::new(syntax);
        artisan.add_command(Box::new(ScheduleRunCommand {
            definition: if matches!(operation, Operation::Work) {
                definition.long_running()
            } else {
                definition
            },
            schedule: schedule.clone(),
            artisan: commands.clone(),
            operation,
        }))?;
    }
    Ok(())
}

impl Command for ScheduleRunCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.definition
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            match self.operation {
                Operation::List => self.list(app, input, output).await?,
                Operation::ClearCache => self.clear_cache(output).await?,
                Operation::Test => self.test_task(app, input, output).await?,
                Operation::Interrupt => self.interrupt(output).await?,
                Operation::Pause => {
                    if !self.schedule.pausable {
                        output
                            .stderr
                            .push_str("Schedule pausing is currently disabled.\n");
                        return Ok(1);
                    }
                    if !Cache::forever(PAUSED, &Value::from(serde_json::json!(true)))
                        .await
                        .map_err(error)?
                    {
                        return Err(ConsoleError::new("Could not persist the scheduler pause."));
                    }
                    Events::dispatch(SchedulePaused).await.map_err(error)?;
                    output.info("Scheduled task processing has been paused.");
                }
                Operation::Resume => {
                    Cache::forget(PAUSED).await.map_err(error)?;
                    Events::dispatch(ScheduleResumed).await.map_err(error)?;
                    output.info("Scheduled task processing has resumed.");
                }
                Operation::Background => return self.finish_background(app, input, output).await,
                Operation::Run | Operation::Work => {
                    if matches!(self.operation, Operation::Work) {
                        if let Some(shutdown) = input.shutdown() {
                            // 统一应用运行器与 HTTP、队列共用本进程的应用实例。
                            return self
                                .work_in_application(app, output, shutdown)
                                .await
                                .map(|()| 0);
                        }
                        if !output.streams_to_terminal() {
                            output.error(
                                "schedule:work 需要应用程序的命令行入口。进程内测试请使用 schedule:run。",
                            );
                            return Ok(1);
                        }
                    }
                    let (shutdown, signals) = if let Some(shutdown) = input.shutdown() {
                        (shutdown.clone(), None)
                    } else {
                        let shutdown = CancellationToken::new();
                        let signals =
                            crate::console::monitor_signals(shutdown.clone()).map_err(error)?;
                        (shutdown, Some(signals))
                    };
                    let result = if matches!(self.operation, Operation::Run) {
                        self.run(
                            app,
                            output,
                            input.matches().get_flag("silent-when-idle"),
                            &shutdown,
                            input
                                .matches()
                                .get_one::<String>("manual-id")
                                .map(String::as_str),
                        )
                        .await
                    } else {
                        self.work(app, output, &shutdown).await.map(|()| 0)
                    };
                    if let Some(signals) = signals {
                        signals.abort();
                    }
                    return result;
                }
            }
            Ok(0)
        })
    }
}

#[derive(Clone, Copy)]
struct Due<'a> {
    index: usize,
    event: &'a Arc<Event>,
    recorded_timezone: Option<&'a TimeZone>,
    election: Option<bool>,
    next_run: Instant,
    active: bool,
}

impl ScheduleRunCommand {
    fn store(&self) -> Result<Arc<Repository>, ConsoleError> {
        Cache::store(self.schedule.store.as_deref()).map_err(error)
    }

    async fn list(
        &self,
        app: &Application,
        input: &Input,
        output: &mut Output,
    ) -> Result<(), ConsoleError> {
        let json = input.matches().get_flag("json");
        let status = input.matches().get_flag("status-json");
        let environments = input.matches().get_many::<String>("environment");
        let events: Vec<_> = self
            .schedule
            .events()
            .filter(|event| {
                environments
                    .clone()
                    .is_none_or(|mut names| names.any(|name| event.runs_in_environment(name)))
            })
            .collect();
        if events.is_empty() && !status {
            if json {
                output.stdout.push_str("[]\n");
            } else {
                output.info("No scheduled tasks have been defined.");
            }
            return Ok(());
        }

        let display_zone = match input.matches().get_one::<String>("timezone") {
            Some(name) => crate::support::Date::timezone(name).map_err(error)?,
            None => parse_timezone(
                app.configuration_repository()
                    .map_err(error)?
                    .get("app.timezone"),
            )?,
        };
        let (default_zone, _) = timezone(app)?;
        let now = Timestamp::try_from(self.schedule.current_time()?).map_err(error)?;
        let mut rows = Vec::new();
        for event in events {
            let local = now.to_zoned(event.zone.clone().unwrap_or_else(|| default_zone.clone()));
            let cron_next = event
                .expression
                .find_next_occurrence(&local, false)
                .map_err(error)?;
            let next = if let Some(interval) = event.interval
                && event.due(now, default_zone.clone())?
            {
                // Repeats advance to the next interval boundary after the current second.
                let seconds = interval.as_secs();
                let offset = seconds - local.second() as u64 % seconds;
                local
                    .with()
                    .subsec_nanosecond(0)
                    .build()
                    .and_then(|time| time.checked_add(SignedDuration::from_secs(offset as i64)))
                    .map_err(error)?
            } else {
                cron_next.clone()
            };
            rows.push((next.with_time_zone(display_zone.clone()), cron_next, event));
        }
        if input.matches().get_flag("next") {
            rows.sort_by_key(|(next, _, _)| next.timestamp());
        }
        let verbose = input.matches().get_count("verbose") > 0;
        let executable = if verbose
            && rows
                .iter()
                .any(|(_, _, event)| matches!(event.action, Action::Command(_)))
        {
            Some(std::env::current_exe().map_err(error)?)
        } else {
            None
        };
        let mutex = rows
            .iter()
            .any(|(_, _, event)| event.overlap.is_some())
            .then(|| self.store().map(CacheEventMutex::new))
            .transpose()?;
        let displayed_now = now.to_zoned(display_zone.clone());
        let mut listed = Vec::with_capacity(rows.len());
        for (next, cron_next, event) in rows {
            let expressions = cron_expression_timezone_converter::for_event(
                &event.cron_text,
                cron_next,
                display_zone.clone(),
            );
            let (command, arguments_start) = match &event.action {
                Action::Command(args) => {
                    let prefix = executable.as_ref().map_or_else(
                        || "./artisan ".to_owned(),
                        |path| format!("{} artisan ", path.display()),
                    );
                    let arguments_start = (args.len() > 1)
                        .then(|| prefix.len() + args[0].to_string_lossy().len() + 1);
                    (prefix + &event.command_name(), arguments_start)
                }
                Action::Exec(_) | Action::Shell(_) => (event.command_name(), None),
                Action::Callback(_, at) if event.description.is_none() => {
                    let source = Path::new(at.file());
                    let source = source.strip_prefix(app.base_path()).unwrap_or(source);
                    (
                        format!("Closure at: {}:{}", source.display(), at.line()),
                        None,
                    )
                }
                _ => (event.get_summary_for_display(), None),
            };
            listed.push(ListedEvent {
                event,
                expressions,
                command,
                arguments_start,
                next_due_date: next.strftime("%Y-%m-%d %H:%M:%S %:z").to_string(),
                next_due_date_human: relative_due(&displayed_now, &next),
                timezone: display_zone.iana_name().unwrap_or("UTC"),
                has_mutex: match &mutex {
                    Some(mutex) if event.overlap.is_some() => {
                        mutex.exists(event).await.map_err(error)?
                    }
                    _ => false,
                },
            });
        }
        if status {
            let tasks: Vec<_> = listed
                .iter()
                .map(|row| {
                    // command() 默认把整条命令当作描述，回调默认名可能包含模块路径。
                    let name = match &row.event.action {
                        Action::Command(args)
                            if row.event.description == row.event.command_line =>
                        {
                            args.first().and_then(|name| name.to_str())
                        }
                        _ => row
                            .event
                            .description
                            .as_deref()
                            .and_then(|s| s.rsplit("::").next()),
                    };
                    serde_json::json!({
                        "id":row.event.schedule_id(),"manual":row.event.manual,
                        "name":name,
                        "expressions":row.expressions,
                        "next_due_date":row.next_due_date,
                        "timezone":row.timezone,
                        "has_mutex":row.has_mutex,
                        "runs_when_paused":row.event.runs_when_paused(),
                        "repeat_seconds":row.event.interval.map(|interval| interval.as_secs()),
                        "environments":row.event.environments,
                    })
                })
                .collect();
            let state = serde_json::json!({
                "paused":self.is_paused().await?,
                "pausable":self.schedule.pausable,
                "tasks":tasks,
            });
            writeln!(output.stdout, "{state}").expect("写入字符串");
        } else if json {
            display_json(&listed, output);
        } else {
            display_text(&listed, verbose, output);
        }
        Ok(())
    }

    async fn clear_cache(&self, output: &mut Output) -> Result<(), ConsoleError> {
        let mutex = CacheEventMutex::new(self.store()?);
        let mut cleared = false;
        for task in self.schedule.events() {
            if mutex.exists(task).await.map_err(error)? {
                mutex.clear(task).await.map_err(error)?;
                output.info(&format!("Deleting mutex for [{}]", task.command_name()));
                cleared = true;
            }
        }
        if !cleared {
            output.info("No mutex files were found.");
        }
        Ok(())
    }

    async fn test_task(
        &self,
        app: &Application,
        input: &Input,
        output: &mut Output,
    ) -> Result<(), ConsoleError> {
        let tasks: Vec<_> = self.schedule.events().collect();
        if tasks.is_empty() {
            output.info("No scheduled commands have been defined.");
            return Ok(());
        }
        let task = if let Some(name) = input
            .matches()
            .get_one::<String>("name")
            .filter(|name| !name.is_empty())
        {
            let mut matches = tasks
                .iter()
                .copied()
                .filter(|task| task.command_name() == *name);
            matches.next().filter(|_| matches.next().is_none())
        } else {
            if !io::stdin().is_terminal() {
                return Err(error(
                    "Use --name to select a scheduled task without an interactive terminal.",
                ));
            }
            let mut terminal = io::stderr().lock();
            writeln!(terminal, "Which command would you like to run?").map_err(error)?;
            for (index, task) in tasks.iter().enumerate() {
                writeln!(terminal, "  {}. {}", index + 1, task.command_name()).map_err(error)?;
            }
            terminal.flush().map_err(error)?;
            drop(terminal);
            let mut choice = String::new();
            io::stdin().read_line(&mut choice).map_err(error)?;
            choice
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|index| index.checked_sub(1))
                .and_then(|index| tasks.get(index).copied())
        };
        let Some(task) = task else {
            output.info("No matching scheduled command found.");
            return Ok(());
        };
        output.info(&format!(
            "Running [{}]{}",
            task.command_name(),
            if task.background {
                " normally in background"
            } else {
                ""
            }
        ));
        let mutex = task
            .overlap
            .map(|_| self.store().map(CacheEventMutex::new))
            .transpose()?;
        if let Some(mutex) = &mutex
            && !mutex.create(task).await.map_err(error)?
        {
            return Ok(());
        }
        let fallback = configured_recording_timezone(app);
        let recorded_timezone = task.zone.as_ref().or(fallback.as_ref());
        let result = self
            .invoke_with_hooks(
                app,
                output,
                task,
                recorded_timezone,
                "schedule:test",
                mutex.as_ref(),
            )
            .await;
        if let Some(mutex) = &mutex {
            mutex.forget(task).await.map_err(error)?;
        }
        result.outcome?;
        Ok(())
    }

    async fn is_paused(&self) -> Result<bool, ConsoleError> {
        if !self.schedule.pausable {
            return Ok(false);
        }
        Ok(Cache::get(PAUSED).await.map_err(error)? == Some(Value::from(serde_json::json!(true))))
    }

    async fn interrupt(&self, output: &mut Output) -> Result<(), ConsoleError> {
        let now = self.schedule.current_time()?;
        self.store()?
            .put(
                &interrupt_key(now),
                &Value::from(serde_json::json!(true)),
                Some(Ttl::Seconds(60)),
            )
            .await
            .map_err(error)?;
        output.info("Broadcasting schedule interruption signal.");
        Ok(())
    }

    async fn work(
        &self,
        app: &Application,
        output: &mut Output,
        shutdown: &CancellationToken,
    ) -> Result<(), ConsoleError> {
        let executable = std::env::current_exe().map_err(error)?;
        let environment = selected_environment(app)?;
        output.info("正在每分钟运行调度任务。按 Ctrl+C 停止。");
        let mut children = FuturesUnordered::new();
        let timer = sleep_until(Instant::now() + remaining_in_minute(SystemTime::now()));
        tokio::pin!(timer);
        let mut last_minute = None;
        let mut spawn_error = None;
        loop {
            tokio::select! {
                biased;
                () = shutdown.cancelled() => break,
                Some(result) = children.next(), if !children.is_empty() => {
                    if let Err(error) = result {
                        output.error(&format!("等待调度子进程失败：{error}"));
                    }
                }
                () = &mut timer => {
                    let now = SystemTime::now();
                    let minute = Timestamp::try_from(now).map_err(error)?.as_second().div_euclid(60);
                    timer.as_mut().reset(Instant::now() + remaining_in_minute(now));
                    if last_minute == Some(minute) {
                        continue;
                    }
                    last_minute = Some(minute);
                    let mut command = tokio::process::Command::new(&executable);
                    command
                        .args(["artisan", "schedule:run", "--no-interaction", "--silent-when-idle"])
                        .current_dir(app.base_path())
                        .env("APP_BASE_PATH", app.base_path())
                        .stdin(Stdio::null())
                        .kill_on_drop(true);
                    if let Some(environment) = &environment {
                        command.arg(format!("--env={environment}"));
                    }
                    match output.verbosity() {
                        OutputVerbosity::Silent => { command.arg("--silent"); }
                        OutputVerbosity::Quiet => { command.arg("--quiet"); }
                        _ => {}
                    }
                    match command.spawn() {
                        Ok(mut child) => children.push(async move { child.wait().await }),
                        Err(error) => {
                            spawn_error = Some(error);
                            break;
                        }
                    }
                }
            }
        }
        while let Some(result) = children.next().await {
            if let Err(error) = result {
                spawn_error.get_or_insert(error);
            }
        }
        spawn_error.map_or(Ok(()), |failure| Err(error(failure)))
    }

    async fn work_in_application(
        &self,
        app: &Application,
        output: &mut Output,
        shutdown: &CancellationToken,
    ) -> Result<(), ConsoleError> {
        loop {
            let time = self.schedule.current_time()?;
            tokio::select! {
                biased;
                () = shutdown.cancelled() => return Ok(()),
                () = tokio::time::sleep(remaining_in_minute(time)) => {},
            }
            self.run(app, output, true, shutdown, None).await?;
            io::stdout()
                .write_all(std::mem::take(&mut output.stdout).as_bytes())
                .map_err(error)?;
            io::stderr()
                .write_all(std::mem::take(&mut output.stderr).as_bytes())
                .map_err(error)?;
        }
    }

    async fn run(
        &self,
        app: &Application,
        output: &mut Output,
        silent_when_idle: bool,
        shutdown: &CancellationToken,
        manual_id: Option<&str>,
    ) -> Result<i32, ConsoleError> {
        let start = Instant::now();
        let time = self.schedule.current_time()?;
        let deadline = start + remaining_in_minute(time);
        let (default_zone, records_default_zone) = timezone(app)?;
        let EnvironmentResult::String(environment) = app.environment(None).map_err(error)? else {
            return Err(ConsoleError::new(
                "Could not resolve the application's environment.",
            ));
        };
        let mut due = Vec::new();
        // 手动触发只改变选取时机和次数，仍走同一个调度循环、作用域、互斥和事件链。
        let manual = manual_id.is_some();
        let mut blocked = false;
        for (index, event) in self.schedule.event_handles().enumerate() {
            if let Some(id) = manual_id {
                if event.schedule_id() != id {
                    continue;
                }
                if !due.is_empty() || !event.manual || event.overlap.is_none() {
                    return Ok(2);
                }
            }
            let eligible = event.runs_in_environment(&environment)
                && (event.runs_in_maintenance_mode()
                    || !app.is_down_for_maintenance().await.map_err(error)?);
            if manual
                || (eligible
                    && event.due(
                        Timestamp::try_from(time).map_err(error)?,
                        default_zone.clone(),
                    )?)
            {
                blocked = !eligible;
                due.push(Due {
                    index,
                    event,
                    recorded_timezone: event
                        .zone
                        .as_ref()
                        .or(records_default_zone.then_some(&default_zone)),
                    election: None,
                    next_run: start,
                    active: false,
                });
            }
        }
        if manual && due.is_empty() {
            return Ok(2);
        }
        let repeats = !manual && due.iter().any(|entry| entry.event.interval.is_some());
        let store = if repeats
            || due
                .iter()
                .any(|entry| entry.event.one_server || entry.event.overlap.is_some())
        {
            Some(self.store()?)
        } else {
            None
        };
        let overlap = store.clone().map(CacheEventMutex::new);
        let election = store.clone().map(CacheSchedulingMutex::new);
        let mut ran = false;
        let mut failed = false;
        let mut paused = !due.is_empty() && self.is_paused().await?;
        let mut initial = 0;
        let mut repeat_cursor = 0;
        let mut blocking = None;
        let mut running = FuturesUnordered::new();
        let mut stopped = false;
        let mut failure = None;
        let mut has_entered_maintenance = false;
        let repeat_store = store.as_ref().filter(|_| repeats);
        let interrupted = interrupt_key(time);
        let mut polls = tokio::time::interval(Duration::from_millis(100));
        polls.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            let now = Instant::now();
            stopped |=
                shutdown.is_cancelled() || (initial == due.len() && (!repeats || now >= deadline));
            if stopped && running.is_empty() {
                break;
            }

            let repeat_eligible = |entry: &Due<'_>| {
                entry.event.interval.is_some()
                    && entry.election != Some(false)
                    && (!has_entered_maintenance || entry.event.runs_in_maintenance_mode())
            };
            let (candidate, wake) = if stopped || blocking.is_some() {
                (None, deadline)
            } else if initial < due.len() {
                (Some(initial), deadline)
            } else {
                let candidate = (repeat_cursor..due.len())
                    .chain(0..repeat_cursor)
                    .find(|&slot| {
                        let entry = &due[slot];
                        repeat_eligible(entry) && entry.next_run <= now
                    });
                if candidate.is_none() {
                    repeat_cursor = 0;
                }
                let wake = due
                    .iter()
                    .filter(|entry| repeat_eligible(entry))
                    .map(|entry| entry.next_run)
                    .min()
                    .unwrap_or(deadline)
                    .min(deadline);
                (candidate, wake)
            };
            tokio::select! {
                biased;
                () = shutdown.cancelled(), if !stopped => stopped = true,
                _ = polls.tick(), if !stopped && repeats => {
                    let check = async {
                        let store = repeat_store.expect("repeat tasks have a cache store");
                        if store.get(&interrupted).await.map_err(error)?.is_some() {
                            stopped = true;
                            return Ok(());
                        }
                        paused = self.is_paused().await?;
                        has_entered_maintenance |= app.is_down_for_maintenance().await.map_err(error)?;
                        Ok::<_, ConsoleError>(())
                    }.await;
                    if let Err(error) = check {
                        failure.get_or_insert(error);
                        stopped = true;
                    }
                }
                Some(completed) = running.next(), if !running.is_empty() => {
                    let (slot, election, task_output, result): (usize, Option<bool>, Output, Result<AttemptOutcome, ConsoleError>) = completed;
                    due[slot].election = election;
                    due[slot].active = false;
                    if blocking == Some(slot) {
                        blocking = None;
                    }
                    output.stdout.push_str(&task_output.stdout);
                    output.stderr.push_str(&task_output.stderr);
                    ran |= !matches!(result, Ok(AttemptOutcome::Skipped));
                    failed |= !matches!(result, Ok(AttemptOutcome::Skipped | AttemptOutcome::Succeeded));
                    if let Err(failure) = result {
                        let _ = app.report(&failure).await;
                        output.error(&format!("调度任务 {} 失败：{failure}", due[slot].event.get_summary_for_display()));
                    }
                }
                () = std::future::ready(()), if candidate.is_some() => {
                    let slot = candidate.expect("ready schedule slot");
                    let is_initial = initial < due.len();
                    if is_initial {
                        initial += 1;
                    } else if Instant::now() >= deadline {
                        continue;
                    } else {
                        repeat_cursor = (slot + 1) % due.len();
                    }
                    let entry = &mut due[slot];
                    if let Some(interval) = entry.event.interval {
                        entry.next_run = Instant::now() + interval;
                    }
                    if !is_initial && entry.active {
                        continue;
                    }
                    let paused_task = blocked || (paused && !entry.event.runs_when_paused());
                    entry.active = true;
                    if entry.event.blocking {
                        blocking = Some(slot);
                    }
                    let mut attempt = *entry;
                    let overlap = overlap.as_ref();
                    let election = election.as_ref();
                    let mut task_output = if output.streams_to_terminal() {
                        Output::for_terminal()
                    } else {
                        Output::default()
                    };
                    task_output.set_verbosity(output.verbosity());
                    task_output.set_decorated(output.is_decorated());
                    task_output.set_progress_decorated(output.progress_is_decorated());
                    // 避免作用域的多层包装在调试构建中反复搬运完整任务状态。
                    running.push(app.scope(Box::pin(async move {
                        let started=Instant::now();
                        let result = if paused_task {
                            dispatch_skipped(app, attempt.event).await
                        } else {
                            self.run_event(app, &mut task_output, &mut attempt, time, overlap, election).await
                        };
                        report_attempt(attempt.event,manual,started,&result).await;
                        (slot, attempt.election, task_output, result)
                    })));
                }
                () = sleep_until(wake), if !stopped && blocking.is_none() && initial == due.len() => {}
            }
        }
        if let Some(error) = failure {
            return Err(error);
        }
        if !ran && manual {
            return Ok(3);
        }
        if !ran && !silent_when_idle {
            output.info("No scheduled commands are ready to run.");
        }
        Ok(i32::from(failed))
    }

    async fn run_event(
        &self,
        app: &Application,
        output: &mut Output,
        entry: &mut Due<'_>,
        time: SystemTime,
        overlap: Option<&CacheEventMutex>,
        election: Option<&CacheSchedulingMutex>,
    ) -> Result<AttemptOutcome, ConsoleError> {
        let event = entry.event;
        let minute = Timestamp::try_from(time).map_err(error)?;
        let overlap = overlap.filter(|_| event.overlap.is_some());
        let admission = crate::errors::panic::catch(false, async {
            if !event.filters_pass(app, minute).await? {
                return Ok(false);
            }
            if let Some(election) = election.filter(|_| event.one_server) {
                if entry.election.is_none() {
                    // 上一分钟的重叠锁不能占用本分钟的选举名额。
                    if let Some(overlap) = overlap
                        && overlap.exists(event).await.map_err(error)?
                    {
                        return Ok(false);
                    }
                    entry.election = Some(election.create(event, time).await.map_err(error)?);
                }
                if entry.election == Some(false) {
                    return Ok(false);
                }
            }
            if let Some(overlap) = overlap {
                return Ok(overlap.create(event).await.map_err(error)?);
            }
            Ok::<_, crate::Error>(true)
        })
        .await
        .unwrap_or_else(|panic| Err(panic.into_error()));
        match admission {
            Ok(true) => {}
            Ok(false) => return dispatch_skipped(app, event).await,
            Err(failure) => {
                emit(
                    app,
                    lifecycle::ScheduledTaskFailed {
                        result: TaskResult {
                            task: task_info(event),
                            exit_code: None,
                            error: Some(failure.clone()),
                            duration: Duration::ZERO.into(),
                            output: None,
                        },
                    },
                )
                .await;
                if let Err(listener_failure) =
                    report_task_failure(app, output, event, Arc::new(console_error(failure)), None)
                        .await
                {
                    let _ = app.report(&listener_failure).await;
                }
                return Ok(AttemptOutcome::Failed("admission_error", None));
            }
        }
        let mut listener_failed = emit(
            app,
            lifecycle::ScheduledTaskStarting {
                task: task_info(event),
            },
        )
        .await;
        let starting_failure = Events::dispatch(ScheduledTaskStarting {
            task: event.clone(),
        })
        .await
        .err()
        .map(|error| Arc::new(error) as Arc<dyn Error + Send + Sync>);
        let start = Instant::now();
        let (result, completed) = if event.background {
            let launch = self
                .launch_background(app, output, entry.index, event, overlap)
                .await;
            // 后台任务由 schedule:finish 报告最终结果，启动失败才在此结束。
            let failed = launch.as_ref().err().map(|error| TaskResult {
                task: task_info(event),
                exit_code: None,
                error: Some(crate::Error::from(error.clone())),
                duration: start.elapsed().into(),
                output: None,
            });
            (launch, failed)
        } else {
            let executed = self
                .invoke_with_hooks(
                    app,
                    output,
                    event,
                    entry.recorded_timezone,
                    "schedule:run",
                    overlap,
                )
                .await;
            (executed.outcome, Some(executed.result))
        };
        let runtime = start.elapsed();
        let release = match overlap {
            Some(overlap) => overlap.forget(event).await.map_err(error),
            None => Ok(()),
        };
        if let Some(completed) = completed {
            listener_failed |= emit_finished(app, completed, &release).await;
        }
        let code = match &result {
            Ok(TaskOutcome::NonZeroExit(code, _)) => *code,
            _ => None,
        };
        let failure: Option<Arc<dyn Error + Send + Sync>> = match result {
            Ok(outcome) => Events::dispatch(ScheduledTaskFinished {
                task: event.clone(),
                runtime,
            })
            .await
            .err()
            .map(|exception| Arc::new(exception) as Arc<dyn Error + Send + Sync>)
            .or_else(|| match outcome {
                TaskOutcome::Succeeded => None,
                TaskOutcome::NonZeroExit(_, exception) => Some(Arc::new(exception)),
            }),
            Err(exception) => Some(Arc::new(exception)),
        };
        let failure = failure.or(starting_failure);
        let outcome = if let Some(error) = failure {
            report_task_failure(app, output, event, error, Some(runtime)).await?;
            AttemptOutcome::Failed("execution_error", code)
        } else if listener_failed {
            AttemptOutcome::Failed("listener_error", None)
        } else {
            AttemptOutcome::Succeeded
        };
        release?;
        Ok(outcome)
    }

    async fn invoke_with_hooks(
        &self,
        app: &Application,
        output: &mut Output,
        event: &Event,
        recorded_timezone: Option<&TimeZone>,
        scheduler_command: &'static str,
        mutex: Option<&CacheEventMutex>,
    ) -> Executed {
        // 在进入追踪作用域前固定任务，避免嵌套 Artisan 时逐层搬运钩子状态。
        let task = Box::pin(async {
            let start = Instant::now();
            if let Err(error) =
                crate::errors::panic::catch(false, event.call_before_hooks(app, output))
                    .await
                    .map_err(|panic| console_error(panic.into_error()))
                    .and_then(|result| result)
            {
                return complete_task(
                    app,
                    output,
                    event,
                    TaskCompletion::failed(error),
                    start.elapsed(),
                    recorded_timezone,
                    scheduler_command,
                )
                .await;
            }
            self.invoke_with_after_hooks(
                app,
                output,
                event,
                recorded_timezone,
                scheduler_command,
                start,
            )
            .await
        });
        let work = trace_task(app, event, task);
        if !event.renew_overlap {
            return work.await;
        }
        let start = Instant::now();
        let result = match mutex {
            Some(mutex) => mutex.renewing(event, work).await,
            None => Err(crate::cache::CacheError::InvalidOwner.into()),
        };
        result.unwrap_or_else(|failure| Executed {
            outcome: Err(console_error(failure.clone())),
            result: TaskResult {
                task: task_info(event),
                exit_code: None,
                error: Some(failure),
                duration: start.elapsed().into(),
                output: None,
            },
        })
    }

    async fn invoke_with_after_hooks(
        &self,
        app: &Application,
        output: &mut Output,
        event: &Event,
        recorded_timezone: Option<&TimeZone>,
        scheduler_command: &'static str,
        start: Instant,
    ) -> Executed {
        let action = Box::pin(self.invoke(app, output, event, scheduler_command));
        let invoked = crate::errors::panic::catch(false, action)
            .await
            .map_err(|panic| console_error(panic.into_error()))
            .and_then(|result| result);
        let completion = match invoked {
            Ok((outcome, captured)) => {
                let run_legacy = outcome.is_ok()
                    || matches!(event.action, Action::Callback(..) | Action::Job(..));
                TaskCompletion {
                    outcome,
                    captured,
                    run_legacy,
                }
            }
            Err(error) => TaskCompletion::failed(error),
        };
        complete_task(
            app,
            output,
            event,
            completion,
            start.elapsed(),
            recorded_timezone,
            scheduler_command,
        )
        .await
    }

    async fn invoke(
        &self,
        app: &Application,
        output: &mut Output,
        event: &Event,
        scheduler_command: &'static str,
    ) -> Result<(Result<TaskOutcome, ConsoleError>, Vec<u8>), ConsoleError> {
        if let Some(user) = event.execution_user()
            && (scheduler_command != "schedule:finish"
                || !task_process::effective_user_is(user).await.map_err(error)?)
        {
            return self.invoke_as_user(app, output, event, user).await;
        }
        let command = matches!(
            event.action,
            Action::Command(_) | Action::Exec(_) | Action::Shell(_)
        );
        if !command && (event.destination.is_some() || event.captures_output() || event.background)
        {
            return Err(error(
                "Output and background options require a scheduled command or executable.",
            ));
        }
        let external = match &event.action {
            Action::Command(arguments)
                if event.command_line.is_some() && !app.running_unit_tests().map_err(error)? =>
            {
                let mut command =
                    tokio::process::Command::new(std::env::current_exe().map_err(error)?);
                command.arg("artisan").arg("--no-interaction");
                if crate::foundation::console_environment(arguments)?.is_none()
                    && let Some(environment) = selected_environment(app)?
                {
                    command.arg(format!("--env={environment}"));
                }
                command
                    .args(arguments)
                    .env("APP_BASE_PATH", app.base_path());
                Some(command)
            }
            Action::Exec(arguments) => Some(
                crate::process::Command::Arguments(arguments.clone())
                    .native()
                    .map_err(error)?,
            ),
            Action::Shell(script) => Some(
                crate::process::Command::Shell(script.into())
                    .native()
                    .map_err(error)?,
            ),
            _ => None,
        };
        if let Some(command) = external {
            return invoke_process(app, output, event, command).await;
        }
        let mut destination = event
            .destination
            .as_ref()
            .map(|destination| destination.open(app))
            .transpose()?;
        let capture = event.captures_output();
        let mut captured = Vec::new();
        let outcome = match &event.action {
            Action::Callback(callback, _) => {
                callback(app, output).await.map(|()| TaskOutcome::Succeeded)
            }
            Action::Command(arguments) => {
                let mut command_output = Output::default();
                let target = if destination.is_some() || capture {
                    &mut command_output
                } else {
                    output
                };
                // 调度器可嵌套调用 Artisan。将被调命令的状态放在堆上。
                let status = Box::pin(self.artisan.handle(app, arguments, target)).await;
                if let Some(file) = &mut destination {
                    file.write_all(command_output.stdout.as_bytes())
                        .map_err(error)?;
                    file.write_all(command_output.stderr.as_bytes())
                        .map_err(error)?;
                }
                if capture {
                    captured = command_output.stdout.into_bytes();
                    captured.extend(command_output.stderr.into_bytes());
                }
                Ok(exit_outcome(
                    status,
                    format!("Artisan exited with status {status}"),
                ))
            }
            Action::Exec(_) | Action::Shell(_) => unreachable!("外部任务已在独立进程中运行"),
            Action::Job(job, options) => job
                .dispatch(options.clone())
                .await
                .map(|()| TaskOutcome::Succeeded),
        };
        if capture
            && matches!(event.action, Action::Command(_))
            && let Some(destination) = &event.destination
        {
            captured = tokio::fs::read(app.base_path().join(&destination.path))
                .await
                .map_err(error)?;
        }
        Ok((outcome, captured))
    }

    async fn invoke_as_user(
        &self,
        app: &Application,
        output: &mut Output,
        event: &Event,
        user: &str,
    ) -> Result<(Result<TaskOutcome, ConsoleError>, Vec<u8>), ConsoleError> {
        let invocation = match &event.action {
            Action::Exec(arguments) => arguments.clone(),
            Action::Shell(script) => vec!["/bin/sh".into(), "-c".into(), script.into()],
            Action::Command(arguments) => {
                let executable = std::env::current_exe().map_err(error)?;
                let mut command = vec![
                    OsString::from("/usr/bin/env"),
                    task_process::application_environment(app.base_path()),
                    executable.into_os_string(),
                    "artisan".into(),
                    "--no-interaction".into(),
                ];
                if crate::foundation::console_environment(arguments)?.is_none()
                    && let Some(environment) = selected_environment(app)?
                {
                    command.push(format!("--env={environment}").into());
                }
                command.extend_from_slice(arguments);
                command
            }
            Action::Callback(..) | Action::Job(..) => unreachable!("系统用户仅应用于命令"),
        };
        let result = task_process::run_as_user(
            user,
            app.base_path(),
            &invocation,
            event.destination.as_ref(),
            &trace_environment(app),
        )
        .await
        .map_err(error)?;
        output
            .stdout
            .push_str(&String::from_utf8_lossy(&result.stdout));
        output
            .stderr
            .push_str(&String::from_utf8_lossy(&result.stderr));
        let captured = if event.captures_output() {
            if let Some(destination) = &event.destination {
                let read = tokio::fs::read(app.base_path().join(&destination.path)).await;
                if result.status.success() {
                    read.map_err(error)?
                } else {
                    read.unwrap_or_default()
                }
            } else {
                let mut body = result.stdout;
                body.extend(result.stderr);
                body
            }
        } else {
            Vec::new()
        };
        Ok((
            Ok(exit_outcome(result.status.code(), result.status)),
            captured,
        ))
    }

    async fn launch_background(
        &self,
        app: &Application,
        output: &mut Output,
        index: usize,
        event: &Event,
        overlap: Option<&CacheEventMutex>,
    ) -> Result<TaskOutcome, ConsoleError> {
        if overlap.is_some() {
            let config = app.configuration_repository().map_err(error)?;
            let default = config.get("cache.default");
            let name = self
                .schedule
                .store
                .as_deref()
                .filter(|name| !name.is_empty())
                .or_else(|| default.as_ref().and_then(serde_json::Value::as_str))
                .unwrap_or("database");
            if config
                .get(&format!("cache.stores.{name}.driver"))
                .and_then(|driver| driver.as_str().map(str::to_owned))
                .as_deref()
                == Some("array")
            {
                return Err(error(
                    "Background overlap prevention requires a shared cache store.",
                ));
            }
        }
        if !matches!(
            event.action,
            Action::Command(_) | Action::Exec(_) | Action::Shell(_)
        ) {
            return Err(error(
                "Background scheduling requires a command or executable.",
            ));
        }
        let start = Instant::now();
        if let Err(error) = crate::errors::panic::catch(false, event.call_before_hooks(app, output))
            .await
            .map_err(|panic| console_error(panic.into_error()))
            .and_then(|result| result)
        {
            return complete_task(
                app,
                output,
                event,
                TaskCompletion::failed(error),
                start.elapsed(),
                None,
                "schedule:run",
            )
            .await
            .outcome;
        }
        let executable = std::env::current_exe().map_err(error)?;
        let mut args = vec![
            "artisan".into(),
            "schedule:finish".into(),
            index.to_string(),
            event.mutex_key(),
        ];
        if let Some(environment) = selected_environment(app)? {
            args.push(format!("--env={environment}"));
        }
        let owner = match overlap {
            Some(overlap) => overlap.take_owner(event).await,
            None => None,
        };
        if let Some(owner) = &owner {
            args.extend(["--owner".into(), owner.clone()]);
        }
        let trace = trace_environment(app);
        let launched = match event.execution_user() {
            Some(user) => {
                task_process::spawn_background_as_user(
                    user,
                    app.base_path(),
                    &executable,
                    &args,
                    &trace,
                )
                .await
            }
            None => spawn_background(&executable, app.base_path(), &args, &trace),
        };
        match launched {
            Ok(()) => Ok(TaskOutcome::Succeeded),
            Err(source) => {
                if let (Some(overlap), Some(owner)) = (overlap, owner) {
                    overlap.release_owner(event, &owner).await.map_err(error)?;
                }
                complete_task(
                    app,
                    output,
                    event,
                    TaskCompletion::failed(error(source)),
                    start.elapsed(),
                    None,
                    "schedule:run",
                )
                .await
                .outcome
            }
        }
    }

    async fn finish_background(
        &self,
        app: &Application,
        input: &Input,
        output: &mut Output,
    ) -> Result<i32, ConsoleError> {
        let args = input.matches();
        let index = *args.get_one::<usize>("index").expect("required index");
        let key = args.get_one::<String>("key").expect("required key");
        let owner = args.get_one::<String>("owner");
        let lock = owner
            .map(|owner| {
                use crate::contracts::cache::LockProvider as _;
                self.store()?.restore_lock(key, owner).map_err(error)
            })
            .transpose()?;
        let task = self
            .schedule
            .event_handles()
            .nth(index)
            .filter(|task| task.background && task.mutex_key() == *key);
        let start = Instant::now();
        let result = match task {
            Some(task) => {
                let fallback = configured_recording_timezone(app);
                let recorded_timezone = task.zone.as_ref().or(fallback.as_ref());
                Ok(trace_task(
                    app,
                    task,
                    Box::pin(self.invoke_with_after_hooks(
                        app,
                        output,
                        task,
                        recorded_timezone,
                        "schedule:finish",
                        start,
                    )),
                )
                .await)
            }
            None => Err(error("The scheduled background task could not be found.")),
        };
        let release = match lock {
            Some(mut lock) => lock.release().await.map(|_| ()).map_err(error),
            None => Ok(()),
        };
        let mut listener_failed = false;
        let result = match result {
            Ok(executed) => {
                listener_failed = emit_finished(app, executed.result, &release).await;
                executed.outcome
            }
            Err(error) => Err(error),
        };
        let (code, failure) = match result {
            Ok(TaskOutcome::Succeeded) => (0, None),
            Ok(TaskOutcome::NonZeroExit(code, failure)) => (code.unwrap_or(1), Some(failure)),
            Err(failure) => (1, Some(failure)),
        };
        if let Some(task) = task {
            let failed_event = if let Some(failure) = failure {
                let failure = Arc::new(failure);
                let _ = app.report(failure.as_ref()).await;
                Events::dispatch(ScheduledTaskFailed {
                    task: task.clone(),
                    exception: failure,
                    runtime: Some(start.elapsed()),
                })
                .await
                .map(|_| ())
                .map_err(error)
            } else {
                Ok(())
            };
            release?;
            let _ = Events::dispatch(crate::console::events::ScheduleReport {
                id: task.schedule_id(),
                background: true,
                reason: None,
                status: if code == 0 { "succeeded" } else { "failed" },
                manual: false,
                elapsed: start.elapsed(),
                exit_code: Some(code),
            })
            .await;
            let finished = Events::dispatch(ScheduledBackgroundTaskFinished {
                task: task.clone(),
                exit_code: code,
            })
            .await
            .map_err(error);
            failed_event?;
            finished?;
        } else {
            release?;
            return Err(failure.expect("missing task has a failure"));
        }
        Ok(if listener_failed && code == 0 {
            1
        } else {
            code
        })
    }
}

fn selected_environment(app: &Application) -> Result<Option<String>, ConsoleError> {
    let environment_file = app.container().get::<PathBuf>("env.file").map_err(error)?;
    Ok(environment_file
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix(".env."))
        .map(str::to_owned))
}

fn trace_environment(app: &Application) -> Vec<(String, String)> {
    observability::current_trace(app.container()).map_or_else(Vec::new, |trace| trace.environment())
}

#[cfg(windows)]
fn spawn_background(
    executable: &Path,
    base_path: &Path,
    args: &[String],
    trace: &[(String, String)],
) -> io::Result<()> {
    crate::process::windows_background::spawn(executable, base_path, args, None, trace)
}

#[cfg(not(windows))]
fn spawn_background(
    executable: &Path,
    base_path: &Path,
    args: &[String],
    trace: &[(String, String)],
) -> io::Result<()> {
    let mut command = tokio::process::Command::new(executable);
    command
        .args(args)
        .env("APP_BASE_PATH", base_path)
        .envs(trace.iter().map(|(name, value)| (name, value)))
        .current_dir(base_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    command.process_group(0);
    let mut child = command.spawn()?;
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    Ok(())
}

async fn invoke_process(
    app: &Application,
    output: &mut Output,
    event: &Event,
    mut command: tokio::process::Command,
) -> Result<(Result<TaskOutcome, ConsoleError>, Vec<u8>), ConsoleError> {
    command
        .envs(trace_environment(app))
        .current_dir(app.base_path())
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let capture = event.captures_output();
    let destination = event.destination.as_ref();
    let (status, captured) = if destination.is_some() || capture {
        use std::io::{Read, Seek};

        let mut file = match destination {
            Some(destination) => destination.open(app)?,
            None => tempfile::tempfile().map_err(error)?,
        };
        command
            .stdout(Stdio::from(file.try_clone().map_err(error)?))
            .stderr(Stdio::from(file.try_clone().map_err(error)?));
        let status = command.status().await.map_err(error)?;
        let mut captured = Vec::new();
        if capture {
            if let Some(destination) = destination {
                captured = tokio::fs::read(app.base_path().join(&destination.path))
                    .await
                    .map_err(error)?;
            } else {
                file.rewind().map_err(error)?;
                file.read_to_end(&mut captured).map_err(error)?;
            }
        }
        (status, captured)
    } else if event.command_line.is_some() || matches!(event.action, Action::Shell(_)) {
        let status = command
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .map_err(error)?;
        (status, Vec::new())
    } else {
        let result = command.output().await.map_err(error)?;
        output
            .stdout
            .push_str(&String::from_utf8_lossy(&result.stdout));
        output
            .stderr
            .push_str(&String::from_utf8_lossy(&result.stderr));
        (result.status, Vec::new())
    };
    Ok((Ok(exit_outcome(status.code(), status)), captured))
}

fn exit_outcome(code: impl Into<Option<i32>>, message: impl std::fmt::Display) -> TaskOutcome {
    let code = code.into();
    if code == Some(0) {
        TaskOutcome::Succeeded
    } else {
        TaskOutcome::NonZeroExit(code, error(message))
    }
}

fn timezone(app: &Application) -> Result<(TimeZone, bool), ConsoleError> {
    let config = app.configuration_repository().map_err(error)?;
    let schedule = config.get("app.schedule_timezone");
    let application = config.get("app.timezone");
    // 显式 null 仍按应用时区计算，但上游的调度条目保留 null。
    let records_timezone = schedule
        .as_ref()
        .or(application.as_ref())
        .is_some_and(|zone| !zone.is_null());
    let zone = schedule.filter(|value| !value.is_null()).or(application);
    Ok((parse_timezone(zone)?, records_timezone))
}

fn configured_recording_timezone(app: &Application) -> Option<TimeZone> {
    timezone(app)
        .ok()
        .and_then(|(zone, configured)| configured.then_some(zone))
}

fn relative_due(now: &Zoned, next: &Zoned) -> String {
    let month_number = |date: &Zoned| i64::from(date.year()) * 12 + i64::from(date.month() - 1);
    let mut months = month_number(next) - month_number(now);
    if months > 0 && (next.day(), next.time()) < (now.day(), now.time()) {
        months -= 1;
    }

    let days = next.date().duration_since(now.date()).as_secs() / 86_400
        - i64::from(next.time() < now.time());
    let seconds = next.timestamp().duration_since(now.timestamp()).as_secs();
    let (count, unit) = if months >= 12 {
        (months / 12, "year")
    } else if months > 0 {
        (months, "month")
    } else if days >= 7 {
        (days / 7, "week")
    } else if days > 0 {
        (days, "day")
    } else if seconds >= 3_600 {
        (seconds / 3_600, "hour")
    } else if seconds >= 60 {
        (seconds / 60, "minute")
    } else {
        (seconds.max(0), "second")
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural} from now")
}

fn parse_timezone(zone: Option<serde_json::Value>) -> Result<TimeZone, ConsoleError> {
    match zone.as_ref().filter(|value| !value.is_null()) {
        None => Ok(TimeZone::UTC),
        Some(zone) => crate::support::Date::timezone(
            zone.as_str()
                .ok_or_else(|| error("The schedule timezone must be a string."))?,
        )
        .map_err(error),
    }
}

async fn report_task_failure(
    app: &Application,
    output: &mut Output,
    event: &Arc<Event>,
    failure: Arc<dyn Error + Send + Sync>,
    runtime: Option<Duration>,
) -> Result<(), ConsoleError> {
    let dispatched = Events::dispatch(ScheduledTaskFailed {
        task: event.clone(),
        exception: failure.clone(),
        runtime,
    })
    .await;
    writeln!(
        output.stderr,
        "Scheduled task '{}' failed: {failure}",
        event.get_summary_for_display()
    )
    .expect("writing to a String");
    let _ = app.report(failure.as_ref()).await;
    dispatched.map(|_| ()).map_err(error)
}

async fn report_attempt(
    event: &Event,
    manual: bool,
    start: Instant,
    result: &Result<AttemptOutcome, ConsoleError>,
) {
    let status = match result {
        Ok(AttemptOutcome::Skipped) => "skipped",
        Ok(AttemptOutcome::Succeeded) if event.background => "launched",
        Ok(AttemptOutcome::Succeeded) => "succeeded",
        _ => "failed",
    };
    let _ = Events::dispatch(crate::console::events::ScheduleReport {
        id: event.schedule_id(),
        background: false,
        reason: match result {
            Ok(AttemptOutcome::Failed(reason, _)) => Some(reason),
            Err(_) => Some("scheduler_error"),
            _ => None,
        },
        status,
        manual,
        elapsed: start.elapsed(),
        exit_code: match result {
            Ok(AttemptOutcome::Failed(_, code)) => *code,
            _ => None,
        },
    })
    .await;
}

async fn dispatch_skipped(
    app: &Application,
    event: &Arc<Event>,
) -> Result<AttemptOutcome, ConsoleError> {
    let failed = emit(
        app,
        lifecycle::ScheduledTaskSkipped {
            task: task_info(event),
        },
    )
    .await;
    Events::dispatch(ScheduledTaskSkipped {
        task: event.clone(),
    })
    .await
    .map_err(error)?;
    Ok(if failed {
        AttemptOutcome::Failed("listener_error", None)
    } else {
        AttemptOutcome::Skipped
    })
}

fn remaining_in_minute(now: SystemTime) -> Duration {
    let utc = Timestamp::try_from(now)
        .expect("valid scheduling timestamp")
        .to_zoned(TimeZone::UTC);
    Duration::from_secs((60 - utc.second()) as u64)
        - Duration::from_nanos(utc.subsec_nanosecond() as u64)
}

fn interrupt_key(now: SystemTime) -> String {
    let slot = Timestamp::try_from(now)
        .expect("valid scheduling timestamp")
        .as_nanosecond()
        .div_euclid(60_000_000_000);
    format!("schedule:interrupt:{slot}")
}
