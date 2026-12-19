use std::{error::Error, io, path::Path, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};

use crate::{
    concurrency::{DeferredCallbacks, TransferredRun, restore_deferred},
    container::Container,
    contracts::debug::{Exception, ExceptionHandler},
    contracts::{container::Container as _, queue::Job},
    foundation::Application,
    support::facades::isolated_scope,
};

use super::{ChainUpdate, JobContext, Payload, QueueManager, QueueResult, backend};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::wait_for_assignment;

pub(crate) const COMMAND: &str = "__queue-execute-reservation";

#[derive(Serialize, Deserialize)]
pub(crate) struct Request {
    #[serde(default)]
    command: Option<String>,
    payload: Payload,
    #[serde(default)]
    job_id: Option<String>,
    connection: String,
    queue: String,
    attempts: u32,
    environment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    observation_parent: Option<crate::foundation::observability::TraceContext>,
}

impl Request {
    pub(crate) fn environment(&self) -> Option<&str> {
        self.environment.as_deref()
    }
}

#[derive(Serialize, Deserialize)]
struct Response {
    error: Option<String>,
    missing_model: Option<String>,
    missing_keys: Option<Vec<String>>,
    #[serde(default)]
    rate_limit: Option<(u32, Duration)>,
    #[serde(default)]
    debounced: bool,
    release_after: Option<Duration>,
    #[serde(default)]
    deleted: bool,
    fail_immediately: bool,
    #[serde(default)]
    settled_failure: bool,
    stop_retries: Option<bool>,
    chain_update: Option<ChainUpdate>,
    #[serde(default)]
    batch_additions: Vec<crate::bus::BatchJob>,
    #[serde(default)]
    cancel_batch: bool,
    deferred: Vec<TransferredRun>,
}

pub(crate) async fn read_request(
    directory: Option<&Path>,
) -> Result<(&Path, Request), Box<dyn Error + Send + Sync>> {
    let directory =
        directory.ok_or_else(|| io::Error::other("missing queue execution directory"))?;
    let request = serde_json::from_slice(&tokio::fs::read(directory.join("request.json")).await?)?;
    Ok((directory, request))
}

pub(crate) async fn serve(
    mut app: Application,
    directory: &Path,
    request: Request,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    #[cfg(unix)]
    crate::process::inherit_queue_process_group();
    app.boot_with_environment(request.environment.as_deref())
        .await?;
    let container = app.container_handle();
    let manager = container.make::<QueueManager>()?;
    let mut context = JobContext {
        job_id: request.job_id,
        connection: request.connection,
        queue: request.queue,
        attempts: request.attempts,
        ..Default::default()
    };
    let origin = crate::log::context::Origin::enabled(&container).then(|| {
        crate::log::context::Origin::Queue {
            command: request.command.clone(),
            queue: context.queue.clone(),
            job: request.payload.name().into(),
        }
    });
    let execution = isolated_scope(container.clone(), async {
        use crate::log::context::Context;
        let repository = Context::repository().map_err(backend)?;
        Context::hooks()
            .map_err(backend)?
            .hydrate(&request.payload.context, &repository);
        use crate::foundation::observability::{self, JobOutcome, Operation, Outcome};
        let result = observability::begin(
            &container,
            Operation::JobExecution {
                name: request.payload.name(),
                parent: request.observation_parent.as_ref(),
            },
        )
        .run(
            async {
                match super::debounce::superseded(&request.payload).await {
                    Ok(true) => return (Err(super::QueueError::Debounced), JobOutcome::Debounced),
                    Err(error) => return (Err(error), JobOutcome::Failed),
                    Ok(false) => {}
                }
                let result = manager
                    .fire_isolated_job(&mut context, &request.payload)
                    .await;
                let outcome = if request.payload.delete_when_missing_models
                    && result
                        .as_ref()
                        .is_err_and(super::QueueError::is_missing_model)
                {
                    JobOutcome::MissingModels
                } else if result.is_err() || context.fail_immediately {
                    JobOutcome::Failed
                } else if context.release_after.is_some() {
                    JobOutcome::Released
                } else if context.deleted {
                    JobOutcome::Deleted
                } else {
                    JobOutcome::Processed
                };
                (result, outcome)
            },
            |(_, outcome)| Outcome::Job(*outcome),
        )
        .await
        .0;
        if let Err(error) = &result
            && !context.fail_immediately
            && !context.settled_failure
            && !error.is_missing_model()
            && !matches!(error, super::QueueError::Debounced)
        {
            context.stop_retries = Some(
                container
                    .make::<dyn ExceptionHandler>()
                    .is_ok_and(|handler| handler.should_stop_retries(&Exception::Error(error))),
            );
        }
        result
    });
    let deferred = DeferredCallbacks::for_isolated_job();
    let result = crate::log::context::Origin::scope(
        container.clone(),
        origin.clone(),
        Box::pin(deferred.scope(Box::pin(execution))),
    )
    .await;
    let transfers = crate::log::context::Origin::scope(
        container.clone(),
        origin,
        Box::pin(isolated_scope(container, async {
            deferred
                .invoke(&app, result.is_ok() && !context.fail_immediately)
                .await;
            deferred.take_transfers()
        })),
    )
    .await;
    let (missing_model, missing_keys) = match &result {
        Err(super::QueueError::MissingModel(table)) => (Some(table.clone()), None),
        Err(super::QueueError::MissingModels(missing)) => (
            Some(missing.model().to_owned()),
            Some(missing.keys().to_vec()),
        ),
        _ => (None, None),
    };
    let response = Response {
        missing_model,
        missing_keys,
        rate_limit: result
            .as_ref()
            .err()
            .and_then(super::typed_job::rate_limit)
            .map(|limit| (limit.limit(), limit.retry_after().into())),
        debounced: matches!(&result, Err(super::QueueError::Debounced)),
        error: result.err().map(|error| {
            let mut text = error.to_string();
            let mut source = error.source();
            while let Some(error) = source {
                text.push_str(": ");
                text.push_str(&error.to_string());
                source = error.source();
            }
            text
        }),
        release_after: context.release_after,
        deleted: context.deleted,
        fail_immediately: context.fail_immediately,
        settled_failure: context.settled_failure,
        stop_retries: context.stop_retries,
        chain_update: context.chain_update,
        batch_additions: context.batch_additions,
        cancel_batch: context.cancel_batch,
        deferred: transfers,
    };
    tokio::fs::write(
        directory.join("response.json"),
        serde_json::to_vec(&response)?,
    )
    .await?;
    Ok(())
}

