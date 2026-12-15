use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
};

use serde::Deserialize;
use serde_json::Value;

use crate::contracts::{config::Repository, log::Logger as LoggerContract};

use super::{
    Formatter, Level, LogContext, LogError, LogResult, Logger, Processor, RecordHandler,
    logger::Emergency,
    rotating::{Period, RotatingFile},
    sink::{FileOptions, Handler, Handlers},
    syslog,
};

const DEFAULT_FILE: &str = "storage/logs/app.log";
const MAX_STACK_DEPTH: usize = 32;
type Factory = dyn Fn(&LogManager, &Value) -> LogResult<Arc<dyn LoggerContract>> + Send + Sync;
type Registry<T> = Mutex<HashMap<String, Arc<T>>>;
type ComponentFactory<T> = dyn Fn(&Value) -> LogResult<Arc<T>> + Send + Sync;
type FormattableFactory =
    dyn Fn(&Value) -> LogResult<Arc<dyn super::FormattableHandler>> + Send + Sync;
enum HandlerFactory {
    Callback(Arc<ComponentFactory<RecordHandler>>),
    Formattable(Arc<FormattableFactory>),
}
type Tap = dyn Fn(&mut Logger, &[&str]) -> LogResult<()> + Send + Sync;
type ChannelParts = (Handlers, bool, Vec<Arc<Processor>>);

thread_local! {
    static ACTIVE_FACTORIES: RefCell<Vec<(usize, usize, String)>> = const { RefCell::new(Vec::new()) };
}

struct FactoryCall;

impl FactoryCall {
    fn enter<T: ?Sized>(manager: &LogManager, name: &str, factory: &Arc<T>) -> LogResult<Self> {
        Self::enter_key(
            std::ptr::from_ref(manager).addr(),
            Arc::as_ptr(factory).addr(),
            name,
        )
    }
    fn enter_key(manager: usize, factory: usize, name: &str) -> LogResult<Self> {
        let key = (manager, factory, name.to_owned());
        ACTIVE_FACTORIES.with_borrow_mut(|active| {
            if active.len() >= MAX_STACK_DEPTH || active.contains(&key) {
                return Err(LogError::CyclicStack);
            }
            active.push(key);
            Ok(Self)
        })
    }
}

impl Drop for FactoryCall {
    fn drop(&mut self) {
        ACTIVE_FACTORIES.with_borrow_mut(|active| {
            active.pop();
        });
    }
}

