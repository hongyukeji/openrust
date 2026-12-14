use std::{
    fmt,
    future::Future,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use futures_util::future::BoxFuture;
use tracing::Instrument as _;

use crate::{
    Result,
    container::Container,
    contracts::container::Container as _,
    foundation::{Application, Host},
};

type Call = Arc<dyn Fn() -> BoxFuture<'static, Result<()>> + Send + Sync>;
type Check = fn(&Container) -> Option<&'static str>;
type Condition = Box<dyn Fn(&Host) -> bool + Send + Sync>;

#[doc(hidden)]
pub trait TickCallback<Args>: Send + Sync + 'static {
    fn call(self: Arc<Self>) -> BoxFuture<'static, Result<()>>;
    fn check(container: &Container) -> Option<&'static str>;
}

macro_rules! callbacks {
    ($($argument:ident),*) => {
        impl<F, Fut, Output, $($argument,)*> TickCallback<($($argument,)*)> for F
        where F: Fn($($argument),*) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = Output> + Send + 'static,
            Output: crate::queue::__JobResult<Output = ()>,
            $($argument: crate::container::__ServiceDependency + Send + 'static,)*
        {
            fn call(self: Arc<Self>) -> BoxFuture<'static, Result<()>> {
                Box::pin(async move { self($(crate::queue::__resolve_dependency::<$argument>().await?),*).await.into_result() })
            }
            fn check(_container: &Container) -> Option<&'static str> {
                $(if !$argument::available(_container) { return Some(std::any::type_name::<$argument>()); })*
                None
            }
        }
    };
}
callbacks!();
callbacks!(A);
callbacks!(A, B);
callbacks!(A, B, C);
callbacks!(A, B, C, D);
callbacks!(A, B, C, D, E);
callbacks!(A, B, C, D, E, G);
callbacks!(A, B, C, D, E, G, H);
callbacks!(A, B, C, D, E, G, H, I);

#[derive(Default, Debug)]
pub struct Ticks {
    entries: Vec<Tick>,
}

pub struct Tick {
    name: Option<String>,
    description: &'static str,
    interval: Duration,
    jitter: Duration,
    immediately: bool,
    run_on_shutdown: bool,
    condition: Option<Condition>,
    call: Call,
    check: Check,
}

impl fmt::Debug for Tick {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Tick")
            .field("name", &self.label())
            .field("interval", &self.interval)
            .field("jitter", &self.jitter)
            .field("immediately", &self.immediately)
            .field("run_on_shutdown", &self.run_on_shutdown)
            .field("condition", &self.condition.is_some())
            .finish_non_exhaustive()
    }
}

impl Ticks {
    /// 在安装前检查本组任务；跨组重名及服务依赖在应用启动时检查。
    pub fn validate(&self) -> std::result::Result<(), String> {
        Self::validate_entries(&self.entries)
    }

    pub fn every<H, Args>(
        &mut self,
        interval: impl Into<crate::time::ZonedDateTimeArithmetic>,
        callback: H,
    ) -> &mut Tick
    where
        H: TickCallback<Args>,
    {
        let callback = Arc::new(callback);
        self.entries.push(Tick {
            name: None,
            description: std::any::type_name::<H>(),
            interval: super::exact_duration(interval),
            jitter: Duration::ZERO,
            immediately: false,
            run_on_shutdown: false,
            condition: None,
            call: Arc::new(move || callback.clone().call()),
            check: H::check,
        });
        self.entries.last_mut().expect("已注册周期任务")
    }
}

impl Tick {
    pub fn name(&mut self, name: impl Into<String>) -> &mut Self {
        self.name = Some(name.into());
        self
    }
    pub fn immediately(&mut self) -> &mut Self {
        self.immediately = true;
        self
    }
    pub fn jitter(&mut self, amount: impl Into<crate::time::ZonedDateTimeArithmetic>) -> &mut Self {
        self.jitter = super::exact_duration(amount);
        self
    }
    pub fn run_on_shutdown(&mut self) -> &mut Self {
        self.run_on_shutdown = true;
        self
    }
    pub fn when(&mut self, condition: impl Fn(&Host) -> bool + Send + Sync + 'static) -> &mut Self {
        self.condition = Some(Box::new(condition));
        self
    }
    fn label(&self) -> &str {
        self.name.as_deref().unwrap_or(self.description)
    }

