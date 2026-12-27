#[cfg(feature = "redis")]
use crate::redis::RedisManager;
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet},
    sync::{
        Arc, Mutex, OnceLock, RwLock, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

use serde::Deserialize;
use serde_json::Value;

use crate::{
    bus::{
        Batch, BatchCallback, BatchContinuation, BatchJob, BatchPhase, ChainCallback,
        DatabaseBatchRepository, new_batch,
    },
    cache::{CacheManager, Ttl},
    container::Container,
    contracts::{
        config::Repository,
        container::Container as _,
        events::{Dispatcher as _, Event},
        queue::{Factory, Job, JobHandler, Queue as Contract},
    },
    database::{Connection, DatabaseError, DatabaseManager, Transaction},
    events::{Dispatcher, EventContext, ListenerResponse},
    support::facades::{application_scope, scope},
};

#[cfg(feature = "redis")]
use super::RedisQueue;
use super::{
    DatabaseQueue, DispatchOptions, DispatchResult, JobPopCallback, Payload, Queue, QueueError,
    QueueResult, SyncQueue, backend,
    events::{
        JobQueued, JobRetryRequested, QueuePaused, QueueResumed, QueuesPaused, QueuesResumed,
        UniqueJobSkipped,
    },
    failed::{FailedJob, FailedJobProviderInterface},
    new_id, queue_name,
    worker_control::WorkerControl,
};

/// 队列可领取、延迟和租约有效的任务快照。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QueueSizes {
    pub pending: u64,
    pub delayed: u64,
    pub reserved: u64,
    pub oldest_pending: Option<crate::time::Timestamp>,
    pub approximate: bool,
}

impl QueueSizes {
    pub const fn total(&self) -> u64 {
        self.pending
            .saturating_add(self.delayed)
            .saturating_add(self.reserved)
    }
}

// 配置仓储可在运行时切换默认连接。每个配置名只保留一份，直到管理器释放，
// 使切换前返回的借用保持有效，不必跨越异步调用持有配置锁。
struct DefaultName {
    name: String,
    next: OnceLock<Box<DefaultName>>,
}

/// Resolves and caches configured queue connections for one application.
pub struct QueueManager {
    pub(super) fakes: Arc<super::fake::Fakes>,
    config: Arc<dyn Repository>,
    defaults: OnceLock<Box<DefaultName>>,
    owner: Weak<Container>,
    registry: Arc<Queue>,
    bus_pipes: RwLock<Vec<Arc<dyn super::middleware::JobMiddleware>>>,
    bus_after_response: AtomicBool,
    connections: Mutex<HashMap<String, Arc<ConfiguredQueue>>>,
    definitions: RwLock<BTreeMap<String, (Value, crate::config::queue::ConnectionConfig)>>,
    resolving: AtomicBool,
    connectors: RwLock<HashMap<String, Arc<Connector>>>,
    batch_callbacks: RwLock<HashMap<String, BatchCallback>>,
    chain_callbacks: RwLock<HashMap<String, ChainCallback>>,
    pop_callbacks: RwLock<HashMap<String, JobPopCallback>>,
    redis_payload_metadata: RwLock<BTreeMap<&'static str, RedisPayloadMetadata>>,
    interruption_polling: AtomicBool,
    clear_prohibited: AtomicBool,
    failed_flush_prohibited: AtomicBool,
}

type Connector = dyn Fn(
        &Container,
        &str,
        &Value,
        Option<crate::config::queue::ConnectionConfig>,
    ) -> QueueResult<Arc<dyn Contract>>
    + Send
    + Sync;
type RedisPayloadMetadata = fn(&Payload) -> QueueResult<Value>;

struct ConfiguredQueue {
    queue: Arc<dyn Contract>,
    after_commit: bool,
    capture_context_on_dispatch: bool,
    synchronous: bool,
    default_queue: String,
    batch_backend: BatchBackend,
}

enum BatchBackend {
    Database(Connection),
    #[cfg(feature = "redis")]
    Redis(Arc<RedisQueue>),
    Failover(Arc<super::failover_queue::FailoverQueue>),
    Beanstalkd,
    #[cfg(feature = "sqs")]
    Sqs(Arc<super::sqs_queue::SqsQueue>),
    Unsupported,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum BlockFor {
    Seconds(u32),
    #[cfg(feature = "redis")]
    Exact(std::time::Duration),
}

#[derive(Deserialize)]
struct Settings {
    driver: String,
    host: Option<String>,
    port: Option<u16>,
    connection: Option<String>,
    connections: Option<Vec<String>>,
    table: Option<String>,
    queue: Option<String>,
    retry_after: Option<i64>,
    block_for: Option<BlockFor>,
    #[serde(default)]
    after_commit: bool,
}

impl QueueManager {
    pub(super) async fn run_deferred(
        &self,
        name: String,
        queue: String,
        payload: Payload,
    ) -> QueueResult<()> {
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        scope(owner, async {
            use crate::log::context::Context;
            let (repository, hooks) = match Context::repository()
                .and_then(|repository| Ok((repository, Context::hooks()?)))
            {
                Ok(context) => context,
                Err(error) => {
                    let _ = self.release_lifecycle_lock(&payload).await;
                    return Err(backend(error));
                }
            };
            repository
                .scope(
                    async {
                        repository.flush();
                        hooks.hydrate(&payload.context, &repository);
                        self.run_background(name, queue, payload).await
                    },
                    Default::default(),
                    Default::default(),
                )
                .await
        })
        .await
    }

    pub(super) async fn run_background(
        &self,
        name: String,
        queue: String,
        payload: Payload,
    ) -> QueueResult<()> {
        let result = SyncQueue {
            name,
            registry: self.registry.clone(),
        }
        .push(&payload, Some(&queue))
        .await
        .map(|_| ());
        result.and(self.release_lifecycle_lock(&payload).await)
    }

    pub(super) async fn release_lifecycle_lock(&self, payload: &Payload) -> QueueResult<()> {
        if payload.unique_lock.is_none() {
            return Ok(());
        }
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        super::unique_job::release(&owner, payload).await
    }

    pub(super) fn background_driver(&self) -> QueueResult<crate::concurrency::Driver> {
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        owner
            .make::<crate::concurrency::Manager>()?
            .driver(Some("process"))
            .map_err(backend)
    }
    pub(super) fn new(config: Arc<dyn Repository>, owner: Weak<Container>) -> Self {
        Self {
            fakes: Arc::default(),
            config,
            defaults: OnceLock::new(),
            registry: Arc::new(Queue::new(owner.clone())),
            bus_pipes: RwLock::default(),
            bus_after_response: AtomicBool::new(true),
            owner,
            connections: Mutex::default(),
            definitions: RwLock::default(),
            resolving: AtomicBool::new(false),
            connectors: RwLock::default(),
            batch_callbacks: RwLock::default(),
            chain_callbacks: RwLock::default(),
            pop_callbacks: RwLock::default(),
            redis_payload_metadata: RwLock::default(),
            interruption_polling: AtomicBool::new(true),
            clear_prohibited: AtomicBool::new(false),
            failed_flush_prohibited: AtomicBool::new(false),
        }
    }

    pub(super) async fn fire_isolated_job(
        &self,
        context: &mut super::JobContext<'_>,
        payload: &Payload,
    ) -> QueueResult<()> {
        self.registry.fire(context, payload).await
    }

    pub(super) async fn run_failed_handler(
        &self,
        context: &mut super::JobContext<'_>,
        payload: &Payload,
        error: &QueueError,
    ) -> QueueResult<()> {
        self.registry
            .run_failed_handler(context, payload, error)
            .await
    }

    pub fn register(&self, name: &str, handler: Arc<dyn JobHandler>) -> QueueResult<()> {
        self.registry.register(name, handler)
    }

    pub fn register_deduplicator(
        &self,
        name: &str,
        callback: super::Deduplicator,
    ) -> QueueResult<()> {
        self.registry.register_deduplicator(name, callback)
    }

    /// 注册 Redis 投递的扩展元数据生成器。相同键以最后一次注册为准。
    pub fn register_redis_payload_metadata(
        &self,
        key: &'static str,
        callback: RedisPayloadMetadata,
    ) {
        self.redis_payload_metadata
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, callback);
    }

