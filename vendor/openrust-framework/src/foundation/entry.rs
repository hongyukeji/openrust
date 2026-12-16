use std::{env, error::Error, ffi::OsStr, path::Path, process::ExitCode, sync::Arc};

use crate::{
    console::ConsoleError,
    contracts::{container::Container as _, foundation::Application as _},
};

use super::{
    Application,
    console::config_cache_command::{ExecutableEntry, WRITE_COMMAND, write_fresh},
    console::serve_command,
};

#[derive(Clone)]
pub(super) struct StartupOptions {
    pub(super) environment: Option<String>,
    pub(super) use_cache: bool,
}

tokio::task_local! {
    static STARTUP_OPTIONS: StartupOptions;
}

pub(super) fn startup_options() -> StartupOptions {
    STARTUP_OPTIONS
        .try_with(Clone::clone)
        .unwrap_or(StartupOptions {
            environment: None,
            use_cache: true,
        })
}

fn command_startup(arguments: &[std::ffi::OsString]) -> Result<StartupOptions, ConsoleError> {
    let first = arguments.first();
    let cache_writer = first.is_some_and(|arg| arg == WRITE_COMMAND);
    let positional_environment = if cache_writer {
        Some(2)
    } else if first.is_some_and(|arg| arg == serve_command::CHILD_COMMAND) {
        Some(6)
    } else {
        None
    };
    if let Some(index) = positional_environment {
        let environment = arguments
            .get(index)
            .map(|arg| {
                arg.to_str()
                    .ok_or_else(|| ConsoleError::new("环境名称必须为 UTF-8"))
            })
            .transpose()?
            .map(str::to_owned);
        return Ok(StartupOptions {
            environment,
            use_cache: !cache_writer,
        });
    }
    Ok(StartupOptions {
        environment: super::environment_detector::console_environment(arguments)?
            .map(str::to_owned),
        use_cache: true,
    })
}

/// Selects the process entry point before creating the application.
pub async fn run_application(
    create: impl FnOnce() -> Result<Application, Box<dyn Error + Send + Sync>>,
) -> ExitCode {
    let mut arguments = env::args_os().peekable();
    let executable = arguments.next();
    let artisan = match arguments.next() {
        None => false,
        Some(mode) if mode == "artisan" => true,
        Some(_) => {
            let name = executable
                .as_deref()
                .and_then(|path| Path::new(path).file_name());
            eprintln!(
                "Usage: {} [artisan [COMMAND]]",
                name.unwrap_or_else(|| OsStr::new("app")).to_string_lossy()
            );
            return ExitCode::from(2);
        }
    };
    #[cfg(windows)]
    if artisan
        && arguments
            .peek()
            .is_some_and(|arg| arg == super::console::dev_command::WINDOWS_CHILD)
    {
        arguments.next();
        if let Err(error) = crate::process::windows_job::wait_for_assignment() {
            eprintln!("Development child startup failed: {error}");
            return ExitCode::FAILURE;
        }
        match arguments.next() {
            Some(kind) if kind == "artisan" => {}
            Some(kind) if kind == "shell" => {
                if let Some(script) = arguments.next()
                    && arguments.next().is_none()
                {
                    match super::console::dev_command::run_shell_child(script).await {
                        Ok(code) => std::process::exit(code),
                        Err(error) => eprintln!("Development shell failed: {error}"),
                    }
                } else {
                    eprintln!("Invalid development shell arguments");
                }
                return ExitCode::FAILURE;
            }
            _ => {
                eprintln!("Invalid development child kind");
                return ExitCode::FAILURE;
            }
        }
    }
    let isolated_job = artisan
        && arguments
            .peek()
            .is_some_and(|arg| arg == crate::queue::isolated_job::COMMAND);
    #[cfg(windows)]
    if isolated_job && let Err(error) = crate::queue::isolated_job::wait_for_assignment() {
        eprintln!("Queue job execution process failed: {error}");
        return ExitCode::FAILURE;
    }
    let arguments: Vec<_> = arguments.collect();
    let job = if isolated_job {
        match crate::queue::isolated_job::read_request(arguments.get(1).map(Path::new)).await {
            Ok(job) => Some(job),
            Err(error) => {
                eprintln!("Queue job execution process failed: {error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };
    let startup = match job.as_ref() {
        Some((_, request)) => Ok(StartupOptions {
            environment: request.environment().map(str::to_owned),
            use_cache: true,
        }),
        None => command_startup(&arguments),
    };
    let startup = match startup {
        Ok(startup) => startup,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let app = match STARTUP_OPTIONS.sync_scope(startup, create) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("Application startup failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    app.container()
        .instance(Arc::new(ExecutableEntry))
        .expect("compiled entry is initially unbound");
    app.shared
        .process_logging
        .store(true, std::sync::atomic::Ordering::Release);
    let application = app.share();
    let (result, error_context) = if artisan {
        if let Some((directory, request)) = job {
            let result = crate::queue::isolated_job::serve(app, directory, request).await;
            (result.map(|()| 0), "Queue job execution process failed")
        } else if arguments
            .first()
            .is_some_and(|argument| argument == serve_command::CHILD_COMMAND)
        {
            let result = serve_command::child(app, &arguments[1..]).await;
            (result.map(|()| 0), "Development HTTP server failed")
        } else if arguments
            .first()
            .is_some_and(|argument| argument == WRITE_COMMAND)
        {
            let result = async {
                let destination = arguments.get(1).map(Path::new).ok_or_else(|| {
                    ConsoleError::new("Missing configuration cache staging path.")
                })?;
                let selected = arguments
                    .get(2)
                    .map(|argument| {
                        argument
                            .to_str()
                            .ok_or_else(|| ConsoleError::new("Invalid environment name."))
                    })
                    .transpose()?;
                write_fresh(app, destination, selected).await
            }
            .await;
            (result.map(|()| 0), "Configuration cache build failed")
        } else {
            (app.handle_command(&arguments).await, "Artisan failed")
        }
    } else {
        (app.start().await.map(|()| 0), "Application startup failed")
    };
    if let Ok(dispatcher) = application.container().make::<crate::events::Dispatcher>()
        && dispatcher.has_listeners(super::events::ApplicationTerminating::NAME)
    {
        use crate::contracts::events::Dispatcher as _;
        if let Err(error) = dispatcher
            .dispatch(
                Arc::new(super::events::ApplicationTerminating),
                &mut crate::events::EventContext::new(),
            )
            .await
        {
            eprintln!("应用收尾事件执行失败：{error}");
        }
    }
    if let Some(guard) = application.shared.log_guard.get()
        && let Err(error) = guard.flush()
    {
        eprintln!("退出前日志刷新失败：{error}");
    }
    match result {
        Ok(status) => ExitCode::from(console_exit_code(status)),
        Err(error) => {
            eprintln!("{error_context}: {error}");
            let status = super::runner::exit_status(error.as_ref()).unwrap_or(1);
            ExitCode::from(status)
        }
    }
}

pub(crate) const fn console_exit_code(status: i32) -> u8 {
    if status >= 0 && status <= u8::MAX as i32 {
        status as u8
    } else {
        1
    }
}