    fn wait(&self) -> Duration {
        let jitter = u64::try_from(self.jitter.as_nanos()).unwrap_or(u64::MAX);
        if jitter == 0 {
            return self.interval;
        }
        let offset = Duration::from_nanos(fastrand::u64(0..=jitter));
        if fastrand::bool() {
            self.interval.saturating_add(offset)
        } else {
            self.interval.saturating_sub(offset)
        }
    }

    async fn run(&self, app: &Application, host: Option<&Host>) -> Result<()> {
        let label = self.label();
        app.scope(async {
            let debug = crate::support::facades::Config::get("app.debug")
                .ok()
                .flatten()
                == Some(serde_json::Value::Bool(true));
            let operation = async {
                if let Some(host) = host
                    && self
                        .condition
                        .as_ref()
                        .is_some_and(|condition| !condition(host))
                {
                    return Ok(());
                }
                (self.call)().await
            };
            match crate::errors::panic::catch(debug, operation).await {
                Ok(result) => result,
                Err(panic) => Err(panic.into_error()),
            }
        })
        .instrument(tracing::info_span!(
            "tick",
            tick = label,
            sentry.name = label,
            sentry.op = "tick",
        ))
        .await
    }

    async fn run_and_report(&self, app: &Application, host: &Host) {
        if let Err(error) = self.run(app, Some(host)).await {
            app.scope(crate::foundation::exceptions::report_async(error))
                .await;
        }
    }
}

#[derive(Default)]
pub(crate) struct Registry {
    entries: Mutex<Vec<Arc<Tick>>>,
    host: OnceLock<Host>,
    finished: AtomicBool,
}

impl Ticks {
    pub(crate) fn install(self, container: &Container) -> crate::support::ProviderResult {
        container
            .make::<Registry>()?
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(self.entries.into_iter().map(Arc::new));
        Ok(())
    }
}

impl Registry {
    pub(crate) fn validate(&self, container: &Container) -> std::result::Result<(), String> {
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ticks::validate_entries(entries.iter().map(Arc::as_ref))?;
        for tick in entries.iter() {
            if let Some(service) = (tick.check)(container) {
                return Err(format!("周期任务 {} 缺少服务 {service}", tick.label()));
            }
        }
        Ok(())
    }
}

impl Ticks {
    fn validate_entries<'a>(
        entries: impl IntoIterator<Item = &'a Tick>,
    ) -> std::result::Result<(), String> {
        let mut names = std::collections::HashSet::new();
        for tick in entries {
            let label = tick.label();
            if tick.interval.is_zero() {
                return Err(format!("周期任务 {label} 的间隔必须大于零"));
            }
            if tick.jitter >= tick.interval {
                return Err(format!("周期任务 {label} 的抖动必须短于间隔"));
            }
            if let Some(name) = &tick.name {
                if name.is_empty() {
                    return Err("周期任务名称不能为空".into());
                }
                if !names.insert(name) {
                    return Err(format!("重复周期任务名称 {name}"));
                }
            }
        }
        Ok(())
    }
}

impl Registry {
    pub(crate) async fn run_named(&self, app: &Application, name: &str) -> Result<()> {
        let tick = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|tick| tick.name.as_deref() == Some(name))
            .cloned()
            .unwrap_or_else(|| panic!("没有名为 `{name}` 的周期任务"));
        tick.run(app, None).await
    }

    pub(crate) fn host(&self) -> Option<&Host> {
        self.host.get()
    }

    pub(crate) fn start(&self, app: &Application, host: Host) {
        if self.host.set(host.clone()).is_err() {
            return;
        }
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        for tick in entries {
            let app = app.share();
            let host = host.clone();
            tokio::spawn(async move {
                let tasks = app.background_tasks();
                let mut wait = if tick.immediately {
                    Duration::ZERO
                } else {
                    tick.wait()
                };
                loop {
                    tokio::select! { biased; _ = tasks.stopping() => break, _ = tokio::time::sleep(wait) => {} }
                    let Some(work) = tasks.admit(false) else {
                        break;
                    };
                    tasks.run(work, tick.run_and_report(&app, &host)).await;
                    wait = tick.wait();
                }
            });
        }
    }

    pub(crate) async fn finish(&self, app: &Application) {
        let Some(host) = self.host.get() else {
            return;
        };
        if self.finished.swap(true, Ordering::AcqRel) {
            return;
        }
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let tasks = app.background_tasks();
        let last = futures_util::future::join_all(
            entries
                .iter()
                .filter(|tick| tick.run_on_shutdown)
                .map(|tick| tick.run_and_report(app, host)),
        );
        tokio::select! { biased; _ = tasks.cancelled() => {}, _ = last => {} }
    }
}