    #[cfg(feature = "redis")]
    pub(super) async fn prepare_redis_payload<'a>(
        &self,
        payload: &'a Payload,
    ) -> QueueResult<Cow<'a, Payload>> {
        if payload.redis_metadata_prepared {
            let mut prepared = payload.clone();
            prepared.redis_metadata_prepared = false;
            return Ok(Cow::Owned(prepared));
        }
        let callbacks = self
            .redis_payload_metadata
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if callbacks.is_empty() {
            return Ok(Cow::Borrowed(payload));
        }
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        application_scope(owner, async move {
            let mut prepared = payload.clone();
            if prepared.subject_type.is_none()
                && prepared.job_type() == super::JobType::Job
                && let Some(handler) = self.registry.handler(payload.name())
            {
                prepared.subject_type = Some(handler.queue_subject_type().into());
            }
            let mut metadata = prepared.redis_metadata.clone().unwrap_or_default();
            let entries = Arc::make_mut(&mut metadata);
            for (key, callback) in callbacks {
                entries.insert(key.into(), callback(&prepared)?);
            }
            prepared.redis_metadata = Some(metadata);
            Ok(Cow::Owned(prepared))
        })
        .await
    }

    /// 检查当前应用是否已注册可执行该名称的队列处理器。
    pub fn has_handler(&self, name: &str) -> bool {
        self.registry.handler(name).is_some()
    }

    pub(crate) fn command_handler(&self, name: &str) -> Option<Arc<dyn JobHandler>> {
        self.registry.handler(name)
    }

    pub(crate) async fn dispatch_now(&self, payload: &Payload) -> QueueResult<()> {
        let handler = self
            .command_handler(payload.name())
            .ok_or_else(|| QueueError::UnknownJob(payload.name().into()))?;
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        let mut context = super::JobContext {
            connection: "sync".into(),
            queue: "sync".into(),
            attempts: 1,
            ..Default::default()
        };
        let pipes = self
            .bus_pipes
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        application_scope(owner.clone(), async {
            super::middleware::JobNext::new(handler.as_ref(), &pipes, &owner)
                .run(&mut context, payload)
                .await
        })
        .await
    }

    pub(crate) fn set_bus_pipes(&self, pipes: Vec<Arc<dyn super::middleware::JobMiddleware>>) {
        let old = std::mem::replace(
            &mut *self
                .bus_pipes
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            pipes,
        );
        drop(old);
    }

    pub(crate) fn set_bus_after_response(&self, enabled: bool) {
        self.bus_after_response.store(enabled, Ordering::Relaxed);
    }

    pub(crate) fn bus_after_response(&self) -> bool {
        self.bus_after_response.load(Ordering::Relaxed)
    }

    pub(crate) fn register_listeners(
        &self,
        registrations: Vec<(String, Arc<dyn JobHandler>)>,
    ) -> QueueResult<()> {
        self.registry.register_listeners(registrations)
    }

    /// Sets or removes a custom reservation callback for a worker name.
    pub fn pop_using(&self, worker: &str, callback: Option<JobPopCallback>) {
        let previous = {
            let mut callbacks = self
                .pop_callbacks
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match callback {
                Some(callback) => callbacks.insert(worker.into(), callback),
                None => callbacks.remove(worker),
            }
        };
        drop(previous);
    }

    pub(super) fn pop_callback(&self, worker: &str) -> Option<JobPopCallback> {
        self.pop_callbacks
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(worker)
            .cloned()
    }

    pub fn connection(&self, name: Option<&str>) -> QueueResult<Arc<dyn Contract>> {
        Ok(self.resolve(name)?.queue.clone())
    }

    /// 取得已完成初始化的驱动，可直接检查清空能力和具体类型。
    pub async fn connection_async(&self, name: Option<&str>) -> QueueResult<Arc<dyn Contract>> {
        let queue = self.connection(name)?;
        if let Some(pending) = queue.resolve_driver() {
            return pending.await;
        }
        Ok(queue)
    }

    #[must_use]
    pub fn default_connection(&self) -> &str {
        let Some(Value::String(name)) = self.config.get("queue.default") else {
            return "sync";
        };
        let mut slot = &self.defaults;
        loop {
            let entry = slot.get_or_init(|| {
                Box::new(DefaultName {
                    name: name.clone(),
                    next: OnceLock::new(),
                })
            });
            if entry.name == name {
                return &entry.name;
            }
            slot = &entry.next;
        }
    }

    #[cfg(feature = "opentelemetry")]
    pub(super) fn messaging_system(&self, connection: &str) -> Option<String> {
        let connections = self.config.get("queue.connections")?;
        let driver = connections.get(connection)?.get("driver")?.as_str()?;
        Some(
            match driver {
                "sqs" => "aws_sqs",
                other => other,
            }
            .to_owned(),
        )
    }

    pub(crate) fn validate_drivers(&self) -> Result<(), String> {
        let queue = self.config.get("queue");
        let Some(entries) = super::validation::validate_settings(queue.as_ref())? else {
            return Ok(());
        };
        let connectors = self
            .connectors
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for (name, config) in entries {
            let driver = config
                .get("driver")
                .and_then(Value::as_str)
                .filter(|driver| !driver.is_empty())
                .ok_or_else(|| format!("队列连接 `{name}` 未指定驱动"))?;
            if connectors.contains_key(&driver.to_ascii_lowercase()) {
                continue;
            }
            if driver == "database"
                && let Some(table) = config.get("table")
            {
                super::validation::connection_table(name, table.as_str())?;
            }
            if !matches!(
                driver,
                "sync"
                    | "null"
                    | "background"
                    | "deferred"
                    | "database"
                    | "redis"
                    | "sqs"
                    | "beanstalkd"
                    | "failover"
            ) && !(cfg!(feature = "sqs") && driver == "cloud")
            {
                return Err(format!("队列连接 `{name}` 使用了未注册的驱动 `{driver}`"));
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn connection_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .config
            .get("queue.connections")
            .and_then(|value| value.as_object().map(|map| map.keys().cloned().collect()))
            .unwrap_or_default();
        names.sort_unstable();
        names
    }

    pub async fn sizes(&self, connection: &str, queue: &str) -> QueueResult<Option<QueueSizes>> {
        let configured = self.resolve(Some(connection))?;
        let metrics = configured.queue.metrics(Some(queue)).await?;
        let (Some(pending), Some(delayed), Some(reserved)) =
            (metrics.pending, metrics.delayed, metrics.reserved)
        else {
            return Ok(None);
        };
        let oldest_pending = metrics
            .oldest_pending
            .map(|seconds| {
                let seconds = i64::try_from(seconds).map_err(|_| QueueError::InvalidPayload)?;
                crate::time::Timestamp::from_second(seconds).map_err(|_| QueueError::InvalidPayload)
            })
            .transpose()?;
        Ok(Some(QueueSizes {
            pending,
            delayed,
            reserved,
            oldest_pending,
            approximate: metrics.approximate,
        }))
    }

    pub(super) fn configure(&self, mut config: crate::config::queue::Queue) -> QueueResult<()> {
        let original = config.connections.clone();
        for connection in config.connections.values_mut() {
            if let crate::config::queue::ConnectionConfig::Custom(custom) = connection {
                custom.settings = None;
            }
        }
        let raw = config.into_value().map_err(backend)?;
        let definitions = original
            .into_iter()
            .map(|(name, connection)| {
                let snapshot = raw["connections"][&name].clone();
                (name, (snapshot, connection))
            })
            .collect();
        let mut registered = self
            .definitions
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.resolving.load(Ordering::Acquire) {
            return Err(QueueError::InvalidConfiguration);
        }
        self.config.set("queue", raw).map_err(backend)?;
        *registered = definitions;
        Ok(())
    }

    /// Registers a driver factory for connections which have not been resolved.
    /// Concurrent first lookups can build candidates, but only one is cached.
    pub fn extend(
        &self,
        driver: impl Into<String>,
        connector: impl Fn(&Container, &str, &Value) -> QueueResult<Arc<dyn Contract>>
        + Send
        + Sync
        + 'static,
    ) {
        self.register_connector(
            driver.into(),
            Arc::new(move |app, name, raw, _| connector(app, name, raw)),
        );
    }

    fn register_connector(&self, driver: String, connector: Arc<Connector>) {
        let previous = self
            .connectors
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(driver.to_ascii_lowercase(), connector);
        drop(previous);
    }

    /// 通过命名连接定义读取独立的驱动设置。
    pub fn extend_typed(
        &self,
        driver: impl Into<String>,
        connector: impl Fn(&Container, super::ConnectionDefinition) -> QueueResult<Arc<dyn Contract>>
        + Send
        + Sync
        + 'static,
    ) {
        self.register_connector(
            driver.into(),
            Arc::new(move |app, name, raw, registered| {
                connector(
                    app,
                    super::ConnectionDefinition::new(name, raw, registered)?,
                )
            }),
        );
    }

    pub(crate) fn default_is_synchronous(&self) -> QueueResult<bool> {
        self.connection_is_synchronous(None)
    }

    /// 检查连接是否使用内联或仅限当前进程生命周期的驱动。
    pub fn connection_is_synchronous(&self, name: Option<&str>) -> QueueResult<bool> {
        Ok(self.resolve(name)?.synchronous)
    }

    /// 判断具名连接是否直接交付给 Worker。内建 failover 可能转入仅进程内的连接。
    pub fn connection_is_direct_worker_queue(&self, name: &str) -> QueueResult<bool> {
        let connection = self.resolve(Some(name))?;
        Ok(!connection.synchronous
            && !matches!(&connection.batch_backend, BatchBackend::Failover(_)))
    }

    /// 补派前检查连接及队列名。内建 Redis 额外只读探测目标队列，不能据此推断后续写入成功。
    pub async fn probe_recovery_queue(&self, name: &str, queue: &str) -> QueueResult<()> {
        let configured = self.resolve(Some(name))?;
        configured.queue_name(Some(queue))?;
        #[cfg(feature = "redis")]
        if matches!(configured.batch_backend, BatchBackend::Redis(_)) {
            configured.queue.size(Some(queue)).await?;
        }
        Ok(())
    }

    pub(super) fn debounce_store(&self) -> QueueResult<Arc<crate::cache::Repository>> {
        let store = match self.config.get("queue.debounce_store") {
            None | Some(Value::Null) => None,
            Some(Value::String(name)) if !name.trim().is_empty() => Some(name),
            _ => return Err(QueueError::InvalidConfiguration),
        };
        crate::cache::Cache::store(store.as_deref()).map_err(backend)
    }

    pub(super) fn debounce_fail_closed(&self) -> QueueResult<bool> {
        match self.config.get("queue.debounce_fail_closed") {
            None => Ok(false),
            Some(Value::Bool(enabled)) => Ok(enabled),
            _ => Err(QueueError::InvalidConfiguration),
        }
    }

    pub fn without_interruption_polling(&self) {
        self.interruption_polling.store(false, Ordering::Relaxed);
    }

    /// 写入框架 Worker 读取的优雅重启通知。
    pub async fn restart_workers(&self) -> QueueResult<()> {
        self.worker_control()?.restart().await
    }

    /// Pauses one queue until it is resumed.
    pub async fn pause(&self, connection: &str, queue: &str) -> QueueResult<()> {
        self.set_queue_pause(connection, queue, None).await
    }

    /// Pauses one queue until the supplied cache deadline or duration expires.
    pub async fn pause_for(&self, connection: &str, queue: &str, ttl: Ttl) -> QueueResult<()> {
        self.set_queue_pause(connection, queue, Some(ttl)).await
    }

    async fn set_queue_pause(
        &self,
        connection: &str,
        queue: &str,
        ttl: Option<Ttl>,
    ) -> QueueResult<()> {
        self.worker_control()?
            .pause(Some((connection, queue)), ttl)
            .await?;
        self.emit_control_event(QueuePaused {
            connection: connection.into(),
            queue: queue.into(),
            ttl,
        })
        .await
    }

    /// Pauses all queues on all connections in this application's cache.
    pub async fn pause_all(&self) -> QueueResult<()> {
        self.worker_control()?.pause(None, None).await?;
        self.emit_control_event(QueuesPaused {}).await
    }

    /// Clears an individual queue's pause.
    pub async fn resume(&self, connection: &str, queue: &str) -> QueueResult<()> {
        self.worker_control()?
            .resume(Some((connection, queue)))
            .await?;
        self.emit_control_event(QueueResumed {
            connection: connection.into(),
            queue: queue.into(),
        })
        .await
    }

    /// Clears the global pause while preserving individual pauses.
    pub async fn resume_all(&self) -> QueueResult<()> {
        self.worker_control()?.resume(None).await?;
        self.emit_control_event(QueuesResumed {}).await
    }

    /// Checks both the global and individual pause state.
    pub async fn is_paused(&self, connection: &str, queue: &str) -> QueueResult<bool> {
        let control = self.worker_control()?;
        Ok(control.all_paused().await? || control.queue_paused(connection, queue).await?)
    }

    /// 分别读取全局与指定队列的暂停标记，便于管理界面说明恢复操作的实际范围。
    pub async fn pause_flags(&self, connection: &str, queue: &str) -> QueueResult<(bool, bool)> {
        let control = self.worker_control()?;
        Ok((
            control.all_paused().await?,
            control.queue_paused(connection, queue).await?,
        ))
    }

    /// Returns the paused queues in the requested order.
    pub async fn get_paused_queues<'a>(
        &self,
        connection: &str,
        queues: &[&'a str],
    ) -> QueueResult<Vec<&'a str>> {
        self.worker_control()?
            .paused_queues(connection, queues)
            .await
    }

    pub(super) fn worker_dispatcher(&self) -> QueueResult<(Arc<Container>, Arc<Dispatcher>)> {
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        let dispatcher = owner.make::<Dispatcher>()?;
        Ok((owner, dispatcher))
    }

    pub(super) async fn emit_control_event(&self, event: impl Event) -> QueueResult<()> {
        let (owner, dispatcher) = self.worker_dispatcher()?;
        application_scope(owner, async {
            dispatcher
                .dispatch(Arc::new(event), &mut EventContext::new())
                .await
        })
        .await
        .map_err(backend)?;
        Ok(())
    }

    pub(super) fn observes_worker_event(&self, name: &str) -> QueueResult<bool> {
        let (_, dispatcher) = self.worker_dispatcher()?;
        Ok(dispatcher.observes(name))
    }

    pub(super) async fn observe_queued(
        &self,
        connection: &str,
        queue: &str,
        id: &str,
        payload: Cow<'_, Payload>,
    ) {
        match self.observes_worker_event(JobQueued::NAME) {
            Ok(true) => {
                self.observe_confirmed_event(JobQueued {
                    connection_name: connection.into(),
                    queue: queue.into(),
                    id: id.into(),
                    job: payload.into_owned(),
                })
                .await;
            }
            Ok(false) => {}
            Err(error) => self.report_confirmed_event_error(&error).await,
        }
    }

    pub(super) async fn observe_confirmed_event(&self, event: impl Event) {
        // 驱动已完成写入，不能因监听器报错触发重试或故障转移。
        if let Err(error) = self.emit_control_event(event).await {
            self.report_confirmed_event_error(&error).await;
        }
    }

    pub(super) async fn report_confirmed_event_error(&self, error: &QueueError) {
        if let Some(owner) = self.owner.upgrade() {
            application_scope(owner, async {
                let _ =
                    crate::support::facades::Log::warning(&error.to_string(), &Default::default());
            })
            .await;
        }
    }

    pub(super) fn job_popped_event(
        &self,
        connection: &str,
        job: &dyn Job,
    ) -> QueueResult<Option<super::events::JobPopped>> {
        use super::events::{JobPopped, JobSnapshot};
        let (_, dispatcher) = self.worker_dispatcher()?;
        Ok(dispatcher.observes(JobPopped::NAME).then(|| JobPopped {
            connection_name: connection.into(),
            job: JobSnapshot::from_job(job),
        }))
    }

    pub(super) async fn allows_polling(&self, event: super::events::Looping) -> QueueResult<bool> {
        let (owner, dispatcher) = self.worker_dispatcher()?;
        let response = application_scope(owner, async {
            dispatcher
                .until(Arc::new(event), &mut EventContext::new())
                .await
        })
        .await
        .map_err(backend)?;
        Ok(
            !matches!(response, Some(ListenerResponse::Value(value)) if value.downcast_ref::<bool>() == Some(&false)),
        )
    }

    pub(super) fn polls_interruptions(&self) -> bool {
        self.interruption_polling.load(Ordering::Relaxed)
    }

    pub(super) fn set_clear_prohibited(&self, prohibited: bool) {
        self.clear_prohibited.store(prohibited, Ordering::Relaxed);
    }

    pub(super) fn set_failed_flush_prohibited(&self, prohibited: bool) {
        self.failed_flush_prohibited
            .store(prohibited, Ordering::Relaxed)
    }
    pub(super) fn failed_flush_prohibited(&self) -> bool {
        self.failed_flush_prohibited.load(Ordering::Relaxed)
    }
    pub fn clear_prohibited(&self) -> bool {
        self.clear_prohibited.load(Ordering::Relaxed)
    }

    pub(super) fn worker_control(&self) -> QueueResult<WorkerControl> {
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        let cache = owner.make::<CacheManager>()?;
        Ok(WorkerControl::new(cache.store(None).map_err(backend)?))
    }

    pub(super) fn control_target(&self, argument: &str) -> QueueResult<(String, String)> {
        let (connection, queue) = argument
            .split_once(':')
            .map_or((None, argument), |(connection, queue)| {
                (Some(connection), queue)
            });
        let queue = if queue.is_empty() { "default" } else { queue };
        let configured = self.resolve(connection)?;
        configured.queue_name(Some(queue))?;
        Ok((configured.queue.get_connection_name(), queue.into()))
    }

    pub fn route_chain_step(&self, options: &DispatchOptions) -> QueueResult<(String, String)> {
        self.route_delivery(options.connection.as_deref(), options.queue.as_deref())
    }

    pub(super) fn route_delivery(
        &self,
        connection: Option<&str>,
        queue: Option<&str>,
    ) -> QueueResult<(String, String)> {
        let configured = self.resolve(connection)?;
        Ok((
            configured.queue.get_connection_name(),
            configured.queue_name(queue)?.to_owned(),
        ))
    }

    pub(super) async fn send_bulk(&self, jobs: Vec<(String, String, Payload)>) -> QueueResult<()> {
        let mut jobs = jobs.into_iter().peekable();
        while let Some((connection, queue, job)) = jobs.next() {
            let configured = self.resolve(Some(&connection))?;
            let options = DispatchOptions {
                connection: Some(connection),
                queue: Some(queue.clone()),
                after_commit: Some(false),
                ..Default::default()
            };
            let mut group = Vec::new();
            let mut current = Some(job);
            while let Some(payload) = current {
                let single = configured.synchronous
                    || payload.debounce_id.is_some()
                    || self
                        .registry
                        .handler(payload.name())
                        .and_then(|handler| handler.unique_job(&payload))
                        .is_some();
                if single {
                    self.flush_bulk(&configured, &queue, &options, &mut group)
                        .await?;
                    super::debounce::dispatch(payload, options.clone()).await?;
                } else if !self.record_fake(&payload, &options)? {
                    group.push(payload);
                }
                current = jobs
                    .next_if(|(name, destination, _)| {
                        Some(name) == options.connection.as_ref() && destination == &queue
                    })
                    .map(|(_, _, job)| job);
            }
            self.flush_bulk(&configured, &queue, &options, &mut group)
                .await?;
        }
        Ok(())
    }

    async fn flush_bulk(
        &self,
        configured: &ConfiguredQueue,
        queue: &str,
        options: &DispatchOptions,
        group: &mut Vec<Payload>,
    ) -> QueueResult<()> {
        if group.is_empty() {
            return Ok(());
        }
        use crate::foundation::observability::{self, Operation, Outcome};
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        for job in group.iter_mut() {
            if configured.capture_context_on_dispatch {
                self.capture_context(job)?;
            }
            observability::begin(
                &owner,
                Operation::JobCreate {
                    destination: queue,
                    trace: &mut job.trace_context,
                },
            )
            .run(std::future::ready(()), |()| Outcome::JobDispatch {
                failed: false,
            })
            .await;
            *job = job.for_dispatch().into_owned();
            emit_queueing(&owner, configured.queue.as_ref(), job, options).await?;
        }
        match &configured.batch_backend {
            #[cfg(feature = "sqs")]
            BatchBackend::Sqs(sqs) => sqs.send_batch(queue, group).await?,
            _ => configured.queue.bulk(queue, group).await?,
        }
        group.clear();
        Ok(())
    }

    pub async fn dispatch(
        &self,
        payload: Payload,
        options: DispatchOptions,
        transaction: Option<&mut Transaction>,
    ) -> QueueResult<DispatchResult> {
        // 同步任务可再次派发事件或工作流，避免每层调用都内嵌完整派发状态。
        Box::pin(self.dispatch_inner(payload, options, transaction, false)).await
    }

    pub(super) fn outbox_connection(&self, source: &str) -> QueueResult<Connection> {
        match &self.resolve(Some(source))?.batch_backend {
            BatchBackend::Database(connection) => Ok(connection.clone()),
            _ => Err(QueueError::InvalidConfiguration),
        }
    }

    /// 仅允许当前事务所属的数据库队列连接，拒绝事务外派发及提交后回调。
    pub async fn dispatch_in_database_transaction(
        &self,
        payload: Payload,
        mut options: DispatchOptions,
        transaction: &mut Transaction,
    ) -> QueueResult<DispatchResult> {
        options.after_commit = Some(false);
        self.dispatch_inner(payload, options, Some(transaction), true)
            .await
    }

    async fn dispatch_inner(
        &self,
        mut payload: Payload,
        mut options: DispatchOptions,
        mut transaction: Option<&mut Transaction>,
        require_database_transaction: bool,
    ) -> QueueResult<DispatchResult> {
        options.after_commit = options.after_commit.or(payload.dispatch_after_commit());
        let configured = self.resolve(options.connection.as_deref())?;
        if require_database_transaction
            && !matches!(
                (&configured.batch_backend, transaction.as_deref()),
                (BatchBackend::Database(connection), Some(tx))
                    if tx.transaction_level() != 0 && tx.belongs_to(connection)
            )
        {
            return Err(QueueError::InvalidConfiguration);
        }
        if let BatchBackend::Failover(failover) = &configured.batch_backend
            && let Some(transaction) = transaction.as_deref_mut()
            && transaction.transaction_level() != 0
        {
            // 由实际候选连接处理事务提交登记。登记成功后的写入错误交回事务。
            let mut options = options;
            if configured.after_commit {
                options.after_commit.get_or_insert(true);
            }
            return failover
                .dispatch_in_transaction(&payload, &options, transaction)
                .await;
        }
        if configured.capture_context_on_dispatch {
            self.capture_context(&mut payload)?;
        }
        let queue = configured.queue.clone();
        payload.unique_lock = None;
        let unique = if payload.batch_id.is_none() && payload.chained_batch.is_none() {
            self.registry
                .handler(payload.name())
                .and_then(|handler| handler.unique_job(&payload))
        } else {
            None
        };
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        use crate::foundation::observability::{self, Operation, Outcome};
        let destination = options
            .queue
            .as_deref()
            .unwrap_or_else(|| queue.default_queue());
        let observation = observability::begin(
            &owner,
            Operation::JobDispatch {
                destination,
                trace: &mut payload.trace_context,
            },
        );
        observation
            .run(
                async {
                    let selected = options.queue.as_deref();
                    let transaction =
                        transaction.filter(|transaction| transaction.transaction_level() != 0);
                    if let Some(transaction) = transaction {
                        if unique.is_some() && options.after_commit == Some(false) {
                            return Err(QueueError::InvalidConfiguration);
                        }
                        if unique.is_some()
                            || options.after_commit.unwrap_or(configured.after_commit)
                        {
                            // Redis 延迟投递在登记提交回调前准备观测元数据。
                            #[cfg(feature = "redis")]
                            if options.delay.is_some()
                                && matches!(&configured.batch_backend, BatchBackend::Redis(_))
                                && configured.queue_name(selected).is_ok()
                                && let Cow::Owned(prepared) =
                                    self.prepare_redis_payload(&payload).await?
                            {
                                payload = prepared;
                                payload.redis_metadata_prepared = true;
                            }
                            transaction
                                .after_commit_boxed(move || {
                                    Box::pin(async move {
                                        dispatch_unique(&*queue, payload, &options, owner, unique)
                                            .await
                                            .map(|_| ())
                                            .map_err(|source| DatabaseError::AfterCommit {
                                                source: Box::new(source),
                                            })
                                    })
                                })
                                .map_err(backend)?;
                            return Ok(DispatchResult::Deferred);
                        }
                        let dispatched = payload.for_dispatch();
                        let payload = dispatched.as_ref();
                        emit_queueing(&owner, &*queue, payload, &options).await?;
                        return queue
                            .push_in_transaction(payload, selected, options.delay, transaction)
                            .await
                            .map(dispatch_result);
                    }
                    dispatch_unique(&*queue, payload, &options, owner, unique).await
                },
                |result| Outcome::JobDispatch {
                    failed: result.is_err(),
                },
            )
            .await
    }

    /// 与 Artisan 共用失败存储的流式选择和批次归属校验。返回读取条数，
    /// 仅在实际认领并投递后回调；部分驱动的一个标识会对应多个失败作业。
    pub async fn retry_selection(
        &self,
        failures: &dyn FailedJobProviderInterface,
        id: &str,
        batch: Option<&str>,
        mut accepts: impl FnMut(&FailedJob) -> QueueResult<bool>,
        mut queued: impl FnMut(&str),
    ) -> QueueResult<Option<usize>> {
        use futures_util::StreamExt as _;
        let Some(mut jobs) = failures.find_for_retry(id).await? else {
            return Ok(None);
        };
        let mut count = 0;
        while let Some(entry) = jobs.next().await {
            let (key, job) = entry?;
            count += 1;
            if batch.is_none_or(|id| job.payload.batch_id() == Some(id))
                && accepts(&job)?
                && self.retry_failed(failures, &key, &job).await?
            {
                queued(&key);
            }
        }
        Ok(Some(count))
    }

    /// Retries a failure through the configured transport and reports whether it was claimed.
    pub async fn retry_failed(
        &self,
        failures: &dyn FailedJobProviderInterface,
        key: &str,
        job: &FailedJob,
    ) -> QueueResult<bool> {
        self.retry_failed_result(failures, key, job, None)
            .await
            .map(|(claimed, _)| claimed)
    }
    /// Returns the newly assigned job ID after a successful retry claim.
    pub async fn retry_failed_with_id(
        &self,
        failures: &dyn FailedJobProviderInterface,
        key: &str,
        job: &FailedJob,
    ) -> QueueResult<Option<String>> {
        self.retry_failed_result(failures, key, job, None)
            .await
            .map(|(_, id)| id)
    }

    /// 按扩展计算的截止时间重新投递，并记录原失败投递的标识。
    pub async fn retry_failed_with_reference(
        &self,
        failures: &dyn FailedJobProviderInterface,
        key: &str,
        job: &FailedJob,
        retry_of: &str,
        retry_until: Option<std::time::SystemTime>,
    ) -> QueueResult<Option<String>> {
        self.retry_failed_result(failures, key, job, Some((retry_of, retry_until)))
            .await
            .map(|(_, id)| id)
    }

    async fn retry_failed_result(
        &self,
        failures: &dyn FailedJobProviderInterface,
        key: &str,
        job: &FailedJob,
        reference: Option<(&str, Option<std::time::SystemTime>)>,
    ) -> QueueResult<(bool, Option<String>)> {
        if self.observes_worker_event(JobRetryRequested::NAME)? {
            self.emit_control_event(JobRetryRequested { job: job.clone() })
                .await?;
        }
        let configured = self.resolve(Some(&job.connection))?;
        let mut payload = job.payload.clone();
        let retry_of = if let Some((id, retry_until)) = reference {
            payload.options.retry_until = retry_until;
            Some(id)
        } else {
            self.registry.refresh_retry_deadline(&mut payload).await?;
            None
        };
        let payload = payload.renewed(retry_of)?;
        let payload = payload.for_dispatch().into_owned();
        let claim = if key == job.id {
            Cow::Borrowed(job)
        } else {
            Cow::Owned(FailedJob {
                id: key.to_owned(),
                ..job.clone()
            })
        };
        let queue = Some(job.queue.as_str());
        if let BatchBackend::Database(connection) = &configured.batch_backend {
            let mut transaction = connection.begin_transaction().await.map_err(backend)?;
            match failures
                .forget_retry_in_transaction(&claim, &mut transaction)
                .await?
            {
                Some(claimed) => {
                    let id = if claimed {
                        configured
                            .queue
                            .push_in_transaction(&payload, queue, None, &mut transaction)
                            .await?
                    } else {
                        None
                    };
                    transaction.commit().await.map_err(backend)?;
                    return Ok((claimed, id));
                }
                None => transaction.roll_back(None).await.map_err(backend)?,
            }
        }
        // 外部队列不能参与失败表事务。先条件删除以串行化竞争者，收到入队确认后才提交。
        let external = match &configured.batch_backend {
            #[cfg(feature = "redis")]
            BatchBackend::Redis(_) => true,
            #[cfg(feature = "sqs")]
            BatchBackend::Sqs(_) => true,
            BatchBackend::Beanstalkd => true,
            BatchBackend::Database(_) | BatchBackend::Failover(_) | BatchBackend::Unsupported => {
                false
            }
        };
        if external && let Some(mut tx) = failures.begin_retry(&claim).await? {
            let claimed = failures
                .forget_retry_in_transaction(&claim, &mut tx)
                .await?
                .ok_or(QueueError::InvalidConfiguration)?;
            if !claimed {
                tx.roll_back(None).await.map_err(backend)?;
                return Ok((false, None));
            }
            let id = match configured.queue.push(&payload, queue).await {
                Ok(id) => id,
                Err(error) => {
                    tx.roll_back(None).await.map_err(backend)?;
                    return Err(error);
                }
            };
            tx.commit().await.map_err(backend)?;
            return Ok((true, id));
        }
        let id = configured.queue.push(&payload, queue).await?;
        failures.forget_retry(&claim).await?;
        Ok((true, id))
    }

    fn capture_context(&self, payload: &mut Payload) -> QueueResult<()> {
        self.context_snapshot()?(payload);
        Ok(())
    }

    pub(super) fn context_snapshot(&self) -> QueueResult<impl FnOnce(&mut Payload) + Send + use<>> {
        use crate::log::context::Context;
        let source = if let Some((owner, active)) = self
            .owner
            .upgrade()
            .zip(crate::support::facades::current_container())
            && Arc::ptr_eq(&owner, &active)
            && let Ok(context) = Context::repository()
        {
            Some((context, Context::hooks().map_err(backend)?))
        } else {
            None
        };
        Ok(move |payload: &mut Payload| {
            if let Some((context, hooks)) = source {
                payload.context = hooks.dehydrate(&context);
            }
        })
    }

    pub fn batch_repository(&self) -> QueueResult<DatabaseBatchRepository> {
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        let manager = owner.make::<DatabaseManager>()?;
        let name = self.config.get("queue.batching.database");
        let connection = manager
            .connection(name.as_ref().and_then(serde_json::Value::as_str))
            .map_err(backend)?;
        let table = self
            .config
            .get("queue.batching.table")
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| "job_batches".into());
        let jobs_table = self
            .config
            .get("queue.batching.jobs_table")
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| "job_batch_jobs".into());
        DatabaseBatchRepository::new(connection, table)?.with_jobs_table(jobs_table)
    }

    pub(crate) fn register_chain_callback(
        &self,
        name: String,
        callback: ChainCallback,
    ) -> QueueResult<()> {
        use std::collections::hash_map::Entry;
        if name.trim().is_empty() {
            return Err(QueueError::InvalidConfiguration);
        }
        let mut callbacks = self
            .chain_callbacks
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Entry::Vacant(entry) = callbacks.entry(name) else {
            return Err(QueueError::InvalidConfiguration);
        };
        entry.insert(callback);
        Ok(())
    }

    pub(crate) fn chain_callback(&self, name: &str) -> QueueResult<ChainCallback> {
        self.chain_callbacks
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(name)
            .copied()
            .ok_or_else(|| QueueError::UnknownChainCallback(name.into()))
    }

    pub(super) async fn run_chain_catches(&self, job: &Payload, cause: &QueueError) {
        self.run_chain_callbacks(job, cause, job.chain_catches())
            .await;
    }

    pub(super) async fn run_chain_callbacks(
        &self,
        job: &Payload,
        cause: &QueueError,
        names: &[super::ChainCatchEntry],
    ) {
        self.run_chain_callbacks_with_timeout(job, cause, names, None)
            .await;
    }

    pub(super) async fn run_chain_callbacks_with_timeout(
        &self,
        job: &Payload,
        cause: &QueueError,
        names: &[super::ChainCatchEntry],
        timeout: Option<std::time::Duration>,
    ) {
        for name in names {
            let (name, result) = match name {
                super::ChainCatchEntry::Named(name) => {
                    let result = match self.chain_callback(name) {
                        Ok(callback) => callback(job, cause).await,
                        Err(error) => Err(error),
                    };
                    (name.as_str(), result)
                }
                super::ChainCatchEntry::Typed(callback) => {
                    let error = super::typed_job::failure_error(cause, timeout);
                    let result = callback
                        .run(super::Point::Catch(None, &error))
                        .await
                        .map_err(|error| QueueError::Execution {
                            source: Arc::from(Box::<dyn std::error::Error + Send + Sync>::from(
                                error,
                            )),
                        });
                    (callback.name(), result)
                }
            };
            if let Err(error) = result {
                let context = serde_json::Map::from_iter([
                    ("job_uuid".into(), job.uuid().into()),
                    ("callback".into(), name.into()),
                    ("error".into(), error.to_string().into()),
                ]);
                let _ = crate::log::Log::error("Chain callback failed", &context);
            }
        }
    }

    pub(crate) fn register_batch_callback(
        &self,
        name: String,
        callback: BatchCallback,
    ) -> QueueResult<()> {
        use std::collections::hash_map::Entry;
        if name.trim().is_empty() {
            return Err(QueueError::InvalidConfiguration);
        }
        let mut registry = self
            .batch_callbacks
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match registry.entry(name) {
            Entry::Vacant(entry) => {
                entry.insert(callback);
                Ok(())
            }
            Entry::Occupied(_) => Err(QueueError::InvalidConfiguration),
        }
    }

    fn batch_callback(&self, name: &str) -> QueueResult<BatchCallback> {
        self.batch_callbacks
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(name)
            .copied()
            .ok_or_else(|| QueueError::UnknownBatchCallback(name.into()))
    }

    pub(crate) async fn run_batch_callbacks(
        &self,
        batch: &Batch,
        phases: &[BatchPhase],
        failure: Option<&str>,
        cause: Option<&QueueError>,
    ) {
        for phase in phases {
            for entry in phase.entries(batch) {
                self.run_batch_callback(batch, *phase, entry, failure, cause)
                    .await;
            }
        }
    }

    pub(super) async fn run_batch_callback(
        &self,
        batch: &Batch,
        phase: BatchPhase,
        entry: &serde_json::Value,
        failure: Option<&str>,
        cause: Option<&QueueError>,
    ) {
        let (name, result) = if let Some(name) = entry.as_str() {
            let result = match self.batch_callback(name) {
                Ok(callback) => callback(batch, failure.filter(|_| phase.takes_failure())).await,
                Err(error) => Err(error),
            };
            (name.to_owned(), result)
        } else if let Ok(callback) = serde_json::from_value::<super::EncodedCallback>(entry.clone())
        {
            let error = cause
                .map(super::typed_job::job_error)
                .or_else(|| failure.map(crate::fail));
            let point = match phase {
                BatchPhase::Then => Some(super::Point::Then(batch)),
                BatchPhase::Catch => error
                    .as_ref()
                    .map(|error| super::Point::Catch(Some(batch), error)),
                BatchPhase::Finally => Some(super::Point::Finally(batch)),
                _ => None,
            };
            let result = match point {
                Some(point) => callback
                    .run(point)
                    .await
                    .map_err(|error| QueueError::Execution {
                        source: Arc::from(Box::<dyn std::error::Error + Send + Sync>::from(error)),
                    }),
                None => Err(QueueError::InvalidPayload),
            };
            (callback.name().to_owned(), result)
        } else {
            (phase.key().to_owned(), Err(QueueError::InvalidPayload))
        };
        if let Err(error) = result {
            let context = serde_json::Map::from_iter([
                ("batch_id".into(), batch.id.as_str().into()),
                ("phase".into(), phase.key().into()),
                ("callback".into(), name.into()),
                ("error".into(), error.to_string().into()),
            ]);
            let _ = crate::log::Log::error("Batch callback failed", &context);
        }
    }

    pub(crate) fn validate_chain_routes<'a>(
        &self,
        jobs: impl IntoIterator<Item = &'a Payload>,
        options: &DispatchOptions,
    ) -> QueueResult<()> {
        for job in jobs {
            if let Some(batch) = job
                .chained_batch
                .as_ref()
                .filter(|batch| batch.id.is_some())
            {
                self.resolve_batch_destination(
                    &batch.options(options.connection.as_deref(), options.queue.as_deref()),
                )?;
                continue;
            }
            let destination = job.first_chain_options(DispatchOptions {
                connection: options.connection.clone(),
                queue: options.queue.clone(),
                ..Default::default()
            });
            let configured = self.resolve(destination.connection.as_deref())?;
            configured.queue_name(destination.queue.as_deref())?;
        }
        Ok(())
    }

    pub(crate) fn validate_chained_batches<'a>(
        &self,
        jobs: impl IntoIterator<Item = &'a Payload>,
        options: &DispatchOptions,
    ) -> QueueResult<()> {
        let mut batches = jobs
            .into_iter()
            .filter_map(|job| job.chained_batch.as_deref())
            .peekable();
        if batches.peek().is_none() {
            return Ok(());
        }
        let mut outer = serde_json::Map::new();
        if let Some(connection) = &options.connection {
            outer.insert("connection".into(), connection.as_str().into());
        }
        if let Some(queue) = &options.queue {
            outer.insert("queue".into(), queue.as_str().into());
        }
        let destination = self.resolve_batch_destination(&outer)?;
        let queue = queue_name(options.queue.as_deref(), "default")?;
        for batch in batches {
            if batch.pending.jobs.is_empty() {
                return Err(QueueError::InvalidPayload);
            }
            self.resolve_batch_destination(
                &batch.options(Some(&destination.queue.get_connection_name()), Some(queue)),
            )?;
        }
        Ok(())
    }

    pub(super) async fn execute_chained_batch(
        &self,
        payload: &Payload,
        connection: &str,
        queue: &str,
    ) -> QueueResult<()> {
        let spec = payload
            .chained_batch
            .as_deref()
            .ok_or(QueueError::InvalidPayload)?;
        let mut pending = spec.pending.clone();
        if let Some(id) = spec.id {
            let route = payload.chain_route.as_deref();
            crate::bus::ChainedBatch::inherit_routing(
                &mut pending.options,
                route.and_then(|route| route.connection.as_deref()),
                route.and_then(|route| route.queue.as_deref()),
            );
            if self.record_fake_batch(id, &pending)?.is_some() {
                return Ok(());
            }
        } else {
            crate::bus::ChainedBatch::inherit_routing(
                &mut pending.options,
                Some(connection),
                Some(queue),
            );
        }
        let next = payload.next_chain_job();
        let continuation = BatchContinuation {
            connection: connection.to_owned(),
            queue: queue.to_owned(),
            next,
            catches: payload.chain_catches().to_vec(),
            parent: payload.batch_id().map(|_| Box::new(payload.clone())),
            failure: None,
            failure_timeout: None,
        };
        self.dispatch_batch_definition(
            pending.name,
            pending.options,
            pending.jobs,
            Some(&continuation),
            spec.id,
        )
        .await?;
        Ok(())
    }

    pub(crate) async fn dispatch_batch(
        &self,
        name: String,
        options: serde_json::Map<String, serde_json::Value>,
        jobs: Vec<BatchJob>,
    ) -> QueueResult<Batch> {
        self.dispatch_batch_definition(name, options, jobs, None, None)
            .await
    }

    pub(crate) async fn dispatch_typed_batch(
        &self,
        id: super::BatchId,
        spec: crate::bus::PendingBatch,
    ) -> QueueResult<Batch> {
        if let Some(batch) = self.record_fake_batch(id, &spec)? {
            return Ok(batch);
        }
        self.dispatch_batch_definition(spec.name, spec.options, spec.jobs, None, Some(id))
            .await
    }

    async fn dispatch_batch_definition(
        &self,
        name: String,
        options: serde_json::Map<String, serde_json::Value>,
        mut jobs: Vec<BatchJob>,
        continuation: Option<&BatchContinuation>,
        id: Option<super::BatchId>,
    ) -> QueueResult<Batch> {
        let count = prepare_batch_jobs(&mut jobs, false)?;
        let repository = self.batch_repository()?;
        if let Some(id) = id
            && let Some(existing) = repository.find(&id.to_string()).await?
        {
            return Ok(existing);
        }
        let configured = self.resolve_batch_destination(&options)?;
        let mut batch = new_batch(name, options, 0)?;
        if let Some(id) = id {
            batch.id = id.to_string();
            batch.options.insert("member_tracking".into(), true.into());
        }
        for phase in BatchPhase::ALL {
            for entry in phase.entries(&batch) {
                if let Some(callback) = entry.as_str() {
                    self.batch_callback(callback)?;
                } else {
                    serde_json::from_value::<super::EncodedCallback>(entry.clone())
                        .map_err(backend)?;
                }
            }
        }
        self.run_batch_callbacks(&batch, &[BatchPhase::Before], None, None)
            .await;
        batch.total_jobs = u64::from(count);
        batch.pending_jobs = u64::from(count);
        if count == 0 && id.is_some() {
            batch.finished_at = Some(batch.created_at);
        }

        if let Some(continuation) = continuation {
            batch.options.insert(
                BatchContinuation::OPTION.into(),
                serde_json::to_value(continuation).map_err(|_| QueueError::InvalidPayload)?,
            );
        }
        let mut transaction = repository.begin().await?;
        repository
            .store_in_transaction(&mut transaction, &batch)
            .await?;
        if batch.tracks_members() {
            let members: Vec<String> = jobs
                .iter_mut()
                .flat_map(BatchJob::members)
                .map(|job| job.uuid().to_owned())
                .collect();
            repository
                .insert_members(&mut transaction, &batch.id, &members)
                .await
                .map_err(backend)?;
        }
        self.enqueue_batch_jobs(&repository, &mut transaction, &configured, &batch, jobs)
            .await?;
        transaction.commit().await.map_err(backend)?;
        crate::bus::events::emit(crate::bus::events::BatchDispatched {
            batch: batch.clone(),
        })
        .await;
        if count == 0 && id.is_some() {
            self.run_batch_callbacks(&batch, &[BatchPhase::Then, BatchPhase::Finally], None, None)
                .await;
            if let Some(continuation) = continuation {
                let _ =
                    Box::pin(self.dispatch_batch_continuation(continuation.clone(), false, None))
                        .await;
            }
        }
        Ok(batch)
    }

    pub(crate) async fn append_batch(
        &self,
        id: &str,
        mut jobs: Vec<BatchJob>,
    ) -> QueueResult<Option<Batch>> {
        let count = prepare_batch_jobs(&mut jobs, true)?;
        let repository = self.batch_repository()?;
        let mut transaction = repository.begin().await?;
        let Some(batch) = repository
            .append_in_transaction(&mut transaction, id, count)
            .await?
        else {
            transaction.roll_back(None).await.map_err(backend)?;
            return Ok(None);
        };
        if jobs.is_empty() {
            transaction.commit().await.map_err(backend)?;
            return Ok(Some(batch));
        }
        let configured = self.resolve_batch_destination(&batch.options)?;
        if batch.tracks_members() {
            let members: Vec<String> = jobs
                .iter_mut()
                .flat_map(BatchJob::members)
                .map(|job| job.uuid().to_owned())
                .collect();
            repository
                .insert_members(&mut transaction, &batch.id, &members)
                .await
                .map_err(backend)?;
        }
        self.enqueue_batch_jobs(&repository, &mut transaction, &configured, &batch, jobs)
            .await?;
        transaction.commit().await.map_err(backend)?;
        Ok(Some(batch))
    }

    fn resolve_batch_destination(
        &self,
        options: &serde_json::Map<String, serde_json::Value>,
    ) -> QueueResult<Arc<ConfiguredQueue>> {
        let configured = self.resolve(
            options
                .get("connection")
                .and_then(serde_json::Value::as_str),
        )?;
        match &configured.batch_backend {
            #[cfg(feature = "redis")]
            BatchBackend::Redis(_) => {}
            BatchBackend::Database(_) | BatchBackend::Beanstalkd => {}
            #[cfg(feature = "sqs")]
            BatchBackend::Sqs(_) => {}
            _ => return Err(QueueError::InvalidBatchConnection),
        }
        configured.queue_name(options.get("queue").and_then(Value::as_str))?;
        Ok(configured)
    }

    async fn enqueue_batch_jobs(
        &self,
        repository: &DatabaseBatchRepository,
        transaction: &mut Transaction,
        configured: &Arc<ConfiguredQueue>,
        batch: &Batch,
        jobs: Vec<BatchJob>,
    ) -> QueueResult<()> {
        let queue = batch
            .options
            .get("queue")
            .and_then(serde_json::Value::as_str);
        let defaults = DispatchOptions {
            connection: batch
                .options
                .get("connection")
                .and_then(Value::as_str)
                .map(str::to_owned),
            queue: queue.map(str::to_owned),
            ..Default::default()
        };
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        use crate::foundation::observability::{self, Operation, Outcome};
        let mut heads = Vec::with_capacity(jobs.len());
        for entry in jobs {
            let mut head = entry.into_head(&batch.id, &defaults)?;
            let options = if head.chain_route.is_some() {
                head.first_chain_options(DispatchOptions {
                    connection: head
                        .chain_route
                        .as_ref()
                        .and_then(|route| route.connection.clone()),
                    queue: head
                        .chain_route
                        .as_ref()
                        .and_then(|route| route.queue.clone()),
                    ..Default::default()
                })
            } else {
                DispatchOptions {
                    queue: defaults
                        .queue
                        .clone()
                        .or_else(|| head.options().queue.clone()),
                    ..defaults.clone()
                }
            };
            let configured = if let Some(connection) = &options.connection {
                let mut destination = serde_json::Map::new();
                destination.insert("connection".into(), connection.as_str().into());
                self.resolve_batch_destination(&destination)?
            } else {
                Arc::clone(configured)
            };
            self.capture_context(&mut head)?;
            let destination = configured.queue_name(options.queue.as_deref())?.to_owned();
            let observation = observability::begin(
                &owner,
                Operation::JobCreate {
                    destination: &destination,
                    trace: &mut head.trace_context,
                },
            );
            observation
                .run(std::future::ready(()), |()| Outcome::JobDispatch {
                    failed: false,
                })
                .await;
            heads.push((configured, destination, head.for_dispatch().into_owned()));
        }
        #[cfg(feature = "sqs")]
        let mut groups = BTreeMap::<(String, String), (Arc<ConfiguredQueue>, Vec<Payload>)>::new();
        for (configured, queue, job) in heads {
            let options = DispatchOptions {
                queue: Some(queue.clone()),
                ..Default::default()
            };
            emit_queueing(&owner, configured.queue.as_ref(), &job, &options).await?;
            #[cfg(feature = "sqs")]
            if matches!(&configured.batch_backend, BatchBackend::Sqs(_)) {
                groups
                    .entry((configured.queue.get_connection_name(), queue))
                    .or_insert_with(|| (configured, Vec::new()))
                    .1
                    .push(job);
                continue;
            }
            if let BatchBackend::Database(connection) = &configured.batch_backend
                && repository.uses_connection(connection)
            {
                configured
                    .queue
                    .push_in_transaction(&job, Some(&queue), None, transaction)
                    .await?;
            } else {
                configured.queue.push(&job, Some(&queue)).await?;
            }
        }
        #[cfg(feature = "sqs")]
        for ((_, queue), (configured, jobs)) in groups {
            if let BatchBackend::Sqs(sqs) = &configured.batch_backend {
                sqs.send_batch(&queue, &jobs).await?;
            }
        }
        Ok(())
    }

    pub(super) async fn dispatch_batch_continuation(
        &self,
        continuation: BatchContinuation,
        cancelled: bool,
        cause: Option<&QueueError>,
    ) -> QueueResult<()> {
        if let Some(parent) = &continuation.parent {
            let stored_error = continuation
                .failure_timeout
                .map(super::typed_job::timeout_cause)
                .or_else(|| {
                    continuation
                        .failure
                        .as_ref()
                        .map(|message| QueueError::Execution {
                            source: Arc::from(Box::<dyn std::error::Error + Send + Sync>::from(
                                crate::fail(message.clone()),
                            )),
                        })
                });
            if let Some(owner) = self.owner.upgrade() {
                let result = Box::pin(super::worker::record_nested_batch(
                    &owner,
                    parent,
                    cancelled,
                    stored_error.as_ref().or(cause),
                ))
                .await;
                if let Err(error) = result {
                    tracing::error!(%error, "嵌套批次成员结算失败");
                    return Err(error);
                }
            } else {
                return Err(QueueError::InvalidConfiguration);
            }
        }
        if cancelled {
            return Ok(());
        }
        if let Some(next) = continuation.next {
            let options = next.chain_options(&continuation.connection, &continuation.queue);
            let result = async {
                use crate::log::context::Context;
                let context = Context::repository().map_err(backend)?;
                Context::hooks()
                    .map_err(backend)?
                    .hydrate(&next.context, &context);
                if next
                    .chained_batch
                    .as_ref()
                    .is_some_and(|batch| batch.id.is_some())
                {
                    let (connection, queue) = self.route_chain_step(&options)?;
                    Box::pin(self.execute_chained_batch(&next, &connection, &queue)).await
                } else {
                    self.dispatch_continuation_job(next.clone(), options)
                        .await
                        .map(drop)
                }
            }
            .await;
            if let Err(error) = result {
                self.run_chain_callbacks(&next, &error, &continuation.catches)
                    .await;
                let context = serde_json::Map::from_iter([
                    ("connection".into(), continuation.connection.into()),
                    ("error".into(), error.to_string().into()),
                ]);
                let _ = crate::log::Log::error("Batch continuation failed", &context);
            }
        }
        Ok(())
    }

    // 空批次会在当前调用链继续派发。单独构造任务 Future，避免每层都在栈上
    // 为普通派发和防抖派发中较大的状态机保留空间。
    fn dispatch_continuation_job(
        &self,
        next: Payload,
        options: DispatchOptions,
    ) -> futures_util::future::BoxFuture<'_, QueueResult<DispatchResult>> {
        if next.debounce_id.is_some() {
            Box::pin(super::debounce::dispatch(next, options))
        } else {
            Box::pin(self.dispatch(next, options, None))
        }
    }

    fn resolve(&self, name: Option<&str>) -> QueueResult<Arc<ConfiguredQueue>> {
        if !self.resolving.load(Ordering::Acquire) {
            // 首次解析与注册互斥，工厂执行期间不持有配置锁。
            let _registered = self
                .definitions
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            self.resolving.store(true, Ordering::Release);
        }
        let name = name.unwrap_or_else(|| self.default_connection());
        let mut connections = self
            .connections
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(connection) = connections.get(name) {
            return Ok(connection.clone());
        }
        let raw = self
            .config
            .get("queue.connections")
            .and_then(|connections| connections.get(name).cloned());
        let raw = match raw {
            Some(raw) => raw,
            None if name == "sync" => serde_json::json!({"driver": "sync"}),
            None => return Err(QueueError::UnknownConnection { name: name.into() }),
        };
        // 托管连接的connection是嵌套SQS配置，不是数据库/Redis的连接名称。
        let settings_source = if raw.get("driver").and_then(Value::as_str) == Some("cloud") {
            let mut source = raw.clone();
            let fields = source
                .as_object_mut()
                .ok_or(QueueError::InvalidConfiguration)?;
            if let Some(connection) = fields.remove("connection")
                && let Some(value) = connection.get("after_commit")
            {
                fields
                    .entry("after_commit")
                    .or_insert_with(|| value.clone());
            }
            source
        } else {
            raw.clone()
        };
        let settings = Settings::deserialize(&settings_source)
            .map_err(|_| QueueError::InvalidConfiguration)?;
        let connector = self
            .connectors
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&settings.driver.to_ascii_lowercase())
            .cloned();
        if let Some(connector) = connector {
            drop(connections);
            let owner = self
                .owner
                .upgrade()
                .ok_or(QueueError::InvalidConfiguration)?;
            let registered = self
                .definitions
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(name)
                .filter(|(snapshot, _)| snapshot == &raw)
                .map(|(_, connection)| connection.clone());
            let queue = connector(&owner, name, &raw, registered)?;
            if queue.get_connection_name() != name
                || settings
                    .queue
                    .as_deref()
                    .is_some_and(|configured| configured != queue.default_queue())
            {
                return Err(QueueError::InvalidConfiguration);
            }
            queue_name(None, queue.default_queue())?;
            let configured = Arc::new(ConfiguredQueue {
                default_queue: queue.default_queue().into(),
                queue,
                after_commit: settings.after_commit,
                capture_context_on_dispatch: true,
                synchronous: settings.driver.eq_ignore_ascii_case("sync"),
                batch_backend: BatchBackend::Unsupported,
            });
            let mut connections = self
                .connections
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let resolved = connections
                .entry(name.into())
                .or_insert_with(|| configured.clone())
                .clone();
            drop(connections);
            return Ok(resolved);
        }
        let (queue, batch_backend) = self.make(
            name,
            &settings,
            #[cfg(feature = "sqs")]
            &raw,
        )?;
        let configured = Arc::new(ConfiguredQueue {
            queue,
            after_commit: settings.after_commit,
            capture_context_on_dispatch: !matches!(
                settings.driver.as_str(),
                "deferred" | "background"
            ),
            synchronous: matches!(
                settings.driver.as_str(),
                "sync" | "null" | "deferred" | "background"
            ),
            default_queue: settings.queue.clone().unwrap_or_else(|| "default".into()),
            batch_backend,
        });
        connections.insert(name.into(), configured.clone());
        Ok(configured)
    }

    #[cfg(feature = "sqs")]
    pub(crate) fn make_cloud(
        &self,
        name: &str,
        config: &Value,
    ) -> QueueResult<Arc<crate::foundation::cloud::Queue>> {
        let connection = config
            .get("connection")
            .filter(|value| value.is_object())
            .ok_or(QueueError::InvalidConfiguration)?;
        let sqs = self.make_sqs(name, connection)?;
        Ok(Arc::new(crate::foundation::cloud::Queue::new(
            sqs,
            config.clone(),
            self.owner.clone(),
        )))
    }
    #[cfg(feature = "sqs")]
    fn make_sqs(&self, name: &str, raw: &Value) -> QueueResult<Arc<super::sqs_queue::SqsQueue>> {
        let options = super::sqs_queue::Options::deserialize(raw)
            .map_err(|_| QueueError::InvalidConfiguration)?;
        let selected = raw
            .get("queue")
            .map(|value| value.as_str().ok_or(QueueError::InvalidConfiguration))
            .transpose()?;
        let queue = queue_name(selected, "default")?.to_owned();
        Ok(Arc::new(super::sqs_queue::SqsQueue::new(
            name.into(),
            queue,
            self.registry.clone(),
            options,
            |store| {
                let owner = self
                    .owner
                    .upgrade()
                    .ok_or(QueueError::InvalidConfiguration)?;
                owner.make::<CacheManager>()?.store(store).map_err(backend)
            },
        )?))
    }

    fn make(
        &self,
        name: &str,
        settings: &Settings,
        #[cfg(feature = "sqs")] raw: &Value,
    ) -> QueueResult<(Arc<dyn Contract>, BatchBackend)> {
        let registry = self.registry.clone();
        let queue = queue_name(settings.queue.as_deref(), "default")?.to_owned();
        let retry_after = settings.retry_after.unwrap_or(90);
        if !(1..=i64::from(i32::MAX)).contains(&retry_after) {
            return Err(QueueError::InvalidConfiguration);
        }
        let driver: (Arc<dyn Contract>, BatchBackend) = match settings.driver.as_str() {
            #[cfg(feature = "sqs")]
            "sqs" => {
                let sqs = self.make_sqs(name, raw)?;
                (sqs.clone(), BatchBackend::Sqs(sqs))
            }
            "null" | "deferred" | "background" => {
                use super::lifecycle_queue::{Lifecycle, LifecycleQueue};
                let lifecycle = match settings.driver.as_str() {
                    "null" => Lifecycle::Null,
                    "deferred" => Lifecycle::Deferred,
                    _ => Lifecycle::Background,
                };
                (
                    Arc::new(LifecycleQueue {
                        name: name.into(),
                        queue,
                        registry,
                        lifecycle,
                    }),
                    BatchBackend::Unsupported,
                )
            }
            "failover" => {
                let failover = Arc::new(super::failover_queue::FailoverQueue::new(
                    name,
                    queue,
                    settings.connections.clone().unwrap_or_default(),
                    registry,
                )?);
                (failover.clone(), BatchBackend::Failover(failover))
            }
            "sync" => (
                Arc::new(SyncQueue {
                    name: name.into(),
                    registry,
                }),
                BatchBackend::Unsupported,
            ),
            "database" => {
                let owner = self
                    .owner
                    .upgrade()
                    .ok_or(QueueError::InvalidConfiguration)?;
                let manager = owner.make::<DatabaseManager>()?;
                let connection = manager
                    .connection(settings.connection.as_deref())
                    .map_err(backend)?;
                let table = settings.table.clone().unwrap_or_else(|| "jobs".into());
                connection.queue_table(&table).map_err(backend)?;
                (
                    Arc::new(DatabaseQueue {
                        name: name.into(),
                        queue,
                        table,
                        retry_after,
                        connection: connection.clone(),
                        registry,
                    }),
                    BatchBackend::Database(connection),
                )
            }
            "beanstalkd" => {
                super::beanstalkd_queue::tube(&queue)?;
                let host = settings.host.clone().unwrap_or_else(|| "localhost".into());
                let port = settings.port.unwrap_or(11300);
                if host.trim().is_empty() || port == 0 {
                    return Err(QueueError::InvalidConfiguration);
                }
                (
                    Arc::new(super::beanstalkd_queue::BeanstalkdQueue {
                        name: name.into(),
                        queue,
                        host,
                        port,
                        retry_after: u32::try_from(retry_after)
                            .map_err(|_| QueueError::InvalidConfiguration)?,
                        block_for: match &settings.block_for {
                            None => 0,
                            Some(BlockFor::Seconds(seconds)) => *seconds,
                            #[cfg(feature = "redis")]
                            Some(BlockFor::Exact(_)) => {
                                return Err(QueueError::InvalidConfiguration);
                            }
                        },
                        registry,
                    }),
                    BatchBackend::Beanstalkd,
                )
            }
            #[cfg(feature = "redis")]
            "redis" => {
                let owner = self
                    .owner
                    .upgrade()
                    .ok_or(QueueError::InvalidConfiguration)?;
                let manager = owner.make::<RedisManager>()?;
                let connection = manager
                    .raw_connection(settings.connection.as_deref())
                    .map_err(backend)?;
                let redis = Arc::new(RedisQueue {
                    name: name.into(),
                    queue,
                    retry_after,
                    block_for: settings.block_for.as_ref().map(|wait| match wait {
                        BlockFor::Seconds(seconds) => {
                            std::time::Duration::from_secs(u64::from(*seconds))
                        }
                        BlockFor::Exact(duration) => *duration,
                    }),
                    connection,
                    registry,
                });
                (redis.clone(), BatchBackend::Redis(redis))
            }
            driver => return Err(QueueError::UnsupportedDriver(driver.into())),
        };
        Ok(driver)
    }
}

