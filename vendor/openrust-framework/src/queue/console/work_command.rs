use std::{sync::Arc, time::Duration};

use clap::{Arg, ArgAction, Command as Syntax, value_parser};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::{
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    queue::{
        QueueFuture, QueueManager, QueueResult, Worker, WorkerOptions, WorkerStopReason,
        job_popper::WorkerReservationGuard,
        worker::{WorkerCadence, WorkerStatus},
        worker_options::MEBIBYTE,
        worker_signals::{WorkerSignalState, WorkerSignals},
    },
};

use super::worker_output::WorkerOutput;

/// Dispatches the queue:work command to a worker.
pub struct WorkCommand(CommandDefinition, Option<WorkerReservationGuard>);

impl WorkCommand {
    pub fn new() -> Self {
        Self(CommandDefinition::new(
            Syntax::new("queue:work")
                .about("Run a queue worker")
                .arg(Arg::new("connection"))
                .arg(Arg::new("queue").long("queue"))
                .arg(flag("round-robin").help("每次领取成功后从下一队列开始扫描"))
                .arg(flag("once"))
                .arg(flag("listen-once").hide(true).requires("once"))
                .arg(flag("force"))
                .arg(flag("daemon").help("Deprecated: workers already run in daemon mode"))
                .arg(seconds("delay").default_value("0").help("Deprecated: use --backoff"))
                .arg(Arg::new("name").long("name").default_value("default"))
                .arg(flag("json").help("Output the job information as JSON"))
                .arg(flag("stop-when-empty"))
                .arg(seconds("stop-when-empty-for").default_value("0"))
                .arg(seconds("rest").default_value("0"))
                .arg(seconds("tries").default_value("1"))
                .arg(seconds("timeout").default_value("60"))
                .arg(seconds("sleep").default_value("3"))
                .arg(seconds("backoff").value_delimiter(',').num_args(1))
                .arg(
                    Arg::new("max-jobs")
                        .long("max-jobs")
                        .value_parser(value_parser!(u64)),
                )
                .arg(seconds("max-time"))
                .arg(Arg::new("memory").long("memory").default_value("128").allow_hyphen_values(true)
                    .help("Resident memory limit in MiB or as a percentage of the configured worker memory budget")),
        ).long_running(), None)
    }

    /// 配置领取任务前执行的异步检查。Redis 在阻塞等待结束后及领取成功后会再次检查。
    pub fn with_reservation_guard(
        mut self,
        guard: impl Fn() -> QueueFuture<'static, QueueResult<bool>> + Send + Sync + 'static,
    ) -> Self {
        self.1 = Some(Arc::new(guard));
        self
    }
}

impl Default for WorkCommand {
    fn default() -> Self {
        Self::new()
    }
}