/// A named channel or a resolved on-demand logger in a temporary stack.
#[derive(Clone, Copy)]
pub enum StackChannel<'a> {
    Named(&'a str),
    Logger(&'a Logger),
}

/// Resolves the application's named log channels and stacks.
pub struct LogManager {
    config: Arc<dyn Repository>,
    root: PathBuf,
    paths: Option<Arc<crate::foundation::Paths>>,
    context_owner: Weak<crate::container::Container>,
    channels: Mutex<ChannelDirectory>,
    tracing_revision: std::sync::atomic::AtomicU64,
    context_fallback: Arc<super::channel_context::ChannelContext>,
    drivers: Registry<Factory>,
    factories: Registry<Factory>,
    formatters: Registry<ComponentFactory<Formatter>>,
    processors: Registry<ComponentFactory<Processor>>,
    taps: Registry<Tap>,
    handlers: Registry<HandlerFactory>,
    listeners: Arc<super::events::Listeners>,
}

#[derive(Default)]
struct ChannelDirectory {
    generation: u64,
    entries: HashMap<String, Arc<Logger>>,
    members: HashMap<String, Vec<String>>,
}

impl LogManager {
    fn channel_context(&self) -> Arc<super::channel_context::ChannelContext> {
        use crate::contracts::container::Container as _;
        self.context_owner
            .upgrade()
            .and_then(|owner| owner.make().ok())
            .unwrap_or_else(|| self.context_fallback.clone())
    }
    pub fn with_context(&self, context: LogContext) -> LogResult<Arc<Logger>> {
        let channel = self.channel(None)?;
        channel.with_context(context);
        Ok(channel)
    }
    pub fn without_context(&self, keys: Option<&[&str]>) -> &Self {
        let channels: Vec<_> = self
            .channels
            .lock()
            .expect("日志频道锁中毒")
            .entries
            .values()
            .cloned()
            .collect();
        for channel in channels {
            channel.without_context(keys);
        }
        self
    }
    pub fn share_context(&self, context: LogContext) -> &Self {
        let channels: Vec<_> = self
            .channels
            .lock()
            .expect("日志频道锁中毒")
            .entries
            .values()
            .cloned()
            .collect();
        for channel in channels {
            channel.with_context(context.clone());
        }
        let state = self.channel_context();
        let mut fields = state.0.lock().expect("日志上下文锁中毒");
        for (_, channel) in fields.channels.values_mut() {
            channel.extend(context.clone());
        }
        fields.shared.extend(context);
        self
    }
    pub fn shared_context(&self) -> LogContext {
        self.channel_context()
            .0
            .lock()
            .expect("日志上下文锁中毒")
            .shared
            .clone()
    }
    pub fn flush_shared_context(&self) -> &Self {
        self.channel_context()
            .0
            .lock()
            .expect("日志上下文锁中毒")
            .shared
            .clear();
        self
    }

    pub fn new(config: Arc<dyn Repository>, root: impl Into<PathBuf>) -> Self {
        Self {
            config,
            root: root.into(),
            paths: None,
            context_owner: Weak::new(),
            channels: Mutex::default(),
            tracing_revision: std::sync::atomic::AtomicU64::new(0),
            context_fallback: Arc::default(),
            drivers: Mutex::default(),
            factories: Mutex::default(),
            formatters: Mutex::default(),
            processors: Mutex::default(),
            taps: Mutex::default(),
            handlers: Mutex::default(),
            listeners: Arc::default(),
        }
    }

    pub(super) fn with_paths(mut self, paths: Arc<crate::foundation::Paths>) -> Self {
        self.paths = Some(paths);
        self
    }

    pub(super) fn with_context_owner(mut self, owner: Weak<crate::container::Container>) -> Self {
        self.context_owner = owner;
        self
    }

    /// Registers a named driver. Existing cached channels retain their current driver.
    pub(super) fn with_listeners(mut self, listeners: Arc<super::events::Listeners>) -> Self {
        self.listeners = listeners;
        self
    }

    pub fn extend(
        &self,
        driver: impl Into<String>,
        factory: impl Fn(&Self, &Value) -> LogResult<Arc<dyn LoggerContract>> + Send + Sync + 'static,
    ) {
        register(&self.drivers, driver.into(), Arc::new(factory));
    }

    /// Registers a compiled factory referenced by a custom channel's `via` option.
    pub fn register_factory(
        &self,
        via: impl Into<String>,
        factory: impl Fn(&Self, &Value) -> LogResult<Arc<dyn LoggerContract>> + Send + Sync + 'static,
    ) {
        register(&self.factories, via.into(), Arc::new(factory));
    }

    /// Registers a compiled formatter factory for a channel's formatter and formatter_with.
    pub fn register_formatter(
        &self,
        name: impl Into<String>,
        factory: impl Fn(&Value) -> LogResult<Arc<Formatter>> + Send + Sync + 'static,
    ) {
        register(&self.formatters, name.into(), Arc::new(factory));
    }

    /// Registers a compiled processor factory referenced by a channel's processors array.
    pub fn register_processor(
        &self,
        name: impl Into<String>,
        factory: impl Fn(&Value) -> LogResult<Arc<Processor>> + Send + Sync + 'static,
    ) {
        register(&self.processors, name.into(), Arc::new(factory));
    }

    /// Registers a logger customization referenced by a channel's tap list.
    pub fn register_tap(
        &self,
        name: impl Into<String>,
        tap: impl Fn(&mut Logger, &[&str]) -> LogResult<()> + Send + Sync + 'static,
    ) {
        register(&self.taps, name.into(), Arc::new(tap));
    }

    /// Registers a compiled handler factory referenced by a monolog channel.
    pub fn register_handler(
        &self,
        name: impl Into<String>,
        factory: impl Fn(&Value) -> LogResult<Arc<RecordHandler>> + Send + Sync + 'static,
    ) {
        register(
            &self.handlers,
            name.into(),
            Arc::new(HandlerFactory::Callback(Arc::new(factory))),
        );
    }

    /// 注册具有自带格式器的处理器类型；仅显式default时读取该格式器。
    pub fn register_formattable_handler(
        &self,
        name: impl Into<String>,
        factory: impl Fn(&Value) -> LogResult<Arc<dyn super::FormattableHandler>>
        + Send
        + Sync
        + 'static,
    ) {
        register(
            &self.handlers,
            name.into(),
            Arc::new(HandlerFactory::Formattable(Arc::new(factory))),
        );
    }

    /// Resolves an on-demand channel from explicit settings without caching it by name.
    pub fn build(&self, config: &Value) -> LogResult<Arc<Logger>> {
        self.resolve(|resolution| {
            resolution.ancestors.push("ondemand".to_owned());
            let logger = resolution.build("ondemand", config);
            Ok(resolution.or_emergency(logger))
        })
    }

    /// 刷新已打开的输出；不在持有通道缓存锁时执行 I/O。
    pub fn flush(&self) -> LogResult<()> {
        let loggers: Vec<_> = self
            .channels
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entries
            .values()
            .cloned()
            .collect();
        let mut result = Ok(());
        for logger in loggers {
            if let Some(handlers) = &logger.native.handlers {
                for handler in handlers.iter() {
                    result = result.and(handler.flush());
                }
            }
        }
        result.map_err(LogError::from)
    }

    pub(crate) fn log_tracing(
        &self,
        level: Level,
        message: &str,
        context: &LogContext,
        filters: Vec<Arc<crate::config::LogLevel>>,
    ) -> LogResult<()> {
        self.channel(None)?
            .log_tracing(level, message, context, filters)
    }

    pub fn get_default_driver(&self) -> Option<String> {
        match self.config.get("logging.default") {
            Some(Value::String(name)) => Some(name),
            None if !self.config.has("logging") => Some("stack".to_owned()),
            _ => None,
        }
    }

    pub fn set_default_driver(&self, name: &str) -> Result<(), crate::config::ConfigError> {
        self.config
            .set("logging.default", Value::String(name.to_owned()))?;
        self.tracing_revision
            .fetch_add(1, std::sync::atomic::Ordering::Release);
        Ok(())
    }

    pub(crate) fn tracing_revision(&self) -> u64 {
        self.tracing_revision
            .load(std::sync::atomic::Ordering::Acquire)
    }

    /// 解析默认通道并返回其实际原生日志器句柄。
    pub fn get_logger(&self) -> LogResult<Arc<super::NativeLogger>> {
        Ok(self.channel(None)?.get_logger())
    }

    /// 返回已解析通道的快照，不触发尚未使用通道的解析。
    pub fn get_channels(&self) -> HashMap<String, Arc<Logger>> {
        self.channels
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entries
            .clone()
    }

    pub fn forget_channel(&self, name: Option<&str>) {
        let Some(name) = self.channel_name(name) else {
            return;
        };
        let mut channels = self
            .channels
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        channels.generation = channels.generation.wrapping_add(1);
        // 栈展开后持有旧处理器，必须按构建时的成员关系逐层失效。
        let mut pending = vec![name.trim().to_owned()];
        let mut removed = Vec::new();
        while let Some(child) = pending.pop() {
            if let Some(logger) = channels.entries.remove(&child) {
                removed.push(logger);
            }
            channels.members.remove(&child);
            channels.members.retain(|parent, members| {
                if members.contains(&child) {
                    pending.push(parent.clone());
                    false
                } else {
                    true
                }
            });
        }
        drop(channels);
        self.tracing_revision
            .fetch_add(1, std::sync::atomic::Ordering::Release);
        drop(removed);
    }

    fn channel_name(&self, name: Option<&str>) -> Option<String> {
        name.map(str::to_owned)
            .or_else(|| self.get_default_driver())
            .or_else(|| {
                (self.config.get("app.env").as_ref().and_then(Value::as_str) == Some("testing"))
                    .then(|| "null".to_owned())
            })
    }

    pub fn driver(&self, name: Option<&str>) -> LogResult<Arc<Logger>> {
        self.channel(name)
    }

    // 订阅器安装早于 Provider 启动，不能在这里提前构造自定义日志器。
    pub(crate) fn tracing_levels(
        &self,
        fallback: crate::config::LogLevel,
    ) -> Vec<crate::config::LogLevel> {
        let fallback = self
            .config
            .get("logging.level")
            .and_then(|value| value.as_str()?.parse().ok())
            .unwrap_or(fallback);
        let settings = self.settings();
        let mut pending = Vec::from_iter(self.channel_name(None));
        let mut visited = std::collections::HashSet::new();
        let mut levels = Vec::new();
        while let Some(name) = pending.pop() {
            let name = name.trim();
            if !visited.insert(name.to_owned()) {
                continue;
            }
            let channel = &settings.config[name];
            if channel["driver"] == "stack" {
                if let Ok(children) = Channels::deserialize(&channel["channels"]) {
                    pending.extend(children.names().map(str::to_owned));
                }
                continue;
            }
            let level = channel["level"]
                .as_str()
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(|| fallback.clone());
            if !levels.contains(&level) {
                levels.push(level);
            }
        }
        if levels.is_empty() {
            levels.push(fallback);
        }
        levels
    }

    pub fn channel(&self, name: Option<&str>) -> LogResult<Arc<Logger>> {
        let name = self.channel_name(name);
        let name = name.as_deref().map(str::trim);
        if let Some(logger) = name.and_then(|name| {
            self.channels
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .entries
                .get(name)
                .cloned()
        }) {
            return Ok(logger);
        }
        self.resolve(|resolution| {
            let channel = name
                .ok_or(LogError::InvalidConfiguration)
                .and_then(|name| resolution.channel(name));
            Ok(resolution.or_emergency(channel))
        })
    }

    /// Creates a stack without inserting it into the named-channel cache.
    pub fn stack(&self, names: &[&str], name: Option<&str>) -> LogResult<Arc<Logger>> {
        self.stack_items(names.iter().copied().map(StackChannel::Named), name)
    }

    /// Creates a stack of named channels and existing loggers.
    pub fn stack_channels(
        &self,
        channels: &[StackChannel<'_>],
        name: Option<&str>,
    ) -> LogResult<Arc<Logger>> {
        self.stack_items(channels.iter().copied(), name)
    }

    fn stack_items<'a>(
        &self,
        channels: impl Iterator<Item = StackChannel<'a>>,
        name: Option<&str>,
    ) -> LogResult<Arc<Logger>> {
        self.resolve(|resolution| {
            let (handlers, replace_placeholders, processors) = resolution.stack(channels, false)?;
            Ok(Arc::new(Logger {
                native: Arc::new(super::NativeLogger {
                    name: name.unwrap_or(&resolution.settings.environment).to_owned(),
                    handlers: Some(handlers),
                    replace_placeholders,
                    processors,
                    emergency: resolution.settings.emergency.clone(),
                }),
                context_owner: resolution.settings.context_owner.clone(),
                context_fallback: self.context_fallback.clone(),
                context_identity: Arc::new(()),
                listeners: self.listeners.clone(),
            }))
        })
    }

    fn resolve(
        &self,
        build: impl FnOnce(&mut Resolution<'_, '_>) -> LogResult<Arc<Logger>>,
    ) -> LogResult<Arc<Logger>> {
        let generation = self
            .channels
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .generation;
        let settings = self.settings();
        let mut diagnostics = Vec::new();
        let result = build(&mut Resolution {
            manager: self,
            generation,
            diagnostics: &mut diagnostics,
            settings: &settings,
            ancestors: Vec::new(),
            members: Vec::new(),
        });
        report(&settings.emergency, &diagnostics)?;
        result
    }

    pub fn log(&self, level: Level, message: &str, context: &LogContext) -> LogResult<()> {
        self.channel(None)?.log(level, message, context)
    }

    /// Writes through the default channel and awaits request-aware observers.
    pub async fn log_with_request(
        &self,
        request: &mut crate::http::Request,
        level: Level,
        message: &str,
        context: &LogContext,
    ) -> LogResult<()> {
        self.channel(None)?
            .log_with_request(request, level, message, context)
            .await
    }

    /// Registers a synchronous snapshot observer and its asynchronous request counterpart.
    pub fn listen_for_request(
        &self,
        synchronous: impl Fn(&super::events::MessageLogged) -> LogResult<()> + Send + Sync + 'static,
        request: Arc<super::events::RequestListener>,
    ) -> LogResult<()> {
        self.channel(None)?;
        self.listeners.listen_for_request(synchronous, request);
        Ok(())
    }

    /// Registers an application-wide observer using synchronous log boundary.
    pub fn listen(
        &self,
        listener: impl Fn(&super::events::MessageLogged) -> LogResult<()> + Send + Sync + 'static,
    ) -> LogResult<()> {
        self.channel(None)?.listen(listener);
        Ok(())
    }

    pub fn log_exception<E: std::error::Error + Send + Sync + 'static>(
        &self,
        level: Level,
        message: &str,
        error: &E,
        context: &LogContext,
    ) -> LogResult<()> {
        self.channel(None)?
            .log_exception(level, message, error, context)
    }

    log_methods!(self);

    fn settings(&self) -> Settings<'_> {
        let default_file = self.paths.as_ref().map_or_else(
            || PathBuf::from(DEFAULT_FILE),
            |paths| paths.storage_path("logs/app.log"),
        );
        let config = self
            .config
            .get("logging.channels")
            .unwrap_or_else(|| default_channels(default_file.to_str()));
        let path = config["emergency"]["path"]
            .as_str()
            .filter(|path| !path.is_empty())
            .map_or_else(
                || {
                    self.paths.as_ref().map_or_else(
                        || self.root.join(DEFAULT_FILE),
                        |paths| paths.storage_path("logs/app.log"),
                    )
                },
                |path| self.root.join(path),
            );
        let emergency = Arc::new(Emergency {
            listeners: self.listeners.clone(),
            handlers: [Arc::new(Handler::file(
                path,
                None,
                false,
                Level::Debug,
                true,
            ))]
            .into(),
        });
        Settings {
            config,
            context_owner: &self.context_owner,
            context_fallback: &self.context_fallback,
            root: &self.root,
            environment: self
                .config
                .get("app.env")
                .and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_else(|| "production".to_owned()),
            emergency,
            listeners: &self.listeners,
        }
    }
}