impl Factory for QueueManager {
    fn connection(&self, name: Option<&str>) -> QueueResult<Arc<dyn Contract>> {
        self.connection(name)
    }
}

impl ConfiguredQueue {
    fn queue_name<'a>(&'a self, selected: Option<&'a str>) -> QueueResult<&'a str> {
        match &self.batch_backend {
            #[cfg(feature = "redis")]
            BatchBackend::Redis(redis) => redis.queue_name(selected),
            _ => queue_name(selected, &self.default_queue),
        }
    }
}

fn prepare_batch_jobs(jobs: &mut [BatchJob], renew: bool) -> QueueResult<u32> {
    let mut count = 0_u32;
    let mut ids = HashSet::new();
    for entry in jobs {
        let mut members = entry.members().peekable();
        if members.peek().is_none() {
            return Err(QueueError::InvalidPayload);
        }
        for job in members {
            if !(job.is_chain_member()
                || job.is_unattached()
                    && job
                        .chained_batch
                        .as_ref()
                        .is_some_and(|batch| batch.id.is_some()))
            {
                return Err(QueueError::InvalidPayload);
            }
            if renew {
                if job.chained_batch.is_none() {
                    job.uuid = new_id()?;
                }
                job.delivery_id = None;
                job.retry_of = None;
                job.redis_metadata = None;
                job.redis_metadata_prepared = false;
                job.context = Default::default();
            } else if !ids.insert(job.uuid()) {
                return Err(QueueError::InvalidPayload);
            }
            count = count.checked_add(1).ok_or(QueueError::InvalidPayload)?;
        }
    }
    i32::try_from(count).map_err(|_| QueueError::InvalidPayload)?;
    Ok(count)
}