impl Command for WorkCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let args = input.matches();
            #[cfg(unix)]
            if args.get_flag("listen-once") {
                crate::process::inherit_queue_process_group();
            }
            let once = args.get_flag("once");
            let force = args.get_flag("force");
            if once && !force && app.is_down_for_maintenance().await.map_err(error)? {
                let shutdown = CancellationToken::new();
                let listener = crate::console::monitor_signals(shutdown.clone()).map_err(error)?;
                let sleep = *args.get_one::<u32>("sleep").expect("Clap default");
                tokio::select! {
                    _ = shutdown.cancelled() => {},
                    _ = tokio::time::sleep(duration(sleep)) => {},
                }
                listener.abort();
                return Ok(0);
            }
            let container = app.container_handle();
            let manager = container.make::<QueueManager>().map_err(error)?;
            let connection = manager
                .connection_async(args.get_one::<String>("connection").map(String::as_str))
                .await
                .map_err(error)?;
            let worker = Worker::new(container.clone())
                .map_err(error)?
                // Horizon 等复用执行入口的命令可能只声明原有参数。
                .with_round_robin(matches!(
                    args.try_get_one::<bool>("round-robin"),
                    Ok(Some(true))
                ))
                .with_reservation_guard(self.1.clone());
            let queues = args
                .get_one::<String>("queue")
                .map(|queues| queues.split(',').collect::<Vec<_>>())
                .unwrap_or_default();
            let number = |name| *args.get_one::<u32>(name).expect("Clap default");
            let config = app.config().map_err(error)?;
            let memory = args.get_one::<String>("memory").expect("Clap default");
            let budget = config
                .get("queue.memory_limit")
                .and_then(|value| value.as_u64());
            let options = WorkerOptions {
                force,
                name: args
                    .get_one::<String>("name")
                    .expect("Clap default")
                    .clone(),
                tries: number("tries"),
                timeout: duration(number("timeout")),
                sleep: duration(number("sleep")),
                backoff: backoff(args),
                max_jobs: if once {
                    Some(1)
                } else {
                    args.get_one::<u64>("max-jobs")
                        .copied()
                        .filter(|&limit| limit > 0)
                },
                max_time: args
                    .get_one::<u32>("max-time")
                    .copied()
                    .filter(|&limit| limit > 0)
                    .map(duration),
                stop_when_empty: once || args.get_flag("stop-when-empty"),
                memory: memory_limit(memory, budget)?,
                kill_on_timeout: config
                    .get("queue.kill_on_timeout")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(true),
                timed_out_exit_code: u8::try_from(
                    config
                        .get("queue.timed_out_exit_code")
                        .and_then(|value| value.as_u64())
                        .unwrap_or(1),
                )
                .map_err(|_| {
                    ConsoleError::new("queue.timed_out_exit_code must be between 0 and 255")
                })?,
                stop_on_lost_connection: config
                    .get("queue.stop_on_lost_connection")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(true),
            };
            #[cfg(feature = "sqs")]
            let options = {
                let mut options = options;
                if connection
                    .clone()
                    .into_any()
                    .is_some_and(|queue| queue.is::<crate::foundation::cloud::Queue>())
                {
                    options.memory = 0;
                    options.timed_out_exit_code = 124;
                }
                options
            };
            let mut cadence = if once {
                WorkerCadence {
                    single_run: true,
                    ..WorkerCadence::default()
                }
            } else {
                let empty = number("stop-when-empty-for");
                WorkerCadence {
                    single_run: false,
                    rest: duration(number("rest")),
                    stop_when_empty_for: (empty > 0).then(|| duration(empty)),
                    signal_state: None,
                }
            };
            let timezone = config
                .get("queue.output_timezone")
                .and_then(|value| value.as_str().map(str::to_owned))
                .or_else(|| {
                    config
                        .get("app.timezone")
                        .and_then(|value| value.as_str().map(str::to_owned))
                })
                .map(|zone| crate::support::Date::timezone(&zone).map_err(error))
                .transpose()?
                .unwrap_or(jiff::tz::TimeZone::UTC);
            let mut status = WorkerOutput::new(output, args, timezone);
            let shutdown = CancellationToken::new();
            let terminal = crate::console::is_terminal_command();
            if terminal {
                app.start_ticks(crate::foundation::Host::Worker {
                    connection: connection.get_connection_name(),
                    queues: if queues.is_empty() {
                        vec![connection.default_queue().to_owned()]
                    } else {
                        queues.iter().map(|queue| (*queue).to_owned()).collect()
                    },
                });
            }
            let run = async {
                if let Some(shutdown) = input.shutdown() {
                    let mut lost_connection = false;
                    let result = worker
                        .daemon_with_status(
                            &*connection,
                            &queues,
                            &options,
                            &cadence,
                            shutdown,
                            |event| {
                                lost_connection = matches!(
                                    &event,
                                    WorkerStatus::Stopped(event)
                                        if event.reason == WorkerStopReason::LostConnection
                                );
                                status.write(event);
                            },
                        )
                        .await;
                    // 让应用运行器获知内嵌 Worker 已停止，交由进程管理器重新拉起。
                    result.map(|(processed, exit_code)| {
                        let exit_code = if lost_connection { 1 } else { exit_code };
                        (processed, exit_code)
                    })
                } else if once {
                    let listener = crate::console::monitor_signals(shutdown.clone())
                        .map_err(crate::queue::backend)?;
                    let result = worker
                        .daemon_with_status(
                            &*connection,
                            &queues,
                            &options,
                            &cadence,
                            &shutdown,
                            |event| status.write(event),
                        )
                        .await;
                    if args.get_flag("listen-once") && matches!(result, Ok((0, 0))) {
                        tokio::select! {
                            _ = shutdown.cancelled() => {},
                            _ = tokio::time::sleep(options.sleep) => {},
                        }
                    }
                    listener.abort();
                    result
                } else {
                    let (signal_state, state) = watch::channel(WorkerSignalState::Running);
                    cadence.signal_state = Some(state);
                    let connection_name = connection.get_connection_name();
                    let mut signals = WorkerSignals::new(
                        &connection_name,
                        if queues.is_empty() {
                            connection.default_queue().to_owned()
                        } else {
                            queues.join(",")
                        },
                        &options,
                    )
                    .map_err(crate::queue::backend)?;
                    let run = worker.daemon_with_status(
                        &*connection,
                        &queues,
                        &options,
                        &cadence,
                        &shutdown,
                        |event| status.write(event),
                    );
                    tokio::pin!(run);
                    tokio::select! {
                        biased;
                        () = signals.monitor(&worker, &manager, &shutdown, &signal_state) => {
                            if terminal { app.begin_shutdown(); }
                            run.await
                        },
                        result = &mut run => result,
                    }
                }
            };
            #[cfg(feature = "sqs")]
            let run = crate::foundation::cloud::worker::scope(
                &container,
                connection.clone(),
                &queues,
                run,
            );
            let result = run.await;
            result.map(|(_, exit_code)| exit_code).map_err(error)
        })
    }
}

