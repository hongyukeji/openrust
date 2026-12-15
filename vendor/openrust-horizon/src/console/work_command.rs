use crate::{Error, Repository, repository::MasterOwnership};
use clap::{Arg, ArgAction, Command as Syntax, value_parser};
use openrust::{
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    foundation::Application,
    queue::{QueueError, QueueFuture, QueueResult},
};
use std::sync::Arc;

/// Horizon's worker entry point delegates execution to the framework queue worker.
pub struct WorkCommand {
    definition: CommandDefinition,
}

impl Default for WorkCommand {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkCommand {
    pub fn new() -> Self {
        let flag = |name: &'static str| Arg::new(name).long(name).action(ArgAction::SetTrue);
        let seconds = |name: &'static str, default: &'static str| {
            Arg::new(name)
                .long(name)
                .value_parser(value_parser!(u32))
                .default_value(default)
        };
        Self {
            definition: CommandDefinition::new(
                Syntax::new("horizon:work")
                    .hide(true)
                    .about("Start a Horizon queue worker")
                    .arg(Arg::new("connection"))
                    .arg(Arg::new("name").long("name").default_value("default"))
                    .arg(seconds("delay", "0").help("Deprecated: use --backoff"))
                    .arg(seconds("backoff", "0").value_delimiter(',').num_args(1))
                    .arg(
                        Arg::new("max-jobs")
                            .long("max-jobs")
                            .value_parser(value_parser!(u64))
                            .default_value("0"),
                    )
                    .arg(seconds("max-time", "0"))
                    .arg(flag("daemon").help("Deprecated: workers already run in daemon mode"))
                    .arg(flag("force"))
                    .arg(
                        Arg::new("memory")
                            .long("memory")
                            .default_value("128")
                            .allow_hyphen_values(true),
                    )
                    .arg(flag("once"))
                    .arg(flag("listen-once").hide(true).requires("once"))
                    .arg(flag("stop-when-empty"))
                    .arg(seconds("stop-when-empty-for", "0"))
                    .arg(Arg::new("queue").long("queue"))
                    .arg(seconds("sleep", "3"))
                    .arg(seconds("rest", "0"))
                    .arg(Arg::new("supervisor").long("supervisor"))
                    .arg(seconds("timeout", "60"))
                    .arg(seconds("tries", "0"))
                    .arg(flag("json")),
            ),
        }
    }
}

impl Command for WorkCommand {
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
            let supervisor = input.matches().get_one::<String>("supervisor").cloned();
            let ownership = supervisor
                .as_deref()
                .map(MasterOwnership::inherited)
                .transpose()
                .map_err(super::error)?
                .flatten();
            let mut worker = openrust::queue::console::WorkCommand::new();
            if ownership.is_some() || !input.matches().get_flag("once") {
                let repository = app.make::<Repository>().await.map_err(super::error)?;
                worker = worker.with_reservation_guard(reservation_guard(
                    repository,
                    supervisor.clone(),
                    ownership,
                ));
            }
            let scoped_input = input
                .shutdown()
                .map(|shutdown| input.with_shutdown(shutdown.child_token()));
            #[cfg(windows)]
            let parent = supervisor
                .as_ref()
                .and_then(|_| openrust::process::ParentShutdown::inherited());
            #[cfg(windows)]
            let scoped_input = scoped_input.or_else(|| {
                parent.map(|_| input.with_shutdown(tokio_util::sync::CancellationToken::new()))
            });
            #[cfg(unix)]
            let parent = rustix::process::getppid();
            let watch = async {
                #[cfg(unix)]
                {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                        if supervisor.is_some() && rustix::process::getppid() != parent {
                            return Ok::<(), std::io::Error>(());
                        }
                    }
                }
                #[cfg(windows)]
                {
                    crate::signals::parent_closed(parent).await
                }
                #[cfg(not(any(unix, windows)))]
                std::future::pending::<std::io::Result<()>>().await
            };
            let work = worker.handle(app, scoped_input.as_ref().unwrap_or(input), output);
            tokio::pin!(work);
            tokio::select! {
                biased;
                closed = watch => {
                    if let Some(shutdown)=scoped_input.as_ref().and_then(Input::shutdown) { shutdown.cancel(); }
                    else {
                        #[cfg(unix)]
                        rustix::process::kill_process(rustix::process::getpid(),rustix::process::Signal::TERM).map_err(|_|ConsoleError::new("Unable to stop orphaned Horizon worker."))?;
                    }
                    closed.map_err(super::error).and(work.await)
                },
                result = &mut work => result,
            }
        })
    }
}

fn reservation_guard(
    repository: Arc<Repository>,
    supervisor: Option<String>,
    ownership: Option<MasterOwnership>,
) -> impl Fn() -> QueueFuture<'static, QueueResult<bool>> {
    #[cfg(windows)]
    let parent = supervisor
        .as_ref()
        .and_then(|_| openrust::process::ParentShutdown::inherited());
    let context = Arc::new((supervisor, ownership));
    move || {
        let repository = repository.clone();
        let context = context.clone();
        Box::pin(async move {
            #[cfg(windows)]
            if let Some(pipe) = parent
                && pipe.is_closed().map_err(|source| QueueError::Execution {
                    source: Arc::new(source),
                })?
            {
                return Ok(false);
            }
            match repository
                .reservations_paused(context.0.as_deref(), context.1.as_ref())
                .await
            {
                Ok(paused) => Ok(!paused),
                Err(error @ Error::MasterOwnershipLost) => Err(QueueError::Execution {
                    source: Arc::new(error),
                }),
                Err(_) => Ok(false),
            }
        })
    }
}