impl crate::contracts::log::Logger for LogManager {
    fn log(&self, level: Level, message: &str, context: &LogContext) -> LogResult<()> {
        Self::log(self, level, message, context)
    }
    fn log_with_exception_for_request<'a>(
        &'a self,
        request: &'a mut crate::http::Request,
        level: Level,
        message: &'a str,
        context: &'a LogContext,
        exception: &'a Value,
    ) -> crate::http::HttpFuture<'a, LogResult<()>> {
        Box::pin(async move {
            self.channel(None)?
                .log_with_exception_for_request(request, level, message, context, exception)
                .await
        })
    }

    fn log_with_exception(
        &self,
        level: Level,
        message: &str,
        context: &LogContext,
        extra: Option<&LogContext>,
        exception: &Value,
    ) -> LogResult<()> {
        self.channel(None)?
            .log_with_exception(level, message, context, extra, exception)
    }
    fn log_with_context(
        &self,
        level: Level,
        message: &str,
        context: &LogContext,
        extra: &LogContext,
    ) -> LogResult<()> {
        self.channel(None)?
            .log_with_context(level, message, context, extra)
    }
}

struct Settings<'a> {
    config: Value,
    context_owner: &'a Weak<crate::container::Container>,
    context_fallback: &'a Arc<super::channel_context::ChannelContext>,
    root: &'a std::path::Path,
    environment: String,
    emergency: Arc<Emergency>,
    listeners: &'a Arc<super::events::Listeners>,
}

