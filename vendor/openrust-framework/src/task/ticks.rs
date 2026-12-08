use std::{
    fmt,
    future::Future,
    sync::{Arc, Mutex},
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
    condition: Option<Box<dyn Fn(&Host) -> bool + Send + Sync>>,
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
}

#[derive(Default)]
pub(crate) struct Registry(Mutex<Vec<Tick>>);

impl Ticks {
    pub(crate) fn install(self, container: &Container) -> crate::support::ProviderResult {
        container
            .make::<Registry>()?
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(self.entries);
        Ok(())
    }
}

impl Registry {
    pub(crate) fn validate(&self, container: &Container) -> std::result::Result<(), String> {
        let entries = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut names = std::collections::HashSet::new();
        for tick in entries.iter() {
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
            if let Some(service) = (tick.check)(container) {
                return Err(format!("周期任务 {label} 缺少服务 {service}"));
            }
        }
        Ok(())
    }

    pub(crate) async fn run_named(&self, app: &Application, name: &str) -> Result<()> {
        let call = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|tick| tick.name.as_deref() == Some(name))
            .map(|tick| tick.call.clone())
            .unwrap_or_else(|| panic!("没有名为 `{name}` 的周期任务"));
        app.scope(async move {
            let debug = crate::support::facades::Config::get("app.debug")
                .ok()
                .flatten()
                == Some(serde_json::Value::Bool(true));
            match crate::errors::panic::catch(debug, call()).await {
                Ok(result) => result,
                Err(panic) => Err(panic.into_error()),
            }
        })
        .instrument(tracing::info_span!("tick", tick = name))
        .await
    }
}
