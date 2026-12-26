use crate::{
    AutoScaler, Error, Repository, Result, SupervisorOptions, process_output::OutputHandler,
    repository::MasterOwnership, supervisor_commands::Command,
};
use openrust::{
    contracts::events::{Event, Listener},
    events::{EventContext, EventError, EventFuture, EventResult, ListenerResponse},
    process::{Factory, InvokedProcess, OutputStream, PendingProcess},
    queue::QueueManager,
};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex as SyncMutex, Weak},
    time::Duration,
};
use tokio::sync::Mutex;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

pub(crate) fn hostname() -> Result<String> {
    hostname::get()
        .ok()
        .and_then(|name| name.into_string().ok())
        .filter(|name| !name.is_empty())
        .ok_or(Error::InvalidConfiguration)
}

pub struct WorkerProcess {
    supervisor: String,
    queue: String,
    process: Option<InvokedProcess>,
    pid: Option<u32>,
    exit_code: Option<i32>,
    restart_again_at: Option<Instant>,
    grace: Duration,
    output: Option<OutputHandler>,
}

impl WorkerProcess {
    /// 创建一个 Worker 包装器。排空时使用指定的宽限期。
    pub fn new(supervisor: impl Into<String>, queue: impl Into<String>, grace: Duration) -> Self {
        Self {
            supervisor: supervisor.into(),
            queue: queue.into(),
            process: None,
            pid: None,
            exit_code: None,
            restart_again_at: None,
            grace,
            output: None,
        }
    }

    /// 设置后续启动使用的原始输出回调。
    pub fn handle_output_using(
        &mut self,
        handler: impl Fn(OutputStream, &[u8]) + Send + Sync + 'static,
    ) -> &mut Self {
        self.output = Some(Arc::new(handler));
        self
    }

    /// 启动已配置的子进程，复用当前输出回调。
    pub fn start(&mut self, process: PendingProcess) -> openrust::process::Result<()> {
        if self.process.is_none() {
            self.restart_again_at
                .get_or_insert_with(|| Instant::now() + Duration::from_secs(1));
        }
        crate::process_output::start_child(&mut self.process, process, self.output.as_ref())?;
        self.pid = self.process.as_ref().and_then(InvokedProcess::id);
        self.exit_code = None;
        Ok(())
    }

    pub fn process(&self) -> Option<&InvokedProcess> {
        self.process.as_ref()
    }

    /// 将本次子进程交给调用方等待或关闭。
    pub fn take_process(&mut self) -> Option<InvokedProcess> {
        self.process.take()
    }

    pub async fn pause(&self) -> Result<()> {
        crate::signals::set_paused(self.process(), true).await
    }

    pub async fn continue_working(&self) -> Result<()> {
        crate::signals::set_paused(self.process(), false).await
    }

    pub async fn terminate(&self) -> Result<()> {
        if let Some(process) = self.process() {
            crate::signals::terminate(process).await?;
        }
        Ok(())
    }

    pub async fn stop(&mut self) -> Result<()> {
        crate::signals::stop_child(&mut self.process, self.grace).await
    }

    pub fn cooling_down(&self) -> bool {
        self.restart_again_at.is_some_and(|at| Instant::now() < at)
    }

    /// 观察退出并在冷却允许时启动下一次。返回是否已启动。
    pub async fn monitor(&mut self, process: PendingProcess) -> openrust::process::Result<bool> {
        self.collect_exit().await?;
        if !self.needs_launch() {
            return Ok(false);
        }
        self.launch(process).await?;
        Ok(true)
    }

    async fn collect_exit(&mut self) -> openrust::process::Result<Option<i32>> {
        if self
            .process
            .as_ref()
            .is_some_and(|process| !process.running())
        {
            let result = self.take_process().expect("observed child").wait().await?;
            let status = result.exit_code();
            self.exit_code = Some(status);
            return Ok(Some(status));
        }
        Ok(None)
    }