impl Settings<'_> {
    fn fallback(&self) -> Arc<Logger> {
        Arc::new(Logger {
            native: Arc::new(super::NativeLogger {
                name: "emergency".to_owned(),
                handlers: None,
                replace_placeholders: false,
                processors: Vec::new(),
                emergency: self.emergency.clone(),
            }),
            context_owner: self.context_owner.clone(),
            context_fallback: self.context_fallback.clone(),
            context_identity: Arc::new(()),
            listeners: self.listeners.clone(),
        })
    }
}

struct Resolution<'a, 'settings> {
    manager: &'a LogManager,
    generation: u64,
    diagnostics: &'a mut Vec<LogError>,
    settings: &'a Settings<'settings>,
    ancestors: Vec<String>,
    members: Vec<String>,
}

impl Resolution<'_, '_> {
    fn channel(&mut self, name: &str) -> LogResult<Arc<Logger>> {
        if self.ancestors.len() >= MAX_STACK_DEPTH
            || self.ancestors.iter().any(|parent| parent == name)
        {
            return Err(LogError::CyclicStack);
        }
        {
            let channels = self
                .manager
                .channels
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if channels.generation == self.generation
                && let Some(logger) = channels.entries.get(name)
            {
                return Ok(logger.clone());
            }
        }
        let config = self
            .settings
            .config
            .get(name)
            .ok_or_else(|| LogError::UnknownChannel(name.to_owned()))?;
        self.ancestors.push(name.to_owned());
        let parent_members = std::mem::take(&mut self.members);
        let built = self.build(name, config);
        let members = std::mem::replace(&mut self.members, parent_members);
        self.ancestors.pop();
        let logger = built?;
        let mut channels = self
            .manager
            .channels
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if channels.generation != self.generation {
            return Ok(logger);
        }
        if let Some(cached) = channels.entries.get(name) {
            return Ok(cached.clone());
        }
        if !members.is_empty() {
            channels.members.insert(name.to_owned(), members);
        }
        channels.entries.insert(name.to_owned(), logger.clone());
        Ok(logger)
    }