#[cfg(any(unix, windows))]
pub(super) async fn execute(
    app: &Arc<Container>,
    job: &mut dyn Job,
    context: &mut JobContext<'_>,
    timeout: Duration,
) -> QueueResult<Option<QueueResult<()>>> {
    use std::path::PathBuf;

    use super::QueueError;
    #[cfg(unix)]
    use crate::process::{ChildGroup, Signal};

    let directory = tempfile::tempdir().map_err(backend)?;
    let environment_file = app.get::<PathBuf>("env.file")?;
    let environment = environment_file
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix(".env."))
        .map(str::to_owned);
    let request = Request {
        command: match crate::log::context::Origin::current() {
            Some(crate::log::context::Origin::Console { command })
            | Some(crate::log::context::Origin::Queue { command, .. }) => command,
            _ => None,
        },
        payload: job.payload().clone(),
        job_id: Some(job.get_job_id().to_owned()),
        connection: job.get_connection_name().into(),
        queue: job.get_queue().into(),
        attempts: job.attempts(),
        environment,
        observation_parent: crate::foundation::observability::current_trace(app),
    };
    let encoded = serde_json::to_vec(&request).map_err(backend)?;
    tokio::fs::write(directory.path().join("request.json"), encoded)
        .await
        .map_err(backend)?;
    let mut command = tokio::process::Command::new(std::env::current_exe().map_err(backend)?);
    command.arg("artisan").arg(COMMAND).arg(directory.path());
    if let Some(root) = environment_file.parent() {
        command.env("APP_BASE_PATH", root);
    }
    #[cfg(unix)]
    let mut child =
        ChildGroup::spawn(command.stdin(std::process::Stdio::null())).map_err(backend)?;
    #[cfg(windows)]
    let mut child = windows::ChildJob::spawn(&mut command)
        .await
        .map_err(backend)?;
    // The driver's lease is already ticking while the executor boots.
    let result = if timeout.is_zero() {
        Ok(child.wait().await)
    } else {
        tokio::time::timeout(timeout, child.wait()).await
    };
    let status = match result {
        Ok(status) => status.map_err(backend)?,
        Err(_) => {
            #[cfg(unix)]
            child.signal(Signal::Kill).map_err(backend)?;
            #[cfg(windows)]
            child.terminate().map_err(backend)?;
            child.wait().await.map_err(backend)?;
            return Ok(None);
        }
    };
    if !status.success() {
        return Err(QueueError::Execution {
            source: std::sync::Arc::new(io::Error::other(format!(
                "queue execution process exited with {status}"
            ))),
        });
    }
    let response: Response = serde_json::from_slice(
        &tokio::fs::read(directory.path().join("response.json"))
            .await
            .map_err(backend)?,
    )
    .map_err(backend)?;
    for run in response.deferred {
        if let Err(error) = restore_deferred(app.clone(), run)
            && let Ok(handler) = app.make::<dyn ExceptionHandler>()
        {
            let shared = crate::contracts::debug::SharedException::new(error);
            let _ = handler.report(&Exception::Error(&shared)).await;
        }
    }
    context.release_after = response.release_after;
    context.deleted = response.deleted;
    context.fail_immediately = response.fail_immediately;
    context.settled_failure = response.settled_failure;
    context.stop_retries = response.stop_retries;
    context.chain_update = response.chain_update;
    context.batch_additions = response.batch_additions;
    context.cancel_batch = response.cancel_batch;
    if response.debounced {
        return Ok(Some(Err(QueueError::Debounced)));
    }
    if let Some((limit, wait)) = response.rate_limit {
        let error = crate::rate_limit::TooManyAttempts::from_queue_response(limit, wait);
        return Ok(Some(Err(super::typed_job::execution(error.into()))));
    }
    if let Some(table) = response.missing_model {
        if let Some(keys) = response.missing_keys
            && let Some(model) = inventory::iter::<super::__ModelName>
                .into_iter()
                .find(|name| name.0 == table)
        {
            let missing = super::MissingModels::new(model.0, keys);
            return Ok(Some(Err(QueueError::MissingModels(missing))));
        }
        return Ok(Some(Err(QueueError::MissingModel(table))));
    }
    Ok(Some(response.error.map_or(Ok(()), |error| {
        Err(QueueError::Execution {
            source: std::sync::Arc::new(io::Error::other(error)),
        })
    })))
}

#[cfg(not(any(unix, windows)))]
pub(super) async fn execute(
    _: &Arc<Container>,
    _: &mut dyn Job,
    _: &mut JobContext<'_>,
    _: Duration,
) -> QueueResult<Option<QueueResult<()>>> {
    Err(backend(io::Error::new(
        io::ErrorKind::Unsupported,
        "hard queue timeouts require Unix or Windows",
    )))
}