    fn needs_launch(&self) -> bool {
        self.process.is_none() && (self.exit_code == Some(0) || !self.cooling_down())
    }

    async fn launch(&mut self, process: PendingProcess) -> openrust::process::Result<()> {
        if let Some(exit_code) = self.exit_code {
            dispatch_worker_event(WorkerProcessRestarting {
                supervisor: self.supervisor.clone(),
                queue: self.queue.clone(),
                pid: self.pid,
                exit_code,
            })
            .await;
        }
        let now = Instant::now();
        self.restart_again_at = Some(match self.restart_again_at {
            None => now + Duration::from_secs(1),
            Some(at) if now < at => at,
            Some(_) => {
                dispatch_worker_event(UnableToLaunchProcess {
                    supervisor: self.supervisor.clone(),
                    queue: self.queue.clone(),
                    pid: self.pid,
                    exit_code: self.exit_code,
                })
                .await;
                now + Duration::from_secs(60)
            }
        });
        self.exit_code = None;
        self.pid = None;
        self.start(process)
    }
}

/// 即将补位的 Worker 退出时的快照。
#[derive(Clone, Debug)]
pub struct WorkerProcessRestarting {
    pub supervisor: String,
    pub queue: String,
    pub pid: Option<u32>,
    pub exit_code: i32,
}

impl WorkerProcessRestarting {
    pub const NAME: &str = "WorkerProcessRestarting";
}

impl Event for WorkerProcessRestarting {
    fn name(&self) -> &str {
        Self::NAME
    }
}

/// Worker 进入较长冷却前最近一次退出的快照。
#[derive(Clone, Debug)]
pub struct UnableToLaunchProcess {
    pub supervisor: String,
    pub queue: String,
    pub pid: Option<u32>,
    pub exit_code: Option<i32>,
}

impl UnableToLaunchProcess {
    pub const NAME: &str = "UnableToLaunchProcess";
}

impl Event for UnableToLaunchProcess {
    fn name(&self) -> &str {
        Self::NAME
    }
}

/// Owns process pools for one deployed supervisor.
pub struct Supervisor {
    repository: Arc<Repository>,
    queues: Arc<QueueManager>,
    options: BTreeMap<String, SupervisorOptions>,
    executable: PathBuf,
    base: PathBuf,
    environment: String,
    factory: Factory,
    id: String,
    host: String,
    pools: BTreeMap<String, ProcessPool>,
    #[cfg(unix)]
    parent: u32,
    #[cfg(windows)]
    parent_shutdown: Option<openrust::process::ParentShutdown>,
    ownership: Option<MasterOwnership>,
    initially_paused: bool,
    balanced: BTreeMap<String, Instant>,
    targets: BTreeMap<String, Vec<usize>>,
    failures: u64,
    fast_termination: bool,
    output: Option<crate::process_output::OutputHandler>,
    last_wait_monitor: Arc<Mutex<Option<Instant>>>,
}

/// Supervisor state observed after its heartbeat has been persisted.
#[derive(Clone)]
pub struct SupervisorLooped {
    pub(crate) memory_limit: u64,
    pub(crate) memory_check: Arc<crate::process_memory::MemoryCheck>,
    pub name: String,
    pub paused: bool,
    pub(crate) repository: Arc<Repository>,
    pub(crate) last_wait_monitor: Arc<Mutex<Option<Instant>>>,
    terminating: Vec<Weak<TerminatingProcesses>>,
}

impl SupervisorLooped {
    pub const NAME: &str = "SupervisorLooped";

    pub fn new(supervisor: &Supervisor, paused: bool) -> Self {
        Self {
            name: supervisor.id.clone(),
            paused,
            memory_check: Arc::default(),
            memory_limit: supervisor
                .options
                .values()
                .next()
                .expect("validated options")
                .memory
                .into(),
            repository: supervisor.repository.clone(),
            last_wait_monitor: supervisor.last_wait_monitor.clone(),
            terminating: supervisor
                .pools
                .values()
                .map(|pool| Arc::downgrade(&pool.terminating))
                .collect(),
        }
    }