    fn or_emergency(&mut self, logger: LogResult<Arc<Logger>>) -> Arc<Logger> {
        match logger {
            Ok(logger) => logger,
            Err(error) => {
                self.diagnostics.push(error);
                self.settings.fallback()
            }
        }
    }

    fn build(&mut self, name: &str, config: &Value) -> LogResult<Arc<Logger>> {
        let options: Options =
            Options::deserialize(config).map_err(|_| LogError::InvalidConfiguration)?;
        let (handlers, replace_placeholders, stack_processors) =
            self.handlers(name, &options, config)?;
        let mut processors = options
            .processors
            .iter()
            .map(|processor| {
                let (key, arguments) = processor.parts();
                if let Some(factory) = find(&self.manager.processors, key) {
                    let _call = FactoryCall::enter(self.manager, name, &factory)?;
                    factory(arguments).map_err(|_| LogError::FactoryFailed)
                } else {
                    super::processors::builtin(key, arguments)?
                        .ok_or(LogError::InvalidConfiguration)
                }
            })
            .collect::<LogResult<Vec<_>>>()?;
        processors.extend(stack_processors);
        let mut logger = Logger {
            native: Arc::new(super::NativeLogger {
                name: options
                    .name
                    .unwrap_or_else(|| self.settings.environment.clone()),
                handlers: Some(handlers),
                replace_placeholders,
                processors,
                emergency: self.settings.emergency.clone(),
            }),
            context_owner: self.settings.context_owner.clone(),
            context_fallback: self.manager.context_fallback.clone(),
            context_identity: Arc::new(()),
            listeners: self.settings.listeners.clone(),
        };
        if let Some(key) = options.formatter.as_deref().filter(|key| *key != "default") {
            let formatter = match find(&self.manager.formatters, key) {
                Some(factory) => {
                    let _call = FactoryCall::enter(self.manager, name, &factory)?;
                    factory(&options.formatter_with).map_err(|_| LogError::FactoryFailed)?
                }
                None if key == "json" => super::json::formatter(&options.formatter_with)?,
                None => super::formatters::builtin(key, &options.formatter_with)?
                    .ok_or(LogError::InvalidConfiguration)?,
            };
            logger.set_formatter(formatter);
        }
        for entry in options.tap {
            let (key, arguments) = entry.split_once(':').unwrap_or((&entry, ""));
            let tap = find(&self.manager.taps, key).ok_or(LogError::InvalidConfiguration)?;
            let _call = FactoryCall::enter(self.manager, name, &tap)?;
            tap(&mut logger, &arguments.split(',').collect::<Vec<_>>())
                .map_err(|_| LogError::FactoryFailed)?;
        }
        Ok(Arc::new(logger))
    }