// the framework selects max(backoff, delay) before Worker splits the backoff schedule.
// PHP compares a comma-separated nonnumeric string to the decimal delay lexically.
fn backoff(args: &clap::ArgMatches) -> Vec<Duration> {
    let values: Vec<u32> = args
        .get_many::<u32>("backoff")
        .into_iter()
        .flatten()
        .copied()
        .collect();
    let delay = args
        .try_get_one::<u32>("delay")
        .ok()
        .flatten()
        .copied()
        .unwrap_or(0);
    let use_delay = if values.len() <= 1 {
        delay > values.first().copied().unwrap_or(0)
    } else {
        let raw = args
            .get_raw("backoff")
            .into_iter()
            .flatten()
            .map(|value| value.to_string_lossy())
            .collect::<Vec<_>>()
            .join(",");
        delay.to_string() > raw
    };
    if use_delay {
        vec![duration(delay)]
    } else {
        values.into_iter().map(duration).collect()
    }
}

pub(super) fn memory_limit(value: &str, budget: Option<u64>) -> Result<u64, ConsoleError> {
    let invalid =
        || ConsoleError::new("--memory requires a whole number of MiB or a finite percentage");
    let Some(percent) = value.strip_suffix('%') else {
        let mib = value.parse::<i64>().map_err(|_| invalid())?;
        return u64::try_from(mib)
            .unwrap_or_default()
            .checked_mul(MEBIBYTE)
            .ok_or_else(invalid);
    };
    let percent = percent
        .parse::<f64>()
        .ok()
        .filter(|percent| percent.is_finite())
        .ok_or_else(invalid)?;
    if percent <= 0.0 {
        return Ok(0);
    }
    let bytes = budget
        .filter(|budget| *budget > 0)
        .and_then(|budget| budget.checked_mul(MEBIBYTE))
        .ok_or_else(|| {
            ConsoleError::new(
                "a positive queue.memory_limit in MiB is required for --memory percentages",
            )
        })?;
    let limit = ((percent / 100.0) * bytes as f64).ceil().max(1.0);
    if limit >= u64::MAX as f64 {
        return Err(invalid());
    }
    Ok(limit as u64)
}

pub(super) fn flag(name: &'static str) -> Arg {
    Arg::new(name).long(name).action(ArgAction::SetTrue)
}
pub(super) fn seconds(name: &'static str) -> Arg {
    Arg::new(name).long(name).value_parser(value_parser!(u32))
}
fn duration(seconds: u32) -> Duration {
    Duration::from_secs(u64::from(seconds))
}

#[cfg(test)]
#[path = "../../../tests/unit/queue_work_backoff.rs"]
mod queue_work_backoff;

pub(super) fn error(error: impl std::fmt::Display) -> ConsoleError {
    ConsoleError::new(error.to_string())
}