    /// 此监督器仍在回收的 Worker 数量。
    pub fn terminating_process_count(&self) -> usize {
        self.terminating
            .iter()
            .filter_map(Weak::upgrade)
            .map(|processes| processes.count())
            .sum()
    }
}

impl Event for SupervisorLooped {
    fn name(&self) -> &str {
        Self::NAME
    }
}

/// 从 `SupervisorLooped` 回收已退出或超过排空期限的 Worker。
pub struct PruneTerminatingProcesses;

impl Listener for PruneTerminatingProcesses {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let Some(event) = event.downcast_ref::<SupervisorLooped>() else {
                return Ok(None);
            };
            for processes in event.terminating.iter().filter_map(Weak::upgrade) {
                processes
                    .prune()
                    .await
                    .map_err(|source| EventError::Listener {
                        source: Box::new(source),
                    })?;
            }
            Ok(None)
        })
    }
}

impl Supervisor {
    pub fn new(
        repository: Arc<Repository>,
        queues: Arc<QueueManager>,
        options: BTreeMap<String, SupervisorOptions>,
        executable: PathBuf,
        base: PathBuf,
        environment: String,
    ) -> Result<Self> {
        for (name, option) in &options {
            if !crate::master_names::valid_process_name(name)
                || !crate::master_names::valid_process_name(&option.name)
            {
                return Err(Error::InvalidConfiguration);
            }
            option.validate()?;
        }
        #[cfg(unix)]
        let parent = options.values().next().map_or(0, |option| option.parent_id);
        #[cfg(windows)]
        let parent_shutdown = options
            .values()
            .next()
            .filter(|option| option.parent_id != 0)
            .map(|_| {
                openrust::process::ParentShutdown::inherited().ok_or(Error::InvalidConfiguration)
            })
            .transpose()?;
        let pools = options
            .values()
            .flat_map(|option| option.pools())
            .map(|queue| (queue, ProcessPool::default()))
            .collect();
        let id = options
            .values()
            .next()
            .map(|option| option.name.clone())
            .ok_or(Error::InvalidConfiguration)?;
        Ok(Self {
            repository,
            queues,
            options,
            executable,
            base,
            environment,
            factory: Factory::new(),
            id,
            host: hostname()?,
            pools,
            #[cfg(unix)]
            parent,
            #[cfg(windows)]
            parent_shutdown,
            ownership: None,
            initially_paused: false,
            balanced: BTreeMap::new(),
            targets: BTreeMap::new(),
            failures: 0,
            fast_termination: false,
            output: None,
            last_wait_monitor: Arc::default(),
        })
    }
    pub fn fast_termination(mut self, enabled: bool) -> Self {
        self.fast_termination = enabled;
        self
    }
    pub(crate) fn with_master_ownership(mut self, ownership: Option<MasterOwnership>) -> Self {
        self.ownership = ownership;
        self
    }
    pub fn memory_usage(&self) -> f64 {
        crate::process_memory::memory_usage()
    }
    pub fn name(&self) -> &str {
        &self.id
    }
    /// 注册受管 Worker 的 stdout 和 stderr 回调。
    pub fn handle_output_using(
        mut self,
        handler: impl Fn(openrust::process::OutputStream, &[u8]) + Send + Sync + 'static,
    ) -> Self {
        self.output = Some(Arc::new(handler));
        self
    }
    pub(crate) fn with_output_handler(
        mut self,
        handler: Option<crate::process_output::OutputHandler>,
    ) -> Self {
        self.output = handler;
        self
    }
    /// 将输出片段送往已注册的回调。
    pub fn output(&self, stream: openrust::process::OutputStream, bytes: &[u8]) {
        if let Some(handler) = &self.output {
            handler(stream, bytes);
        }
    }
    pub fn paused(mut self, paused: bool) -> Self {
        self.initially_paused = paused;
        self
    }
    pub async fn run(self, shutdown: &CancellationToken) -> Result<()> {
        self.run_with_status(shutdown).await.map(|_| ())
    }