    fn handlers(
        &mut self,
        name: &str,
        options: &Options,
        config: &Value,
    ) -> LogResult<ChannelParts> {
        let default_level = self.manager.config.get("logging.level");
        let raw = options
            .level
            .as_deref()
            .or_else(|| default_level.as_ref().and_then(Value::as_str))
            .unwrap_or("debug");
        let directive = raw
            .parse::<crate::config::LogLevel>()
            .map_err(|_| LogError::InvalidConfiguration)?;
        let threshold = options.level.as_deref().and_then(|s| Level::parse(s).ok());
        let level = threshold.unwrap_or(Level::Debug);
        let filtered = |handler| Handler::Filtered {
            writer: super::writer::Writer::default(),
            targets: (threshold.is_none() && options.level.is_some())
                .then(|| directive.static_targets()),
            directive,
            handler: Arc::new(handler),
        };
        let factory = find(&self.manager.drivers, &options.driver).or_else(|| {
            if options.driver == "custom" {
                options
                    .via
                    .as_deref()
                    .and_then(|via| find(&self.manager.factories, via))
            } else {
                None
            }
        });
        if let Some(factory) = factory {
            let _call = FactoryCall::enter(self.manager, name, &factory)?;
            let logger = factory(self.manager, config).map_err(|_| LogError::FactoryFailed)?;
            let handler = Handler::Custom {
                logger,
                level,
                bubble: options.bubble,
            };
            return Ok((
                [Arc::new(filtered(handler))].into(),
                options.replace_placeholders,
                Vec::new(),
            ));
        }
        let driver: Driver =
            Driver::deserialize(config).map_err(|_| LogError::InvalidConfiguration)?;
        if let Driver::Stack {
            channels,
            ignore_exceptions,
        } = &driver
        {
            return self.stack(
                channels.names().map(StackChannel::Named),
                *ignore_exceptions,
            );
        }
        let own_line_format = match &driver {
            Driver::Single(_)
            | Driver::Daily { .. }
            | Driver::Monthly { .. }
            | Driver::Slack
            | Driver::Errorlog { .. }
            | Driver::Stderr => Some(None),
            Driver::Syslog { .. } | Driver::Papertrail => {
                Some(Some("%channel%.%level_name%: %message% %context% %extra%"))
            }
            _ => None,
        };
        let handler = match driver {
            Driver::Single(file) => {
                let options_file = file.options(self.settings.root)?;
                Handler::file(
                    options_file.path,
                    options_file.permission,
                    options_file.locking,
                    level,
                    options.bubble,
                )
            }
            Driver::Daily {
                file,
                max_files,
                days,
            } => self.rotating(
                file,
                Period::Daily,
                max_files.or(days).unwrap_or(7),
                level,
                options.bubble,
            )?,
            Driver::Monthly { file, max_files } => self.rotating(
                file,
                Period::Monthly,
                max_files.unwrap_or(3),
                level,
                options.bubble,
            )?,
            Driver::Slack => Handler::Registered {
                write: super::slack::writer(
                    config,
                    self.manager
                        .config
                        .get("app.name")
                        .as_ref()
                        .and_then(Value::as_str)
                        .unwrap_or("Application"),
                )?,
                level,
                bubble: options.bubble,
            },
            Driver::Papertrail => Handler::Registered {
                write: super::syslog_udp::writer(
                    config,
                    self.settings.root,
                    self.manager
                        .config
                        .get("app.name")
                        .as_ref()
                        .and_then(Value::as_str)
                        .unwrap_or("main"),
                )?,
                level,
                bubble: options.bubble,
            },
            Driver::Errorlog { r#type } => {
                // 原生进程没有SAPI错误日志；两种运行期输出模式均写标准错误。
                if !matches!(r#type.unwrap_or(0), 0 | 4) {
                    return Err(LogError::InvalidConfiguration);
                }
                Handler::Errorlog { level }
            }
            Driver::Stderr => Handler::Stderr {
                level,
                bubble: options.bubble,
            },
            Driver::Syslog { facility, socket } => {
                let ident = self
                    .manager
                    .config
                    .get("app.name")
                    .and_then(|name| {
                        name.as_str()
                            .map(|name| crate::support::Str::snake(name, "-"))
                    })
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| self.settings.environment.clone());
                let socket = socket.map(|path| self.settings.root.join(path));
                let facility = facility.unwrap_or(syslog::Facility::Number(8)).priority()?;
                Handler::Registered {
                    write: syslog::writer(socket, ident, facility)?,
                    level,
                    bubble: options.bubble,
                }
            }
            Driver::Null => Handler::Null(level),
            Driver::Monolog {
                handler,
                with,
                handler_with,
            } => self.handler(name, options, &handler, with, handler_with)?,
            Driver::Stack { .. } => unreachable!("stack handled before leaf drivers"),
        };
        let handler = if options.formatter.as_deref() == Some("default") {
            if let Some(format) = own_line_format {
                with_line_formatter(handler, format)
            } else {
                handler
            }
        } else {
            handler
        };
        let handler = match options.action_level.as_deref() {
            Some(level) => handler.buffered(Level::parse(level)?, options.stop_buffering),
            None => handler,
        };
        Ok((
            [Arc::new(filtered(handler))].into(),
            options.replace_placeholders,
            Vec::new(),
        ))
    }

    fn handler(
        &self,
        channel: &str,
        options: &Options,
        name: &str,
        with: LogContext,
        handler_with: LogContext,
    ) -> LogResult<Handler> {
        let mut arguments = LogContext::from_iter([(
            "level".into(),
            Value::String(options.level.as_deref().unwrap_or("debug").to_owned()),
        )]);
        arguments.extend(with);
        arguments.extend(handler_with);
        let arguments = Value::Object(arguments);
        let options_handler =
            HandlerOptions::deserialize(&arguments).map_err(|_| LogError::InvalidConfiguration)?;
        let level = Level::parse(&options_handler.level)?;
        let bubble = options_handler.bubble.unwrap_or(options.bubble);
        if let Some(factory) = find(&self.manager.handlers, name) {
            let _call = FactoryCall::enter(self.manager, channel, &factory)?;
            let own = options.formatter.as_deref() == Some("default");
            let (write, formatter): (Arc<RecordHandler>, Option<Arc<Formatter>>) =
                match factory.as_ref() {
                    HandlerFactory::Callback(factory) => (
                        factory(&arguments).map_err(|_| LogError::FactoryFailed)?,
                        None,
                    ),
                    HandlerFactory::Formattable(factory) => {
                        let handler = factory(&arguments).map_err(|_| LogError::FactoryFailed)?;
                        let formatter = own.then(|| {
                            lazy_handler_formatter(
                                std::ptr::from_ref(self.manager).addr(),
                                channel.to_owned(),
                                handler.clone(),
                            )
                        });
                        (
                            Arc::new(move |record, formatted| handler.write(record, formatted)),
                            formatter,
                        )
                    }
                };
            let handler = Handler::Registered {
                write,
                level,
                bubble,
            };
            return Ok(if let Some(formatter) = formatter {
                Handler::Formatted {
                    handler: Arc::new(handler),
                    formatter,
                }
            } else if own {
                with_line_formatter(handler, None)
            } else {
                handler
            });
        }
        if name == "browser_console" {
            let handler = Handler::Registered {
                write: super::browser::writer(self.manager.context_owner.clone())?,
                level,
                bubble,
            };
            return Ok(
                if options
                    .formatter
                    .as_deref()
                    .is_some_and(|name| name == "default")
                {
                    Handler::Formatted {
                        handler: Arc::new(handler),
                        formatter: super::browser::default_formatter(),
                    }
                } else {
                    handler
                },
            );
        }
        if name == "syslog_udp" {
            let handler = Handler::Registered {
                write: super::syslog_udp::writer(
                    &arguments,
                    self.settings.root,
                    self.manager
                        .config
                        .get("app.name")
                        .as_ref()
                        .and_then(Value::as_str)
                        .unwrap_or("main"),
                )?,
                level,
                bubble,
            };
            return Ok(if options.formatter.as_deref() == Some("default") {
                with_line_formatter(
                    handler,
                    Some("%channel%.%level_name%: %message% %context% %extra%"),
                )
            } else {
                handler
            });
        }
        if name != "stream" {
            return Err(LogError::InvalidConfiguration);
        }
        let file =
            FileConfig::deserialize(&arguments).map_err(|_| LogError::InvalidConfiguration)?;
        let handler = match file.path.as_str() {
            "stderr" | "php://stderr" => Handler::Stderr { level, bubble },
            "stdout" | "php://stdout" => Handler::Stdout { level, bubble },
            _ => {
                let file = file.options(self.settings.root)?;
                Handler::file(file.path, file.permission, file.locking, level, bubble)
            }
        };
        Ok(if options.formatter.as_deref() == Some("default") {
            with_line_formatter(handler, None)
        } else {
            handler
        })
    }

    fn rotating(
        &self,
        file: FileConfig,
        period: Period,
        max_files: usize,
        level: Level,
        bubble: bool,
    ) -> LogResult<Handler> {
        let file = RotatingFile::new(file.options(self.settings.root)?, period, max_files)
            .ok_or(LogError::InvalidConfiguration)?;
        Ok(Handler::Rotating {
            file,
            level,
            bubble,
        })
    }

    fn stack<'a>(
        &mut self,
        channels: impl Iterator<Item = StackChannel<'a>>,
        ignore: bool,
    ) -> LogResult<ChannelParts> {
        let mut handlers = Vec::new();
        let mut replace_placeholders = false;
        let mut processors = Vec::new();
        for member in channels {
            let resolved;
            let logger = match member {
                StackChannel::Logger(logger) => logger,
                StackChannel::Named(name) => {
                    let name = name.trim();
                    self.members.push(name.to_owned());
                    let channel = self.channel(name);
                    if matches!(channel, Err(LogError::CyclicStack)) {
                        return Err(LogError::CyclicStack);
                    }
                    resolved = self.or_emergency(channel);
                    &resolved
                }
            };
            handlers.extend(
                logger
                    .native
                    .handlers
                    .as_deref()
                    .unwrap_or(&logger.native.emergency.handlers)
                    .iter()
                    .cloned(),
            );
            replace_placeholders |= logger.native.replace_placeholders;
            processors.extend(logger.native.processors.iter().cloned());
        }
        let handlers = if ignore {
            [Arc::new(Handler::IgnoreFailures(handlers.into()))].into()
        } else {
            handlers.into()
        };
        Ok((handlers, replace_placeholders, processors))
    }
}