async fn emit_queueing(
    owner: &Arc<Container>,
    queue: &dyn Contract,
    payload: &Payload,
    options: &DispatchOptions,
) -> QueueResult<()> {
    let dispatcher = owner.make::<Dispatcher>()?;
    if dispatcher.observes(super::events::JobQueueing::NAME) {
        let event = super::events::JobQueueing {
            connection_name: queue.get_connection_name(),
            queue: super::queue_name(options.queue.as_deref(), queue.default_queue())?.into(),
            job: payload.clone(),
        };
        application_scope(
            owner.clone(),
            dispatcher.dispatch(Arc::new(event), &mut EventContext::new()),
        )
        .await
        .map_err(backend)?;
    }
    Ok(())
}

async fn dispatch(
    queue: &dyn Contract,
    payload: &Payload,
    options: &DispatchOptions,
    owner: &Arc<Container>,
) -> QueueResult<DispatchResult> {
    let dispatched = payload.for_dispatch();
    let payload = dispatched.as_ref();
    emit_queueing(owner, queue, payload, options).await?;
    let selected = options.queue.as_deref();
    match options.delay {
        Some(delay) => queue.later(delay, payload, selected).await,
        None => queue.push(payload, selected).await,
    }
    .map(dispatch_result)
}

async fn dispatch_unique(
    queue: &dyn Contract,
    mut payload: Payload,
    options: &DispatchOptions,
    owner: Arc<Container>,
    unique: Option<super::UniqueJob>,
) -> QueueResult<DispatchResult> {
    let Some(policy) = unique else {
        return dispatch(queue, &payload, options, &owner).await;
    };
    let Some(guard) = super::unique_job::acquire(&owner, &mut payload, policy).await? else {
        let dispatcher = owner.make::<Dispatcher>()?;
        if dispatcher.observes(UniqueJobSkipped::NAME) {
            application_scope(owner, async {
                dispatcher
                    .dispatch(
                        Arc::new(UniqueJobSkipped { job: payload }),
                        &mut EventContext::new(),
                    )
                    .await
            })
            .await
            .map_err(backend)?;
        }
        return Ok(DispatchResult::Duplicate);
    };
    let result = dispatch(queue, &payload, options, &owner).await;
    if !matches!(result, Ok(DispatchResult::Queued(_))) {
        let released = guard.release().await.map_err(backend);
        return result.and(released.map(|()| DispatchResult::Completed));
    }
    guard.hand_off();
    result
}

pub(super) fn dispatch_result(id: Option<String>) -> DispatchResult {
    id.map_or(DispatchResult::Completed, DispatchResult::Queued)
}
