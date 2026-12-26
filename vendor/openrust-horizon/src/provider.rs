use crate::{
    Dashboard, Error, ForgetJobTimer, JobDeleted, JobFailed, JobPayloadMetadata, JobPending,
    JobPushed, JobRecord, JobReleased, JobReserved, JobsMigrated, MarkJobAsComplete,
    MarkJobAsReleased, MarkJobAsReserved, MarkJobsAsMigrated, Repository, StartTimingJob,
    Stopwatch, StoreJob, StoreMonitoredTags, UpdateJobMetrics, job_listeners::listener_error,
};
use openrust::support::facades::Facade;
use openrust::{
    contracts::{
        container::{BindingResolutionError, Container as _},
        events::{Dispatcher as _, Event, Listener},
        foundation::Application as _,
    },
    events::{Delivery, EventContext, EventError, EventFuture, EventResult, ListenerResponse},
    foundation::Application,
    http::HttpFuture,
    queue::events::*,
    support::{ProviderResult, ServiceProvider, php_round_half_up},
};
use std::sync::Arc;

pub struct HorizonServiceProvider;
fn binding() -> BindingResolutionError {
    BindingResolutionError::FactoryFailed {
        service: "Horizon",
        source: Box::new(Error::InvalidConfiguration),
    }
}
impl ServiceProvider for HorizonServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        self.merge_startup_config(config, crate::configuration::load(env)?, "horizon")?;
        Ok(())
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container()
                .singleton::<crate::notifications::NotificationRoutes, _>(|_| {
                    Ok(Arc::new(crate::notifications::NotificationRoutes::default()))
                })?;
            app.container()
                .singleton_if::<dyn crate::LongWaitNotificationFactory, _>(|_| {
                    Ok(Arc::new(
                        crate::notifications::DefaultLongWaitNotificationFactory,
                    ))
                })?;
            app.container()
                .singleton::<crate::tags::TagManager, _>(|_| {
                    Ok(Arc::new(crate::tags::TagManager::default()))
                })?;
            app.container()
                .singleton::<crate::silenced::SilencedTypes, _>(|_| {
                    Ok(Arc::new(crate::silenced::SilencedTypes::default()))
                })?;
            app.container()
                .singleton_if::<Stopwatch, _>(|_| Ok(Arc::default()))?;
            app.container()
                .singleton::<Dashboard, _>(|_| Ok(Arc::new(Dashboard::default())))?;
            app.container()
                .singleton::<crate::master_names::MasterNames, _>(|_| Ok(Arc::default()))?;
            app.container().singleton::<Repository, _>(|container| {
                let config =
                    container.get::<dyn openrust::contracts::config::Repository>("config")?;
                let name = config
                    .get("horizon.use")
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .ok_or_else(binding)?;
                let prefix = config
                    .get("horizon.prefix")
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .ok_or_else(binding)?;
                let retention = config
                    .get("horizon.retention")
                    .and_then(|v| v.as_u64())
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or_else(binding)?;
                let redis = container.make::<openrust::redis::RedisManager>()?;
                let connection = if config
                    .get(&format!("database.redis.clusters.{name}"))
                    .is_some()
                {
                    redis.cluster_connection(&name)
                } else {
                    redis.raw_connection(Some(&name))
                }
                .map_err(|_| binding())?;
                let mut repository = Repository::new(connection, prefix, retention)
                    .and_then(|repository| repository.with_config(config.as_ref()))
                    .map_err(|_| binding())?;
                repository.master_names = container.make::<crate::master_names::MasterNames>()?;
                Ok(Arc::new(repository))
            })?;
            app.container()
                .singleton_if::<crate::RedisHorizonCommandQueue, _>(|container| {
                    Ok(Arc::new(
                        container
                            .make::<Repository>()?
                            .command_queue()
                            .using_master_lease(),
                    ))
                })?;
            app.container()
                .bind_if::<dyn crate::HorizonCommandQueue, _>(|container| {
                    Ok(container.make::<crate::RedisHorizonCommandQueue>()?)
                })?;
            Ok(())
        })
    }
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.publishes(
                app,
                &[("config/horizon.rs", include_bytes!("../config/horizon.rs"))],
                "horizon-config",
            )?;
            self.publishes(
                app,
                &[(
                    "app/providers/horizon_service_provider.rs",
                    include_bytes!("../stubs/horizon_service_provider.rs"),
                )],
                "horizon-provider",
            )?;
            self.commands(app, crate::console::register);
            self.load_routes_from(app, crate::dashboard::configured_routes)?;
            JobPayloadMetadata::register(
                app.make::<openrust::queue::QueueManager>().await?.as_ref(),
            );
            let dispatcher = app.make::<openrust::events::Dispatcher>().await?;
            for listener in [
                Arc::new(crate::TrimRecentJobs) as Arc<dyn Listener>,
                Arc::new(crate::TrimFailedJobs),
                Arc::new(crate::TrimMonitoredJobs),
            ] {
                dispatcher.listen(
                    crate::MasterSupervisorLooped::NAME,
                    listener,
                    Delivery::Sync,
                )?;
            }
            dispatcher.listen(
                crate::MasterSupervisorLooped::NAME,
                Arc::new(crate::ExpireSupervisors),
                Delivery::Sync,
            )?;
            dispatcher.listen(
                crate::SupervisorLooped::NAME,
                Arc::new(crate::MonitorSupervisorMemory),
                Delivery::Sync,
            )?;
            dispatcher.listen(
                crate::MasterSupervisorLooped::NAME,
                Arc::new(crate::MonitorMasterSupervisorMemory),
                Delivery::Sync,
            )?;
            dispatcher.listen(
                crate::SupervisorLooped::NAME,
                Arc::new(crate::MonitorWaitTimes),
                Delivery::Sync,
            )?;
            dispatcher.listen(
                crate::LongWaitDetected::NAME,
                Arc::new(crate::SendNotification),
                Delivery::Sync,
            )?;
            let listener = Arc::new(JobListener {
                stopwatch: app.make::<Stopwatch>().await?,
            });
            for name in [
                RedisJobQueueing::NAME,
                JobQueued::NAME,
                RedisJobReserved::NAME,
                RedisJobsMigrated::NAME,
                RedisJobReleased::NAME,
                RedisJobDeleted::NAME,
                RedisJobFailed::NAME,
                JobPending::NAME,
                JobPushed::NAME,
                JobReserved::NAME,
                JobsMigrated::NAME,
                JobDeleted::NAME,
                JobFailed::NAME,
                JobReleased::NAME,
                JobAttempted::NAME,
                JobExceptionOccurred::NAME,
            ] {
                dispatcher.listen(name, listener.clone(), Delivery::Sync)?;
            }
            Ok(())
        })
    }
}
struct JobListener {
    stopwatch: Arc<Stopwatch>,
}