fn report(emergency: &Emergency, diagnostics: &[LogError]) -> LogResult<()> {
    for cause in diagnostics {
        emergency.write(
            Level::Emergency,
            "Unable to create configured logger. Using emergency logger.",
            &LogContext::from_iter([("reason".into(), Value::String(cause.to_string()))]),
        )?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct Options {
    name: Option<String>,
    formatter: Option<String>,
    #[serde(default)]
    formatter_with: Value,
    #[serde(default)]
    processors: Vec<ConfiguredProcessor>,
    #[serde(default)]
    tap: Vec<String>,
    action_level: Option<String>,
    #[serde(default = "default_bubble")]
    stop_buffering: bool,
    level: Option<String>,
    #[serde(default = "default_bubble")]
    bubble: bool,
    #[serde(default)]
    replace_placeholders: bool,
    driver: String,
    via: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ConfiguredProcessor {
    Name(String),
    With {
        processor: String,
        #[serde(default)]
        with: Value,
    },
}

impl ConfiguredProcessor {
    fn parts(&self) -> (&str, &Value) {
        match self {
            Self::Name(name) => (name, &Value::Null),
            Self::With { processor, with } => (processor, with),
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "driver", rename_all = "lowercase")]
enum Driver {
    Single(FileConfig),
    Daily {
        #[serde(flatten)]
        file: FileConfig,
        max_files: Option<usize>,
        days: Option<usize>,
    },
    Monthly {
        #[serde(flatten)]
        file: FileConfig,
        max_files: Option<usize>,
    },
    Stderr,
    Slack,
    Papertrail,
    Errorlog {
        r#type: Option<u8>,
    },
    Syslog {
        facility: Option<syslog::Facility>,
        socket: Option<PathBuf>,
    },
    Null,
    Monolog {
        handler: String,
        #[serde(default)]
        with: LogContext,
        #[serde(default)]
        handler_with: LogContext,
    },
    Stack {
        channels: Channels,
        #[serde(default)]
        ignore_exceptions: bool,
    },
}

#[derive(Deserialize)]
struct HandlerOptions {
    level: String,
    bubble: Option<bool>,
}

#[derive(Deserialize)]
struct FileConfig {
    #[serde(alias = "stream")]
    path: String,
    permission: Option<u32>,
    #[serde(default)]
    locking: bool,
}

impl FileConfig {
    fn options(self, root: &std::path::Path) -> LogResult<FileOptions> {
        if self.path.is_empty() || self.permission.is_some_and(|permission| permission > 0o777) {
            return Err(LogError::InvalidConfiguration);
        }
        Ok(FileOptions {
            path: root.join(self.path),
            permission: self.permission,
            locking: self.locking,
        })
    }
}

fn register<T: ?Sized>(directory: &Registry<T>, key: String, factory: Arc<T>) {
    let retired = directory
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, factory);
    drop(retired);
}

fn find<T: ?Sized>(directory: &Registry<T>, key: &str) -> Option<Arc<T>> {
    directory
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(key)
        .cloned()
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Channels {
    Text(String),
    List(Vec<String>),
}

impl Channels {
    fn names(&self) -> Box<dyn Iterator<Item = &str> + '_> {
        match self {
            Self::Text(text) => Box::new(text.split(',')),
            Self::List(names) => Box::new(names.iter().map(String::as_str)),
        }
    }
}

const fn default_bubble() -> bool {
    true
}

fn default_channels(path: Option<&str>) -> Value {
    serde_json::json!({
        "stack": { "driver": "stack", "channels": ["single"] },
        "single": { "driver": "single", "path": path, "replace_placeholders": true },
        "daily": { "driver": "daily", "path": path, "max_files": 14, "replace_placeholders": true },
        "monthly": { "driver": "monthly", "path": path, "max_files": 3, "replace_placeholders": true },
        "stderr": { "driver": "stderr", "replace_placeholders": true },
        "syslog": { "driver": "syslog", "replace_placeholders": true },
        "null": { "driver": "null" }
    })
}

fn with_line_formatter(handler: Handler, format: Option<&str>) -> Handler {
    let formatter = super::formatters::LineFormatter::new(format, None);
    Handler::Formatted {
        handler: Arc::new(handler),
        formatter: Arc::new(move |record| formatter.format(record)),
    }
}

fn lazy_handler_formatter(
    manager: usize,
    channel: String,
    handler: Arc<dyn super::FormattableHandler>,
) -> Arc<Formatter> {
    let ready = Arc::new(std::sync::OnceLock::<Arc<Formatter>>::new());
    Arc::new(move |record| {
        if let Some(formatter) = ready.get() {
            return formatter(record);
        }
        let _call = FactoryCall::enter_key(manager, Arc::as_ptr(&ready).addr(), &channel)?;
        // 不在用户回调外持锁；并发首次解析可竞争，成功后采用同一缓存。
        let formatter = handler.get_default_formatter()?;
        let _ = ready.set(formatter);
        ready.get().expect("成功格式器已发布")(record)
    })
}