    pub async fn run_with_status(mut self, shutdown: &CancellationToken) -> Result<i32> {
        let queue = crate::repository::command_queue::configured()?;
        if self.ownership.is_some() {
            // Master 已在启动子进程前清空队列，保留启动期间收到的新命令。
            self.repository
                .check_master_ownership(self.ownership.as_ref())
                .await?;
        } else if let Some(queue) = &queue {
            self.repository
                .prepare_custom_commands(queue.as_ref(), &self.id, None)
                .await?;
        } else {
            self.repository
                .flush_structured_supervisor_commands(&self.id, None)
                .await?;
        }
        if self.initially_paused && !self.repository.paused().await? {
            self.set_paused(true).await?;
        }
        // Upstream provisions an initial balanced worker count before auto-scaling.
        let option = self
            .options
            .values()
            .next()
            .cloned()
            .ok_or(Error::InvalidConfiguration)?;
        let initial =
            option.min_processes.saturating_add(option.max_processes) / 2 / self.pools.len();
        for queue in option.pools() {
            self.resize(&queue, &option, initial).await?;
        }
        let generation = self.repository.generation().await?;
        let mut control = crate::signals::ControlSignals::new()?;
        let paused = self
            .repository
            .reservations_paused(Some(&self.id), self.ownership.as_ref())
            .await?;
        self.persist(paused).await?;
        let mut next_poll = Instant::now() + Duration::from_secs(1);
        #[cfg(windows)]
        let parent_closed = crate::signals::parent_closed(self.parent_shutdown);
        #[cfg(not(windows))]
        let parent_closed = std::future::pending::<std::io::Result<()>>();
        tokio::pin!(parent_closed);
        let mut recovery = crate::repository::MetadataRecovery::default();
        let mut pending_pause = None;
        let result = loop {
            tokio::select! {
                biased;
                closed = &mut parent_closed => break closed.map(|()| 0).map_err(|_| Error::Process),
                _=shutdown.cancelled()=>break Ok(0),
                paused=control.next()=>pending_pause = Some(paused),
                _=tokio::time::sleep_until(next_poll)=>{},
            }
            let started = Instant::now();
            if let Some(paused) = pending_pause {
                match self.set_paused(paused).await {
                    Ok(()) => pending_pause = None,
                    Err(error) => {
                        if let Err(error) = recovery.retry(started, error).await {
                            break Err(error);
                        }
                        next_poll = Instant::now() + Duration::from_secs(1);
                        continue;
                    }
                }
                if Instant::now() < next_poll {
                    continue;
                }
            }
            match self.tick(&generation, queue.as_deref()).await {
                Ok(None) => recovery.recovered(),
                Ok(Some(status)) => break Ok(status),
                Err(error) => {
                    if let Err(error) = recovery.retry(started, error).await {
                        break Err(error);
                    }
                }
            }
            next_poll = Instant::now() + Duration::from_secs(1);
        };
        let cleanup = self.stop().await;
        let flushed = if let Some(queue) = queue {
            queue
                .flush(&crate::CommandQueueTarget::for_owner(
                    &self.id,
                    self.ownership.as_ref(),
                ))
                .await
        } else {
            Ok(())
        };
        let forget = self
            .repository
            .forget_supervisor_for_master(&self.id, self.ownership.as_ref())
            .await;
        result.and_then(|status| cleanup.and(flushed).and(forget).map(|()| status))
    }
    async fn set_paused(&self, paused: bool) -> Result<()> {
        self.repository
            .set_supervisor_paused(&self.id, paused, self.ownership.as_ref())
            .await
    }
    async fn tick(
        &mut self,
        generation: &Option<String>,
        queue: Option<&dyn crate::HorizonCommandQueue>,
    ) -> Result<Option<i32>> {
        if &self.repository.generation().await? != generation {
            return Ok(Some(0));
        }
        #[cfg(unix)]
        if self.parent > 1
            && rustix::process::getppid().is_none_or(|pid| pid.as_raw_pid() as u32 != self.parent)
        {
            return Ok(Some(0));
        }
        let incoming = if let Some(queue) = queue {
            self.repository
                .take_custom_commands(queue, &self.id, self.ownership.as_ref())
                .await?
        } else {
            self.repository
                .take_structured_supervisor_commands(&self.id, self.ownership.as_ref())
                .await?
        };
        for command in incoming {
            match self.process_queued_command(command).await {
                Ok(Some(status)) => return Ok(Some(status)),
                Ok(None) => {}
                Err(error @ (Error::InvalidRecord | Error::InvalidConfiguration)) => {
                    let _ = openrust::support::facades::Log::warning(
                        &format!("Horizon Supervisor 命令未执行: {error}"),
                        &Default::default(),
                    );
                }
                Err(error) => return Err(error),
            }
        }
        let paused = self
            .repository
            .reservations_paused(Some(&self.id), self.ownership.as_ref())
            .await?;
        self.prune_terminating_processes().await?;
        for pool in self.pools.values_mut() {
            for worker in &mut pool.workers {
                if worker
                    .collect_exit()
                    .await
                    .map_err(|_| Error::Process)?
                    .is_some_and(|status| status != 0)
                {
                    self.failures = self.failures.saturating_add(1);
                }
            }
        }
        if !paused {
            let options = self.options.clone();
            for (name, options) in &options {
                if self
                    .balanced
                    .get(name)
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(options.balance_cooldown))
                {
                    continue;
                }
                self.balanced.insert(name.clone(), Instant::now());
                let connection = self
                    .queues
                    .connection(Some(&options.connection))
                    .map_err(|_| Error::Queue)?;
                let mut sizes = Vec::new();
                let mut runtimes = Vec::new();
                for pool in options.pools() {
                    let mut size = 0u64;
                    let mut time = 0.;
                    for queue in pool.split(',') {
                        let metrics = connection
                            .metrics(Some(queue))
                            .await
                            .map_err(|_| Error::Queue)?;
                        let ready = metrics.pending.ok_or(Error::Queue)?;
                        size = size.saturating_add(ready);
                        time += ready as f64
                            * self
                                .repository
                                .metrics(&options.connection, queue)
                                .await?
                                .runtime_for_queue();
                    }
                    sizes.push(size);
                    runtimes.push(if size == 0 { 0. } else { time / size as f64 });
                }
                let targets = AutoScaler::number_of_workers_per_queue(options, &sizes, &runtimes)?;
                let mut pools: Vec<_> = options
                    .pools()
                    .into_iter()
                    .zip(targets.iter().copied())
                    .collect();
                pools.sort_by(|a, b| a.1.total_cmp(&b.1));
                self.targets.insert(
                    name.clone(),
                    targets
                        .iter()
                        .map(|target| target.ceil() as usize)
                        .collect(),
                );
                for (queue, target) in pools {
                    self.scale_pool(&queue, options, target).await?;
                }
            }
            for option in options.values() {
                for queue in option.pools() {
                    if !self.monitor_workers(&queue, option).await? {
                        return Ok(None);
                    }
                }
            }
        }
        self.persist(paused).await?;
        let event = SupervisorLooped::new(self, paused);
        if let Err(error) = openrust::support::facades::Event::dispatch(event.clone()).await {
            let _ = openrust::support::facades::Log::warning(
                &format!("Horizon supervisor loop listener failed: {error}"),
                &Default::default(),
            );
        }
        // 自定义监听器可能提前终止派发，进程仍须检查内存。
        crate::MonitorSupervisorMemory::check(&event)
            .await
            .map_err(|_| Error::Unavailable)?;
        if event.memory_check.exceeded() {
            return Err(Error::MemoryLimitExceeded);
        }
        Ok(None)
    }

    /// 回收已经退出或超过排空宽限期的 Worker。
    pub async fn prune_terminating_processes(&self) -> Result<()> {
        for pool in self.pools.values() {
            pool.terminating.prune().await?;
        }
        Ok(())
    }

    /// 已分配的进程名额，含正在排空的 Worker。
    pub fn total_process_count(&self) -> usize {
        self.pools
            .values()
            .map(ProcessPool::total_process_count)
            .sum()
    }

    async fn persist(&self, paused: bool) -> Result<()> {
        let mut workers = Vec::new();
        for (queue, pool) in &self.pools {
            let active = pool
                .workers
                .iter()
                .filter_map(|worker| worker.process.as_ref().and_then(InvokedProcess::id));
            for (pid, terminating) in active
                .map(|pid| (pid, false))
                .chain(pool.terminating.pids().into_iter().map(|pid| (pid, true)))
            {
                workers.push(serde_json::json!({
                    "supervisor": self.id,
                    "queue": queue,
                    "pid": pid,
                    "terminating": terminating,
                }));
            }
        }
        let options = self.options.values().next().expect("validated options");
        let processes = self
            .pools
            .iter()
            .map(|(queue, pool)| {
                (
                    format!("{}:{queue}", options.connection),
                    pool.active_process_count(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let master = self.master_name();
        // 独立进程没有 Master 令牌，仍须按应用自身的名称解析器隔离同机控制命令。
        let basename = match &self.ownership {
            Some(owner) => crate::master_names::basename_from_name(&owner.name).map(str::to_owned),
            None => Some(self.repository.master_names.basename(&self.host)?),
        };
        let status = serde_json::json!({
            "name": self.id,
            "master": master,
            "basename": basename,
            "host": self.host,
            "pid": std::process::id(),
            "status": if paused { "paused" } else { "running" },
            "workers": workers,
            "targets": self.targets,
            "unexpected_exits": self.failures,
            "options": options,
            "processes": processes,
        });
        self.repository
            .publish_supervisor(&self.id, &status, self.ownership.as_ref())
            .await
    }

    async fn process_queued_command(&mut self, item: crate::QueuedCommand) -> Result<Option<i32>> {
        if let Some(handler) =
            crate::command_handler::resolve::<dyn crate::SupervisorCommandHandler>(&item.command)?
        {
            return handler
                .process(self, item.options)
                .await
                .map(|status| status.map(i32::from));
        }
        self.apply_command(Command::queued(item)?).await
    }

    async fn apply_command(&mut self, command: Command) -> Result<Option<i32>> {
        match command {
            Command::Pause => self.set_paused(true).await?,
            Command::Continue => self.set_paused(false).await?,
            Command::Terminate(status) => return Ok(Some(status)),
            Command::Restart => {
                self.set_paused(false).await?;
                let option = self
                    .options
                    .values()
                    .next()
                    .cloned()
                    .ok_or(Error::InvalidConfiguration)?;
                for queue in option.pools() {
                    let count = self.pools[&queue].active_process_count();
                    self.resize(&queue, &option, 0).await?;
                    self.resize(&queue, &option, count).await?;
                }
            }
            Command::Balance(targets) => self.balance(targets).await?,
            Command::Scale(processes) => {
                let count = self.pools.len();
                let option = self
                    .options
                    .values_mut()
                    .next()
                    .ok_or(Error::InvalidConfiguration)?;
                option.max_processes = option.max_processes.max(processes).max(count);
                let targets = option
                    .pools()
                    .into_iter()
                    .map(|queue| (queue, processes / count))
                    .collect();
                self.balance(targets).await?;
            }
        }
        Ok(None)
    }

    async fn balance(&mut self, targets: Vec<(String, usize)>) -> Result<()> {
        let (name, options) = self
            .options
            .iter()
            .next()
            .map(|(name, options)| (name.clone(), options.clone()))
            .ok_or(Error::InvalidConfiguration)?;
        for (queue, count) in targets {
            if self.pools.contains_key(&queue) {
                self.resize(&queue, &options, count).await?;
            }
        }
        self.targets.insert(
            name,
            options
                .pools()
                .iter()
                .map(|queue| self.pools[queue].active_process_count())
                .collect(),
        );
        Ok(())
    }
    async fn scale_pool(
        &mut self,
        queue: &str,
        options: &SupervisorOptions,
        workers: f64,
    ) -> Result<()> {
        let active = self.pools[queue].active_process_count();
        let supervisor_process_count = self.total_process_count();
        let Some(target) =
            AutoScaler::scale_active_pool(options, active, supervisor_process_count, workers)?
        else {
            return Ok(());
        };
        self.resize(queue, options, target).await
    }
    async fn resize(
        &mut self,
        queue: &str,
        options: &SupervisorOptions,
        target: usize,
    ) -> Result<()> {
        let active = self.pools[queue].active_process_count();
        let pool = self.pools.get_mut(queue).expect("configured pool");
        if active > target {
            for _ in target..active {
                pool.workers[0].terminate().await?;
                let worker = pool.workers.remove(0);
                if let Some(process) = worker.process {
                    pool.terminating.push(process, worker.grace);
                }
            }
        } else {
            for _ in active..target {
                let mut worker = WorkerProcess::new(
                    self.id.clone(),
                    queue,
                    Duration::from_secs(u64::from(options.timeout) + 5),
                );
                worker.output = self.output.clone();
                pool.workers.push(worker);
            }
        }
        Ok(())
    }

    fn prepare_worker(&self, queue: &str, options: &SupervisorOptions) -> Result<PendingProcess> {
        let mut worker_options = options.with_queue(queue);
        // Worker 继承专用监督器已应用的进程优先级。
        worker_options.nice = 0;
        let args = worker_options.to_worker_command(&self.executable)?;
        let mut process = self
            .factory
            .command(args)
            .path(options.directory.as_deref().unwrap_or(&self.base))
            .env([
                ("APP_BASE_PATH", self.base.as_os_str().to_owned()),
                ("APP_ENV", self.environment.clone().into()),
            ])
            .forever();
        if let Some(ownership) = &self.ownership {
            process = process.env(ownership.environment());
        }
        #[cfg(windows)]
        let process = process.with_shutdown_pipe();
        Ok(process)
    }

    async fn monitor_workers(&mut self, queue: &str, options: &SupervisorOptions) -> Result<bool> {
        for index in 0..self.pools[queue].workers.len() {
            let worker = &self.pools[queue].workers[index];
            if !worker.needs_launch() {
                continue;
            }
            let process = self.prepare_worker(queue, options)?;
            let worker = &mut self.pools.get_mut(queue).expect("configured pool").workers[index];
            if let Err(error) = worker.launch(process).await {
                let message = format!(
                    "Horizon 无法为监督器 {} 的队列 {queue} 创建 Worker 进程: {error}",
                    self.id
                );
                if openrust::support::report(error).await.is_err() {
                    let _ = openrust::support::facades::Log::warning(&message, &Default::default());
                }
                // 本轮结束，下次轮询继续检查冷却和后续席位。
                return Ok(false);
            }
        }
        Ok(true)
    }
    async fn stop(&mut self) -> Result<()> {
        let started = Instant::now();
        let mut grace = Duration::ZERO;
        let mut processes = Vec::new();
        for pool in self.pools.values_mut() {
            for worker in pool.workers.drain(..) {
                grace = grace.max(worker.grace);
                processes.extend(worker.process);
            }
            for worker in pool.terminating.take_all().await {
                grace = grace.max(worker.grace);
                processes.extend(worker.process);
            }
        }
        let deadline = started + grace;
        let mut failed = false;
        for process in &processes {
            failed |= crate::signals::terminate(process).await.is_err();
        }
        let master = self.master_name();
        let wait = if !self.fast_termination
            || matches!(
                self.repository
                    .check_master_ownership(self.ownership.as_ref())
                    .await,
                Err(Error::MasterOwnershipLost)
            ) {
            Ok(true)
        } else {
            self.repository
                .master_supervisors()
                .termination_wait(master)
                .await
        };
        for process in processes {
            if wait.as_ref().copied().unwrap_or(true) {
                failed |= crate::signals::drain(process, deadline).await.is_err();
            } else {
                failed |= process.detach().await.is_err();
            }
        }
        wait?;
        if failed { Err(Error::Process) } else { Ok(()) }
    }

    fn master_name(&self) -> Option<&str> {
        self.ownership
            .as_ref()
            .map(|ownership| ownership.name.as_str())
            .or_else(|| crate::master_names::supervisor_parent(&self.id))
    }
}

/// A queue pool keeps active and terminating workers in the scaling count.
#[derive(Default)]
pub struct ProcessPool {
    workers: Vec<WorkerProcess>,
    terminating: Arc<TerminatingProcesses>,
}
impl ProcessPool {
    pub fn total_process_count(&self) -> usize {
        self.workers.len() + self.terminating.count()
    }
    pub fn active_process_count(&self) -> usize {
        self.workers.len()
    }
}

struct TerminatingWorker {
    process: Option<InvokedProcess>,
    started: Instant,
    grace: Duration,
}

#[derive(Default)]
struct TerminatingProcesses {
    workers: SyncMutex<Vec<TerminatingWorker>>,
    reaper: Mutex<()>,
}

impl TerminatingProcesses {
    fn workers(&self) -> std::sync::MutexGuard<'_, Vec<TerminatingWorker>> {
        self.workers.lock().expect("Horizon 终止进程列表锁中毒")
    }

    fn count(&self) -> usize {
        self.workers().len()
    }

    fn pids(&self) -> Vec<u32> {
        self.workers()
            .iter()
            .filter_map(|worker| worker.process.as_ref().and_then(InvokedProcess::id))
            .collect()
    }

    fn push(&self, process: InvokedProcess, grace: Duration) {
        self.workers().push(TerminatingWorker {
            process: Some(process),
            started: Instant::now(),
            grace,
        });
    }

    async fn take_all(&self) -> Vec<TerminatingWorker> {
        let _reaper = self.reaper.lock().await;
        std::mem::take(&mut *self.workers())
    }

    async fn prune(&self) -> Result<()> {
        let _reaper = self.reaper.lock().await;
        loop {
            let ready = self
                .workers()
                .iter_mut()
                .enumerate()
                .find_map(|(index, worker)| {
                    worker.process.as_ref().filter(|process| {
                        !process.running() || worker.started.elapsed() >= worker.grace
                    })?;
                    Some((index, worker.process.take()?))
                });
            let Some((index, process)) = ready else {
                return Ok(());
            };
            // 等待 OS 回收期间保留进程名额。注册的监听器与直接清理不会接管同一子进程。
            let _entry = ReapingWorker {
                processes: self,
                index,
            };
            if process.running() {
                process.stop(Duration::ZERO).await
            } else {
                process.wait().await
            }
            .map_err(|_| Error::Process)?;
        }
    }
}

struct ReapingWorker<'a> {
    processes: &'a TerminatingProcesses,
    index: usize,
}

impl Drop for ReapingWorker<'_> {
    fn drop(&mut self) {
        self.processes.workers().remove(self.index);
    }
}

async fn dispatch_worker_event(event: impl Event + 'static) {
    if let Err(error) = openrust::support::facades::Event::dispatch(event).await {
        let _ = openrust::support::facades::Log::warning(
            &format!("Horizon Worker 监听器失败: {error}"),
            &Default::default(),
        );
    }
}

#[cfg(test)]
#[path = "../tests/fixtures/terminating_processes.rs"]
mod terminating_tests;