fn uses_redis(connection: &str) -> EventResult<bool> {
    let config = openrust::support::facades::Config::get_facade_root()?;
    Ok(config
        .get(&format!("queue.connections.{connection}.driver"))
        .is_some_and(|driver| driver.as_str() == Some("redis")))
}

impl Listener for JobListener {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            use openrust::support::facades::Event as EventFacade;
            if let Some(event) = event.downcast_ref::<RedisJobQueueing>() {
                EventFacade::dispatch(JobPending {
                    connection_name: event.connection_name.clone(),
                    queue: event.queue.clone(),
                    id: event.id.clone(),
                    payload: event.job.clone(),
                })
                .await?;
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<JobQueued>() {
                if !uses_redis(&event.connection_name)? {
                    return Ok(None);
                }
                EventFacade::dispatch(JobPushed {
                    connection_name: event.connection_name.clone(),
                    queue: event.queue.clone(),
                    id: event.id.clone(),
                    payload: event.job.clone(),
                })
                .await?;
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<RedisJobReserved>() {
                EventFacade::dispatch(JobReserved {
                    connection_name: event.connection_name.clone(),
                    job: event.job.clone(),
                })
                .await?;
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<RedisJobsMigrated>() {
                EventFacade::dispatch(JobsMigrated {
                    connection_name: event.connection_name.clone(),
                    queue: event.queue.clone(),
                    payloads: event.jobs.clone(),
                })
                .await?;
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<RedisJobReleased>() {
                EventFacade::dispatch(JobReleased {
                    connection_name: event.connection_name.clone(),
                    job: event.job.clone(),
                    delay: event.delay,
                })
                .await?;
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<RedisJobDeleted>() {
                EventFacade::dispatch(JobDeleted {
                    connection_name: event.connection_name.clone(),
                    job: event.job.clone(),
                    failed: event.failed,
                    duration: event.duration,
                })
                .await?;
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<RedisJobFailed>() {
                EventFacade::dispatch(JobFailed {
                    connection_name: event.connection_name.clone(),
                    job: event.job.clone(),
                    exception: event.exception.clone(),
                })
                .await?;
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<JobPending>() {
                let repository = crate::dashboard::Store::get_facade_root()?;
                let metadata =
                    JobPayloadMetadata::tags_and_silence(&event.payload).map_err(|source| {
                        EventError::Listener {
                            source: Box::new(source),
                        }
                    })?;
                StoreJob::new(repository.jobs())
                    .record(event, metadata)
                    .await
                    .map_err(|source| EventError::Listener {
                        source: Box::new(source),
                    })?;
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<JobPushed>() {
                let repository = crate::dashboard::Store::get_facade_root()?;
                let (tags, _) =
                    JobPayloadMetadata::tags_and_silence(&event.payload).map_err(|source| {
                        EventError::Listener {
                            source: Box::new(source),
                        }
                    })?;
                StoreMonitoredTags::new(repository.tags())
                    .record(event, &tags)
                    .await
                    .map_err(|source| EventError::Listener {
                        source: Box::new(source),
                    })?;
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<JobsMigrated>() {
                if !event.payloads.is_empty() {
                    let repository = crate::dashboard::Store::get_facade_root()?;
                    MarkJobsAsMigrated::new(repository.jobs())
                        .record(event)
                        .await
                        .map_err(listener_error)?;
                }
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<JobReserved>() {
                if uses_redis(&event.connection_name)? {
                    let repository = crate::dashboard::Store::get_facade_root()?;
                    let metadata = JobPayloadMetadata::tags_and_silence(&event.job.payload)
                        .map_err(listener_error)?;
                    if MarkJobAsReserved::new(repository.jobs())
                        .record(event, metadata)
                        .await
                        .map_err(listener_error)?
                    {
                        StartTimingJob::record(&self.stopwatch, event);
                    }
                }
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<JobExceptionOccurred>() {
                ForgetJobTimer::record(&self.stopwatch, &event.job);
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<JobReleased>() {
                if uses_redis(&event.connection_name)? {
                    let repository = crate::dashboard::Store::get_facade_root()?;
                    let metadata = JobPayloadMetadata::tags_and_silence(&event.job.payload)
                        .map_err(listener_error)?;
                    MarkJobAsReleased::new(repository.jobs())
                        .record(event, metadata)
                        .await?;
                    ForgetJobTimer::record(&self.stopwatch, &event.job);
                }
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<JobDeleted>() {
                if event.failed {
                    ForgetJobTimer::record(&self.stopwatch, &event.job);
                } else if uses_redis(&event.connection_name)? {
                    let repository = crate::dashboard::Store::get_facade_root()?;
                    let metadata = JobPayloadMetadata::tags_and_silence(&event.job.payload)
                        .map_err(listener_error)?;
                    let duration = UpdateJobMetrics::duration(&self.stopwatch, event);
                    MarkJobAsComplete::new(repository.jobs(), repository.tags())
                        .record(event, metadata, duration, true)
                        .await
                        .map_err(listener_error)?;
                    ForgetJobTimer::record(&self.stopwatch, &event.job);
                }
                return Ok(None);
            }
            let (connection, job, phase, exception, duration) =
                if let Some(e) = event.downcast_ref::<JobFailed>() {
                    (
                        &e.connection_name,
                        &e.job,
                        "failed",
                        Some(e.exception.as_str()),
                        0.,
                    )
                } else if let Some(e) = event.downcast_ref::<JobAttempted>() {
                    (
                        &e.connection_name,
                        &e.job,
                        "finalize",
                        e.exception.as_deref(),
                        php_round_half_up(e.duration.unwrap_or_default(), 100.),
                    )
                } else {
                    return Ok(None);
                };
            if !uses_redis(connection)? {
                return Ok(None);
            }
            let repository = crate::dashboard::Store::get_facade_root()?;
            let (tags, silenced) =
                JobPayloadMetadata::tags_and_silence(&job.payload).map_err(listener_error)?;
            let duration = if phase == "finalize" && exception.is_none() {
                self.stopwatch
                    .check_attempt(&job.id, job.attempts)
                    .unwrap_or(duration)
            } else {
                duration
            };
            let record = JobRecord::from_snapshot(connection, job, duration);
            repository
                .record_payload(record, phase, &job.payload, &tags, silenced, exception)
                .await
                .map_err(listener_error)?;
            ForgetJobTimer::record(&self.stopwatch, job);
            Ok(None)
        })
    }
}
