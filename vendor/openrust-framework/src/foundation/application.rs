#[cfg(feature = "grpc")]
use crate::grpc;
use std::{
    any::{TypeId, type_name},
    collections::{BTreeMap, HashSet},
    error::Error,
    ffi::OsString,
    future::Future,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex, OnceLock, RwLock, Weak,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
};

use super::{
    BootstrapError, Providers, Runner,
    bootstrap::{ConfigLoader, LoadConfiguration},
    configuration::{
        ApplicationBuilder, CommandRoutes, Exceptions, Middleware, Routing, RoutingConfigurator,
    },
    console::Kernel,
    environment_detector,
    exceptions::Handler,
    http,
};
use crate::{
    auth::{configuration::AuthPageCrates, pages::AuthPages},
    config::{
        ConfigError, Environment, EnvironmentOptions, Repository, Value, cache::ConfigurationCache,
    },
    console::{Application as Artisan, ConsoleError, Output, task_command::TaskCommand},
    container::{Container, EnvironmentQuery, EnvironmentResult, ServiceKey},
    contracts::{
        config,
        console::Kernel as _,
        container::Container as _,
        debug::{Exception, ExceptionHandler},
        foundation,
    },
    encryption::{Encrypter, KeyError, encrypter_key_error, resolve_encrypter},
    routing::{RouteTable, Router, route_cache::RouteCache},
    support::ServiceProvider,
};

type SyncLifecycleCallback = Box<dyn FnOnce(&Application) -> crate::support::ProviderResult + Send>;
type AsyncLifecycleCallback = Box<
    dyn FnOnce(Arc<Container>) -> crate::http::HttpFuture<'static, crate::support::ProviderResult>
        + Send,
>;
type ServicesCallback = Box<dyn FnOnce(&mut crate::container::Registrar<'_>) + Send + Sync>;
pub(super) enum LifecycleCallback {
    Sync(SyncLifecycleCallback),
    Async(AsyncLifecycleCallback),
    Services(ServicesCallback),
}
pub(super) type ScheduleConfigurator = Box<
    dyn Fn(&mut crate::console::scheduling::Schedule) -> Result<(), ConsoleError> + Send + Sync,
>;

pub(super) type RunnerRegistrar = Box<dyn FnOnce() -> Vec<Arc<dyn Runner>> + Send>;
pub(super) type CommandRegistrar =
    Box<dyn Fn(&mut Artisan, &Application) -> Result<(), ConsoleError> + Send + Sync>;
pub(crate) type PackageRoutes = fn() -> Result<(), crate::routing::RoutingError>;
pub(crate) type PackageCommands = fn() -> Result<(), ConsoleError>;
pub(super) type MiddlewareConfigurator =
    Box<dyn FnOnce(&mut Middleware, &crate::config::Config) + Send>;

pub(super) struct HttpBootstrap {
    pub routing: Option<Routing>,
    pub middleware: Vec<MiddlewareConfigurator>,
    pub exceptions: Option<Exceptions>,
}

type BootFuture = crate::http::HttpFuture<'static, Result<(), BootstrapError>>;
type BootWork = tokio::sync::Mutex<Option<BootFuture>>;

/// Owns the application root, service container, and provider lifecycle.
pub struct Application {
    pub(super) shared: Arc<ApplicationState>,
    // 启动任务持有应用状态。由应用句柄持有任务可避免取消启动后形成引用环。
    _boot_work: Option<Arc<BootWork>>,
}

/// `Application::scope` 接受异步回调和已有的 Future。
#[doc(hidden)]
pub trait ScopeCallback<Kind> {
    type Output;

    fn run(self) -> impl Future<Output = Self::Output>;
}

impl<F: Future> ScopeCallback<()> for F {
    type Output = F::Output;

    fn run(self) -> impl Future<Output = Self::Output> {
        self
    }
}

impl<F: AsyncFnOnce() -> T, T> ScopeCallback<((),)> for F {
    type Output = T;

    async fn run(self) -> T {
        self().await
    }
}

pub(super) struct ApplicationState {
    base_path: PathBuf,
    console_only: bool,
    pub(super) lifecycle: Mutex<[Vec<LifecycleCallback>; 4]>,
    pub(super) prefer_json: AtomicBool,
    pub(super) schedule_configurators: Mutex<Vec<ScheduleConfigurator>>,
    pub(super) registered_schedule: Mutex<crate::schedule::Schedule>,
    pub(super) discovered_crates: tokio::sync::Mutex<Vec<String>>,
    pub(super) static_commands: crate::console::Commands,
    pub(super) log_layers: Mutex<Option<super::LogLayers>>,
    pub(super) log_guard: OnceLock<super::LogGuard>,
    pub(super) process_logging: AtomicBool,
    pub(super) service_crates: OnceLock<Vec<&'static str>>,
    public_path: RwLock<Option<PathBuf>>,
    paths: Arc<super::Paths>,
    load_config: ConfigLoader,
    pub(super) environment_input: Mutex<EnvironmentOptions>,
    prepared_configuration: Mutex<Option<PreparedConfiguration>>,
    testing_environment: AtomicBool,
    pub(super) container: Arc<Container>,
    providers: Mutex<Vec<Box<dyn ServiceProvider>>>,
    provider_config_order: Vec<bool>,
    configured_providers: Providers,
    loaded_providers: Mutex<HashSet<&'static str>>,
    registered_runners: Mutex<Vec<Arc<dyn Runner>>>,
    custom_runners: Mutex<Option<RunnerRegistrar>>,
    deferred: OnceLock<Arc<super::provider_repository::ProviderRepository>>,
    state: AtomicU8,
    boot_work: Weak<BootWork>,
    configuration_ready: tokio::sync::watch::Sender<bool>,
    booting_started: AtomicBool,
    routing: Mutex<Option<Routing>>,
    pub(super) routing_configurator: Mutex<Option<RoutingConfigurator>>,
    pub(super) health_path: OnceLock<String>,
    pub(super) api_prefix: OnceLock<Arc<str>>,
    #[cfg(feature = "grpc")]
    pub(super) grpc_registrar: Mutex<Option<grpc::Registrar>>,
    package_routes: Mutex<Option<Vec<PackageRoutes>>>,
    pub(crate) publishable: Mutex<Vec<crate::support::PublishableResource>>,
    pub(crate) keep_published_migration_dates: AtomicBool,
    pub(super) package_manifest: OnceLock<super::PackageManifest>,
    package_cache_path: OnceLock<PathBuf>,
    route_cache: OnceLock<(PathBuf, bool)>,
    event_cache_path: OnceLock<PathBuf>,
    pub(super) package_commands: Mutex<Vec<PackageCommands>>,
    console_tasks: Mutex<Vec<(TaskCommand, String, String)>>,
    pub(super) middleware_configurators: Mutex<Vec<MiddlewareConfigurator>>,
    pub(super) package_http: Mutex<(Middleware, super::configuration::PackageRouting)>,
    middleware: OnceLock<Middleware>,
    pub(super) commands: CommandRegistrar,
    pub(super) command_routes: OnceLock<Option<CommandRoutes>>,
    routes: Mutex<ApplicationRoutes>,
    route_table: OnceLock<RouteTable>,
}

struct PreparedConfiguration {
    path: PathBuf,
    environment: Arc<Environment>,
    repository: Repository,
    testing: bool,
    cached: bool,
    selected: Option<String>,
    use_cache: bool,
    bound_callbacks: bool,
}

impl PreparedConfiguration {
    fn matches(&self, testing: bool, selected: Option<&str>, use_cache: bool) -> bool {
        self.testing == testing
            && self.selected.as_deref() == selected
            && self.use_cache == use_cache
    }
}

#[derive(Default)]
struct ApplicationRoutes {
    pending: Option<Router>,
    active: Option<Arc<Router>>,
}

impl ApplicationRoutes {
    fn current(&self) -> Option<&Router> {
        self.pending.as_ref().or(self.active.as_deref())
    }
}

tokio::task_local! {
    // 启动回调也在容器作用域中执行，但其中的配置与语言必须成为应用默认值。
    static BOOTSTRAPPING: Arc<Container>;
}

const PENDING: u8 = 0;
const FAILED: u8 = 1;
const BOOTED: u8 = 2;
const FINALIZING_BOOT: u8 = 3;

async fn run_startup_hook(
    hook: impl Future<Output = crate::support::ProviderResult>,
) -> crate::support::ProviderResult {
    crate::errors::panic::catch(false, hook)
        .await
        .unwrap_or_else(|panic| Err(panic.into_error().into()))
}

impl Application {
    pub(crate) fn is_bootstrapping(container: &Container) -> bool {
        BOOTSTRAPPING
            .try_with(|owner| std::ptr::eq(owner.as_ref(), container))
            .unwrap_or(false)
    }

    /// 框架包的编译期版本，与应用配置版本相互独立。
    pub const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    /// 框架源码仓库。
    pub const REPOSITORY: &'static str = env!("CARGO_PKG_REPOSITORY");

    /// 返回当前框架版本。
    pub fn version(&self) -> &'static str {
        Self::VERSION
    }

    async fn run_lifecycle(&self, phase: usize) -> Result<(), BootstrapError> {
        let callbacks =
            std::mem::take(&mut self.shared.lifecycle.lock().expect("应用生命周期锁中毒")[phase]);
        for callback in callbacks {
            run_startup_hook(async {
                match callback {
                    LifecycleCallback::Sync(callback) => callback(self),
                    LifecycleCallback::Async(callback) => callback(self.container_handle()).await,
                    LifecycleCallback::Services(configure) => {
                        self.register_services(configure).await
                    }
                }
            })
            .await
            .map_err(|source| match source.downcast::<BootstrapError>() {
                Ok(error) => *error,
                Err(source) => BootstrapError::LifecycleFailed { source },
            })?;
        }
        Ok(())
    }

    /// 返回包和应用 Provider 的有序清单，包括尚未加载的延迟 Provider。
    #[must_use]
    pub fn providers(&self) -> &Providers {
        &self.shared.configured_providers
    }

    /// Checks a compiled provider class name after successful registration.
    pub fn provider_is_loaded(&self, provider: &str) -> bool {
        self.shared
            .loaded_providers
            .lock()
            .expect("loaded provider registry poisoned")
            .contains(provider)
    }

    pub(super) fn mark_as_registered(&self, provider: &dyn ServiceProvider) {
        let class = provider.provider_class();
        self.shared
            .loaded_providers
            .lock()
            .expect("loaded provider registry poisoned")
            .insert(class);
    }

    pub fn configure() -> ApplicationBuilder {
        let builder = Self::configure_at(
            std::env::var_os("APP_BASE_PATH")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(".")),
        );
        let mut defaults = inventory::iter::<super::starter::ApplicationDefaults>.into_iter();
        let Some(defaults_fn) = defaults.next() else {
            return builder;
        };
        assert!(
            defaults.next().is_none(),
            "一个进程只能注册一套默认应用骨架，请使用 configure_at 构建独立宿主"
        );
        (defaults_fn.0)(builder)
    }

    /// 为独立宿主和测试夹具指定根目录。
    pub fn configure_at(base_path: PathBuf) -> ApplicationBuilder {
        ApplicationBuilder::new(base_path)
    }

    /// 使用源码根目录启动，启用独立部署构建时改用可执行文件所在目录。
    pub fn infer_source_base_path(source_root: &str) -> Result<PathBuf, BootstrapError> {
        Self::infer_base_path((!cfg!(feature = "standalone")).then_some(source_root))
    }

    /// Resolves an explicit override, a source root, or the executable's directory.
    pub fn infer_base_path(source_root: Option<&str>) -> Result<PathBuf, BootstrapError> {
        let base_path = match (std::env::var_os("APP_BASE_PATH"), source_root) {
            (Some(path), _) => PathBuf::from(path),
            (None, Some(path)) => PathBuf::from(path),
            (None, None) => executable_base_path()
                .map_err(|source| BootstrapError::ExecutablePathUnavailable { source })?,
        };
        if !base_path.is_absolute() {
            return Err(BootstrapError::InvalidBasePath {
                path: base_path,
                source: io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "expected an absolute application root",
                ),
            });
        }
        Ok(base_path)
    }

    /// The packages linked by this application's Cargo build.
    pub fn package_manifest(&self) -> super::PackageManifest {
        self.shared
            .package_manifest
            .get()
            .copied()
            .unwrap_or_default()
    }

    fn initial_configuration(
        &self,
        testing: bool,
        selected: Option<&str>,
        use_cache: bool,
    ) -> Result<PreparedConfiguration, ConfigError> {
        let input = self
            .shared
            .environment_input
            .lock()
            .expect("环境配置锁已损坏")
            .clone();
        let ConfigurationCache {
            path,
            environment,
            values,
        } = self.read_boot_configuration(selected, use_cache, testing, input)?;
        let cached = values.is_some();
        // 同步装配（如 Artisan --env）也必须在当前应用和所选环境下解析配置路径。
        let environment = Arc::new(environment);
        self.shared.paths.environment(environment.clone());
        let repository =
            crate::support::facades::application_scope_sync(self.container_handle(), || {
                self.load_repository(&environment, values)
            })?;
        Ok(PreparedConfiguration {
            path,
            environment,
            repository,
            testing,
            cached,
            selected: selected.map(str::to_owned),
            use_cache,
            bound_callbacks: false,
        })
    }

    pub(super) fn prepare_startup_configuration(
        &self,
        refresh: bool,
        selected: Option<&str>,
        use_cache: bool,
        bound_callbacks: bool,
        configure: impl FnOnce(&Repository) -> Result<(), BootstrapError>,
    ) -> Result<(), BootstrapError> {
        let testing = self.shared.testing_environment.load(Ordering::Relaxed);
        let mut prepared = self
            .initial_configuration(testing, selected, use_cache)
            .map_err(|source| {
                if bound_callbacks || selected.is_some() || !use_cache {
                    BootstrapError::ConfigurationFailed { source }
                } else {
                    BootstrapError::Env(source)
                }
            })?;
        if refresh {
            let name = match config::Repository::get(&prepared.repository, "app.env") {
                None => "production".to_owned(),
                Some(Value::String(name)) => name,
                Some(_) => {
                    return Err(BootstrapError::Env(ConfigError::InvalidType {
                        key: "app.env".into(),
                        expected: "字符串",
                    }));
                }
            };
            if name != "testing" {
                return Err(BootstrapError::RefreshDatabase(name));
            }
        }
        configure(&prepared.repository)?;
        prepared.bound_callbacks = bound_callbacks;
        *self
            .shared
            .prepared_configuration
            .lock()
            .expect("应用配置准备锁已损坏") = Some(prepared);
        Ok(())
    }

    /// 启动前使用应用的初始配置，启动后解析容器中的共享加密器。
    pub fn encrypter(&self) -> Result<Arc<Encrypter>, KeyError> {
        if self.shared.state.load(Ordering::Acquire) == PENDING {
            let mut prepared = self
                .shared
                .prepared_configuration
                .lock()
                .expect("应用配置准备锁已损坏");
            if self.shared.state.load(Ordering::Acquire) == PENDING {
                let testing = self.shared.testing_environment.load(Ordering::Relaxed);
                if prepared
                    .as_ref()
                    .is_none_or(|config| config.testing != testing)
                {
                    *prepared = Some(
                        self.initial_configuration(testing, None, true)
                            .map_err(KeyError::Configuration)?,
                    );
                }
                return resolve_encrypter(&prepared.as_ref().unwrap().repository).map(Arc::new);
            }
        }
        self.shared
            .container
            .get("encrypter")
            .map_err(encrypter_key_error)
    }

    /// Runs the HTTP kernel and any configured companion services.
    pub async fn start(self) -> Result<(), Box<dyn Error + Send + Sync>> {
        // 陪伴服务可能晚于 HTTP runner 停止，此前仍需使用同一连接池。
        let result = http::Kernel::new(self.share()).serve().await;
        self.finish_runtime().await;
        result
    }

    /// 将应用交给调用方的 Axum 服务器。首个请求完成 HTTP 内核启动。
    /// 如果启动失败，已配置的探活入口返回 503。
    ///
    /// 监听地址、连接空闲超时和进程关闭由调用方管理。
    pub fn into_router(self) -> axum::Router {
        http::Kernel::new(self).into_router()
    }

    #[cfg(feature = "grpc")]
    fn register_runner(&self, runner: Arc<dyn Runner>) {
        self.shared.registered_runners.lock().unwrap().push(runner);
    }

    pub(super) fn set_custom_runners(&self, runners: Option<RunnerRegistrar>) {
        *self.shared.custom_runners.lock().unwrap() = runners;
    }

    pub(super) async fn provider_runners(&self) -> Vec<Arc<dyn Runner>> {
        let mut runners: Vec<_> = self
            .shared
            .providers
            .lock()
            .unwrap()
            .iter()
            .flat_map(|provider| provider.runners(self))
            .collect();
        runners.extend(
            self.shared
                .deferred
                .get()
                .expect("provider registry initialized")
                .runners(self)
                .await,
        );
        runners.extend(std::mem::take(
            &mut *self.shared.registered_runners.lock().unwrap(),
        ));
        runners
    }

    pub(super) fn take_custom_runners(&self) -> Option<RunnerRegistrar> {
        self.shared.custom_runners.lock().unwrap().take()
    }

    /// Returns the application's configured public directory.
    pub fn public_path(&self) -> PathBuf {
        self.shared
            .public_path
            .read()
            .expect("application path lock poisoned")
            .clone()
            .unwrap_or_else(|| self.shared.base_path.join("public"))
    }

    /// Overrides the public directory. Relative paths are resolved from the application root.
    pub fn use_public_path(&mut self, path: impl AsRef<Path>) -> &mut Self {
        *self
            .shared
            .public_path
            .write()
            .expect("application path lock poisoned") = Some(self.shared.base_path.join(path));
        self
    }

    pub fn storage_path(&self, path: &str) -> PathBuf {
        self.shared.paths.storage_path(path)
    }

    pub fn use_storage_path(
        &self,
        path: impl Into<PathBuf>,
    ) -> Result<&Self, crate::contracts::container::BindingResolutionError> {
        let path = path.into();
        {
            let mut prepared = self
                .shared
                .prepared_configuration
                .lock()
                .expect("应用配置准备锁已损坏");
            self.shared.paths.use_storage_path(path.clone());
            *prepared = None;
        }
        self.shared
            .container
            .instance_named("path.storage", Arc::new(path))?;
        Ok(self)
    }

    /// 返回应用语言目录及可选后缀。
    pub fn lang_path(&self, path: &str) -> PathBuf {
        self.shared.paths.lang_path(path)
    }

    /// 覆盖语言目录；应在解析翻译加载器之前调用。
    pub fn use_lang_path(
        &self,
        path: impl Into<PathBuf>,
    ) -> Result<&Self, crate::contracts::container::BindingResolutionError> {
        let path = path.into();
        self.shared
            .container
            .instance_named("path.lang", Arc::new(path.clone()))?;
        self.shared.paths.use_lang_path(path);
        Ok(self)
    }

    /// Whether bootstrap loaded an existing configuration snapshot.
    pub fn configuration_is_cached(&self) -> bool {
        self.shared
            .container
            .get::<bool>("config_loaded_from_cache")
            .is_ok_and(|cached| *cached)
    }

    /// Returns the detected name with `None`, or matches any supplied pattern.
    pub fn environment(
        &self,
        patterns: Option<EnvironmentQuery<'_>>,
    ) -> Result<EnvironmentResult, crate::contracts::container::BindingResolutionError> {
        environment_detector::query(&self.shared.container, patterns)
    }

    /// Checks the bound environment name, independently of the test harness.
    pub fn running_unit_tests(
        &self,
    ) -> Result<bool, crate::contracts::container::BindingResolutionError> {
        foundation::Application::running_unit_tests(self)
    }

    pub(crate) fn register_package_routes(&self, register: PackageRoutes) -> std::io::Result<()> {
        self.shared
            .package_routes
            .lock()
            .expect("package route list lock poisoned")
            .as_mut()
            .ok_or_else(|| {
                io::Error::other("Package routes must be registered before route assembly.")
            })?
            .push(register);
        Ok(())
    }

    pub(crate) fn publishable(&self) -> &Mutex<Vec<crate::support::PublishableResource>> {
        &self.shared.publishable
    }

    pub(crate) fn register_package_commands(&self, register: PackageCommands) {
        self.shared
            .package_commands
            .lock()
            .expect("package command list lock poisoned")
            .push(register);
    }

    pub(crate) fn register_console_task(&self, group: TaskCommand, key: String, command: &str) {
        let mut commands = self
            .shared
            .console_tasks
            .lock()
            .expect("console task commands lock");
        if let Some((_, _, registered)) = commands
            .iter_mut()
            .find(|(kind, name, _)| *kind == group && *name == key)
        {
            command.clone_into(registered);
        } else {
            commands.push((group, key, command.to_owned()));
        }
    }

    pub(crate) fn console_tasks(&self, group: TaskCommand) -> Vec<(String, String)> {
        let mut tasks: Vec<_> = group
            .defaults()
            .iter()
            .map(|&(key, command)| (key.to_owned(), command.to_owned()))
            .collect();
        let commands = self
            .shared
            .console_tasks
            .lock()
            .expect("console task commands lock");
        for (kind, key, command) in commands.iter() {
            if *kind == group {
                if let Some((_, target)) = tasks.iter_mut().find(|(name, _)| name == key) {
                    target.clone_from(command);
                } else {
                    tasks.push((key.clone(), command.clone()));
                }
            }
        }
        tasks
    }

    /// 返回启动时装配的应用路由。启动前与仅控制台应用返回空表。
    pub fn routes(&self) -> &RouteTable {
        static EMPTY: LazyLock<RouteTable> = LazyLock::new(RouteTable::default);
        self.shared.route_table.get().unwrap_or(&EMPTY)
    }

    pub(crate) fn route_info(
        &self,
        expanded_middleware: bool,
    ) -> Result<Vec<crate::routing::RouteListEntry>, BootstrapError> {
        let middleware = if expanded_middleware {
            let mut middleware = self.configured_middleware().clone();
            let config = self.configuration_repository()?;
            middleware.configure_web(config.as_ref())?;
            Some(middleware)
        } else {
            None
        };
        let routes = self
            .shared
            .routes
            .lock()
            .expect("application routes lock poisoned");
        match (routes.current(), middleware) {
            (Some(router), Some(middleware)) => router
                .resolved_route_info(&middleware.registry)
                .map_err(|source| BootstrapError::RoutingFailed { source }),
            (Some(router), None) => Ok(router.get_routes()),
            (None, _) => Ok(Vec::new()),
        }
    }

    /// Returns the route cache path after the application resolves its environment.
    pub fn get_cached_routes_path(&self) -> Option<&Path> {
        self.shared
            .route_cache
            .get()
            .map(|(path, _)| path.as_path())
    }

    /// Reports whether this application loaded a valid route matching index during boot.
    pub fn routes_are_cached(&self) -> bool {
        self.shared
            .route_cache
            .get()
            .is_some_and(|(_, loaded)| *loaded)
    }

    /// Returns the event cache path after the application's environment is resolved.
    pub fn get_cached_events_path(&self) -> Option<&Path> {
        self.shared.event_cache_path.get().map(PathBuf::as_path)
    }

    /// Returns the package manifest export path after the application's environment is resolved.
    pub fn get_cached_packages_path(&self) -> Option<&Path> {
        self.shared.package_cache_path.get().map(PathBuf::as_path)
    }

    pub(crate) fn compile_route_cache(&self) -> io::Result<RouteCache> {
        self.shared
            .routes
            .lock()
            .expect("application routes lock poisoned")
            .current()
            .and_then(Router::compile_cache)
            .ok_or_else(|| io::Error::other("Your application doesn't have any routes."))
    }

    pub(super) fn activate_routes(
        &self,
        middleware: &Middleware,
    ) -> Result<Arc<Router>, crate::routing::RoutingError> {
        let mut routes = self
            .shared
            .routes
            .lock()
            .expect("application routes lock poisoned");
        if let Some(active) = &routes.active {
            return Ok(active.clone());
        }
        let pending = routes
            .pending
            .as_mut()
            .expect("boot assembled the application routes");
        pending.configure_middleware(&middleware.registry, &middleware.set_locale)?;
        let active = Arc::new(routes.pending.take().expect("configured pending routes"));
        routes.active = Some(active.clone());
        Ok(active)
    }

    pub(crate) fn configuration_repository(
        &self,
    ) -> Result<Arc<dyn config::Repository>, crate::contracts::container::BindingResolutionError>
    {
        self.shared.container.config()
    }

    /// 使用已装配的应用配置注册类型化服务。Provider 可从注册钩子调用。
    pub async fn register_services(
        &self,
        configure: impl FnOnce(&mut crate::container::Registrar<'_>) + Send,
    ) -> crate::support::ProviderResult {
        let config = self.configuration_repository()?;
        let mut registrar = crate::container::Registrar::new(
            config.as_ref(),
            self.shared.static_commands.clone(),
            crate::event::Dispatcher::for_application(self)?,
        );
        {
            let mut http = self
                .shared
                .package_http
                .lock()
                .expect("扩展 HTTP 配置锁中毒");
            std::mem::swap(&mut registrar.middleware, &mut http.0);
            std::mem::swap(&mut registrar.routing, &mut http.1);
            configure(&mut registrar);
            std::mem::swap(&mut registrar.middleware, &mut http.0);
            std::mem::swap(&mut registrar.routing, &mut http.1);
        }
        if let Some(schedule) = registrar.register(self).await? {
            self.append_schedule(schedule);
        }
        Ok(())
    }

    pub(crate) fn append_schedule(&self, schedule: crate::schedule::Schedule) {
        self.shared
            .registered_schedule
            .lock()
            .expect("调度注册锁中毒")
            .append_registered(schedule);
    }

    pub(crate) async fn discover_crate(&self, name: &str) -> crate::support::ProviderResult {
        let mut discovered = self.shared.discovered_crates.lock().await;
        if discovered.iter().any(|crate_name| crate_name == name) {
            return Ok(());
        }
        let config = self.configuration_repository()?;
        crate::container::discover_services(&self.shared.container, &[name]).await?;
        crate::event::Dispatcher::for_application(self)?.discover(name);
        let mut schedule = crate::schedule::Schedule::default();
        crate::schedule::discover(&mut schedule, &[name], config.as_ref());
        self.append_schedule(schedule);
        self.shared.static_commands.clone().discover(name);
        discovered.push(name.to_owned());
        Ok(())
    }

    pub(crate) fn exception_handler(
        &self,
    ) -> Result<Arc<dyn ExceptionHandler>, crate::contracts::container::BindingResolutionError>
    {
        self.shared.container.make::<dyn ExceptionHandler>()
    }

    /// Reports an application error through this application's exception handler.
    pub async fn report(
        &self,
        error: &(dyn Error + Send + Sync + 'static),
    ) -> crate::log::LogResult<()> {
        self.exception_handler()?
            .report(&Exception::Error(error))
            .await
    }

    /// 报告并保留原始错误所有权，供替身及异步消费者安全持有。
    pub async fn report_owned(
        &self,
        error: impl Error + Send + Sync + 'static,
    ) -> crate::log::LogResult<()> {
        let shared = crate::contracts::debug::SharedException::new(error);
        self.report(&shared).await
    }

    pub(crate) async fn render_console_exception(
        &self,
        output: &mut Output,
        error: impl Error + Send + Sync + 'static,
    ) {
        if (&error as &dyn Error)
            .downcast_ref::<crate::console::ConsoleError>()
            .is_some_and(|error| error.command_exit_code() == 141)
        {
            return;
        }
        let error = crate::contracts::debug::SharedException::new(error);
        if let Some(dump) = Exception::Error(&error)
            .downcast_ref::<crate::console::ConsoleError>()
            .and_then(crate::console::ConsoleError::dump_output)
        {
            output.stdout.push_str(dump);
            return;
        }
        let exception = Exception::Error(&error);
        match self.exception_handler() {
            Ok(handler) => {
                let _ = handler.report(&exception).await;
                handler.render_for_console(output, &exception);
            }
            Err(source) => {
                use std::fmt::Write as _;
                let _ = writeln!(
                    output.stderr,
                    "异常处理器解析失败：{source}；原始异常：{error}"
                );
            }
        }
    }

    /// Executes an Artisan invocation and terminates its console kernel.
    pub async fn handle_command(
        self,
        arguments: &[OsString],
    ) -> Result<i32, Box<dyn Error + Send + Sync>> {
        Ok(self.console_kernel().run_terminal(arguments).await?)
    }

    pub(crate) async fn run_console(self, arguments: &[OsString], output: &mut Output) -> i32 {
        let mut kernel = self.console_kernel();
        let status = kernel.handle(arguments, output).await;
        kernel.terminate(arguments, status).await;
        status
    }

    fn console_kernel(self) -> Kernel {
        if self.shared.console_only {
            Kernel::new(self, Artisan::new())
        } else {
            Kernel::for_artisan(self)
        }
    }

    pub(crate) fn share(&self) -> Self {
        Self::from_shared(self.shared.clone())
    }

    pub(super) fn from_shared(shared: Arc<ApplicationState>) -> Self {
        // 启动钩子解析到的本应用句柄不能反向持有正在执行的启动任务。
        let boot_work = if Self::is_bootstrapping(&shared.container) {
            None
        } else {
            shared.boot_work.upgrade()
        };
        Self {
            shared,
            _boot_work: boot_work,
        }
    }

    pub(super) fn new(
        base_path: PathBuf,
        load_config: ConfigLoader,
        providers: Vec<Box<dyn ServiceProvider>>,
        http: HttpBootstrap,
        commands: CommandRegistrar,
        console_only: bool,
    ) -> Self {
        let HttpBootstrap {
            routing,
            middleware: middleware_configurators,
            exceptions,
        } = http;
        let container = Arc::new(Container::default());
        container
            .instance(Arc::new(super::Inspiring::default()))
            .expect("控制台引语初始未绑定");
        container
            .instance(Arc::new(super::background::BackgroundTasks::default()))
            .expect("后台任务状态初始未绑定");
        container
            .instance(Arc::new(crate::task::ticks::Registry::default()))
            .expect("周期任务注册表初始未绑定");
        container
            .instance(Arc::new(crate::support::TestClock::default()))
            .expect("应用时钟初始未绑定");
        container
            .instance(Arc::new(crate::lottery::Draws::default()))
            .expect("应用抽样状态初始未绑定");
        container
            .instance(Arc::new(crate::console::ProgressDefinitions::default()))
            .expect("进度条定义初始未绑定");
        container
            .instance(Arc::new(crate::console::TableDefinitions::default()))
            .expect("表格样式定义初始未绑定");
        container
            .instance(Arc::new(
                crate::console::view::components::ComponentRegistry::default(),
            ))
            .expect("组件注册表初始未绑定");
        let paths = Arc::new(super::Paths::new(base_path.clone()));
        container
            .instance(paths.clone())
            .expect("application paths are initially unbound");
        container
            .instance_named("path.base", Arc::new(base_path.clone()))
            .expect("初始应用根路径尚未绑定");
        container
            .instance_named("path.lang", Arc::new(paths.lang_path("")))
            .expect("初始语言路径尚未绑定");
        container
            .instance_named("path.storage", Arc::new(paths.storage_path("")))
            .expect("the initial storage path is unbound");
        container
            .alias("config", ServiceKey::typed::<dyn config::Repository>())
            .expect("typed and named configuration keys are distinct");
        let command_routes = routing.as_ref().and_then(|routing| routing.command_routes);
        let command_routes = command_routes
            .map(|register| OnceLock::from(Some(register)))
            .unwrap_or_default();
        let health_path = routing
            .as_ref()
            .and_then(Routing::normalized_health_path)
            .map(OnceLock::from)
            .unwrap_or_default();
        let mut seen = HashSet::new();
        let base_providers: Vec<Box<dyn ServiceProvider>> = if console_only {
            vec![
                Box::new(crate::events::EventServiceProvider),
                Box::new(crate::localization::LocalizationServiceProvider),
            ]
        } else {
            vec![
                Box::new(crate::support::date_factory::DateServiceProvider),
                Box::new(crate::log::LogServiceProvider),
                Box::new(super::console::RunnerServiceProvider),
                Box::new(crate::events::EventServiceProvider),
                Box::new(crate::broadcasting::BroadcastServiceProvider),
                Box::new(crate::database::DatabaseServiceProvider),
                Box::new(crate::database::MigrationServiceProvider),
                Box::new(crate::filesystem::FilesystemServiceProvider),
                Box::new(crate::encryption::EncryptionServiceProvider),
                Box::new(crate::cookie::CookieServiceProvider),
                Box::new(crate::session::SessionServiceProvider),
                Box::new(crate::hashing::HashingServiceProvider),
                Box::new(crate::http::client::HttpClientServiceProvider),
                Box::new(crate::http::ResponseServiceProvider),
                Box::new(crate::http::RequestServiceProvider),
                #[cfg(feature = "image")]
                Box::new(crate::image::ImageServiceProvider),
                Box::new(crate::process::ProcessServiceProvider),
                Box::new(crate::concurrency::ConcurrencyServiceProvider),
                #[cfg(feature = "redis")]
                Box::new(crate::redis::RedisServiceProvider),
                Box::new(crate::queue::QueueServiceProvider),
                Box::new(crate::workflow::WorkflowServiceProvider),
                #[cfg(feature = "sqs")]
                Box::new(super::cloud::CloudServiceProvider),
                Box::new(crate::cache::CacheServiceProvider),
                Box::new(super::maintenance::MaintenanceServiceProvider),
                Box::new(crate::view::ViewServiceProvider),
                Box::new(super::vite::ViteServiceProvider),
                Box::new(crate::pagination::PaginationServiceProvider),
                Box::new(crate::localization::LocalizationServiceProvider),
                Box::new(crate::mail::MailServiceProvider),
                Box::new(crate::notifications::NotificationServiceProvider),
                Box::new(crate::validation::ValidationServiceProvider),
                Box::new(crate::auth::AuthServiceProvider),
            ]
        };
        let mut effective_providers = base_providers;
        effective_providers.retain(|provider| seen.insert(provider.provider_type()));
        let mut configured_providers = Vec::new();
        for provider in providers {
            if seen.insert(provider.provider_type()) {
                configured_providers.push(provider.provider_class());
                effective_providers.push(provider);
            }
        }
        let mut deferred = Vec::new();
        let mut providers = Vec::new();
        let mut provider_config_order = Vec::with_capacity(effective_providers.len());
        for provider in effective_providers {
            let is_deferred = provider.is_deferred();
            provider_config_order.push(is_deferred);
            if is_deferred {
                deferred.push(provider);
            } else {
                providers.push(provider);
            }
        }
        let exceptions = Arc::new(Handler::new(exceptions, Arc::downgrade(&container)));
        container
            .instance::<dyn ExceptionHandler>(exceptions.clone())
            .expect("the application exception handler is initially unbound");
        let boot_work = Arc::new(tokio::sync::Mutex::new(None));
        let shared = Arc::new(ApplicationState {
            lifecycle: Mutex::new(Default::default()),
            prefer_json: AtomicBool::new(false),
            schedule_configurators: Mutex::new(Vec::new()),
            registered_schedule: Mutex::new(crate::schedule::Schedule::default()),
            discovered_crates: tokio::sync::Mutex::new(Vec::new()),
            static_commands: Default::default(),
            log_layers: Mutex::new(Some(Default::default())),
            log_guard: OnceLock::new(),
            process_logging: AtomicBool::new(false),
            service_crates: OnceLock::new(),
            base_path,
            console_only,
            public_path: RwLock::new(None),
            paths,
            load_config,
            environment_input: Mutex::default(),
            prepared_configuration: Mutex::default(),
            testing_environment: AtomicBool::new(false),
            container,
            providers: Mutex::new(providers),
            provider_config_order,
            configured_providers: Providers(configured_providers),
            loaded_providers: Mutex::default(),
            registered_runners: Mutex::default(),
            custom_runners: Mutex::default(),
            deferred: OnceLock::new(),
            state: AtomicU8::new(PENDING),
            boot_work: Arc::downgrade(&boot_work),
            configuration_ready: tokio::sync::watch::Sender::new(false),
            booting_started: AtomicBool::new(false),
            routing: Mutex::new(routing),
            routing_configurator: Mutex::new(None),
            health_path,
            api_prefix: OnceLock::new(),
            #[cfg(feature = "grpc")]
            grpc_registrar: Mutex::new(None),
            package_routes: Mutex::new(Some(Vec::new())),
            publishable: Mutex::default(),
            keep_published_migration_dates: AtomicBool::new(false),
            package_manifest: OnceLock::new(),
            package_cache_path: OnceLock::new(),
            route_cache: OnceLock::new(),
            event_cache_path: OnceLock::new(),
            package_commands: Mutex::default(),
            console_tasks: Mutex::default(),
            middleware_configurators: Mutex::new(middleware_configurators),
            package_http: Mutex::default(),
            middleware: OnceLock::new(),
            commands,
            command_routes,
            routes: Mutex::default(),
            route_table: OnceLock::new(),
        });
        let owner = Arc::downgrade(&shared);
        shared
            .container
            .bind_named("app", move |_| {
                owner
                    .upgrade()
                    .map(|shared| Arc::new(Self::from_shared(shared)))
                    .ok_or(crate::contracts::container::BindingResolutionError::FacadeNotSet)
            })
            .expect("应用入口尚未绑定");
        shared
            .container
            .alias("app", ServiceKey::typed::<Application>())
            .expect("应用类型别名尚未绑定");
        let deferred =
            super::provider_repository::ProviderRepository::new(Arc::downgrade(&shared), deferred);
        super::console::bind_application(&shared);
        shared
            .container
            .instance(Arc::new(super::dev_commands::Registry::new(
                shared.base_path.clone(),
                Arc::downgrade(&shared),
            )))
            .expect("development command registry is initially unbound");
        if !deferred.is_empty() {
            shared.container.install_deferred(deferred.clone());
        }
        assert!(
            shared.deferred.set(deferred).is_ok(),
            "provider registry already initialized"
        );
        // 应用本身已构造完成：发布解析状态，但不把强引用存回自身容器。
        shared
            .container
            .get::<Self>("app")
            .expect("应用入口解析失败");
        Self {
            shared,
            _boot_work: Some(boot_work),
        }
    }

    /// 为当前应用安装类型化替身。可在启动前调用。
    ///
    /// # Panics
    ///
    /// 绑定替换回调失败时 panic。
    pub fn swap<T: Send + Sync + 'static>(&self, service: T) -> Arc<T> {
        let service = Arc::new(service);
        self.swap_as(service.clone());
        service
    }

    /// 用共享实例替换当前应用的具体类型或 trait 服务。
    ///
    /// # Panics
    ///
    /// 绑定替换回调失败时 panic。
    pub fn swap_as<T: ?Sized + Send + Sync + 'static>(&self, service: Arc<T>) -> &Self {
        self.shared
            .container
            .swap_instance(service)
            .unwrap_or_else(|error| panic!("服务替换失败：{error}"));
        self
    }

    /// Resolve a service, awaiting deferred provider boot when the application is ready.
    pub async fn make<T: ?Sized + Send + Sync + 'static>(
        &self,
    ) -> Result<Arc<T>, crate::contracts::container::BindingResolutionError> {
        crate::support::facades::application_scope(
            self.container_handle(),
            self.shared.container.make_async::<T>(),
        )
        .await
    }

    /// 启动应用（如尚未启动）并解析服务。并发调用等待同一次启动。
    /// 取消等待不会打断运行中的惰性启动。
    /// Provider 或启动回调中已具备应用作用域，可直接调用 `openrust::resolve`。
    ///
    /// # Panics
    ///
    /// 启动或服务解析失败时 panic。需要处理错误时，显式调用 `boot` 和 `make`。
    pub async fn resolve<T: ?Sized + Send + Sync + 'static>(&self) -> crate::container::Inject<T> {
        self.boot_or_panic().await;
        self.make()
            .await
            .map(crate::container::Inject::from)
            .unwrap_or_else(|error| panic!("服务解析失败：{error}"))
    }

    async fn boot_or_panic(&self) {
        if !foundation::Application::is_booted(self) {
            let mut app = self.share();
            let boot = if BOOTSTRAPPING.try_with(|_| ()).is_ok() {
                Box::pin(app.boot()).await
            } else {
                match tokio::spawn(async move { app.boot().await }).await {
                    Ok(result) => result,
                    Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
                    Err(error) => panic!("应用启动任务被取消：{error}"),
                }
            };
            boot.unwrap_or_else(|error| panic!("应用启动失败：{error}"));
        }
    }

    /// 按服务键解析实例，在应用就绪后等待延迟 Provider 启动。
    pub async fn make_named<T: ?Sized + Send + Sync + 'static>(
        &self,
        key: impl Into<ServiceKey> + Send,
    ) -> Result<Arc<T>, crate::contracts::container::BindingResolutionError> {
        crate::support::facades::application_scope(
            self.container_handle(),
            self.shared.container.get_async::<T>(key),
        )
        .await
    }

    /// Resolve a fresh service when explicit parameters are supplied.
    pub async fn make_with<T: ?Sized + Send + Sync + 'static>(
        &self,
        parameters: crate::container::ParameterOverrides,
    ) -> Result<Arc<T>, crate::contracts::container::BindingResolutionError> {
        crate::support::facades::application_scope(
            self.container_handle(),
            self.shared.container.make_with_async::<T>(parameters),
        )
        .await
    }
    pub async fn make_with_named<T: ?Sized + Send + Sync + 'static>(
        &self,
        key: impl Into<ServiceKey> + Send,
        parameters: crate::container::ParameterOverrides,
    ) -> Result<Arc<T>, crate::contracts::container::BindingResolutionError> {
        crate::support::facades::application_scope(
            self.container_handle(),
            self.shared
                .container
                .make_with_async_named::<T>(key, parameters),
        )
        .await
    }

    /// Return a lazy application-aware resolver; no service is resolved at creation.
    pub fn factory<'a, T: ?Sized + Send + Sync + 'static>(
        &'a self,
    ) -> impl Fn() -> crate::container::FactoryFuture<'a, T> + Send + Sync {
        move || Box::pin(self.make::<T>())
    }

    pub fn factory_named<'a, T: ?Sized + Send + Sync + 'static>(
        &'a self,
        key: ServiceKey,
    ) -> impl Fn() -> crate::container::FactoryFuture<'a, T> + Send + Sync {
        move || Box::pin(self.make_named::<T>(key.clone()))
    }

    /// Defer repeated calls, establishing this application's Facade context each time.
    pub fn wrap<'a, R, F, Fut>(
        &'a self,
        callback: crate::container::Callback<'a, F>,
        parameters: crate::container::ParameterOverrides,
    ) -> impl Fn() -> crate::container::CallFuture<'a, R> + Send + Sync + 'a
    where
        R: Send + 'a,
        F: Fn(crate::container::CallArguments) -> Fut + Send + Sync + 'a,
        Fut: std::future::Future<
                Output = Result<R, crate::contracts::container::BindingResolutionError>,
            > + Send
            + 'a,
    {
        let wrapped = self.shared.container.wrap(callback, parameters);
        move || {
            Box::pin(crate::support::facades::application_scope(
                self.container_handle(),
                wrapped(),
            ))
        }
    }

    /// Invoke a compiled callable inside this application's Facade context.
    pub async fn call<'a, R: Send + 'a, Target: crate::container::Callable<'a, R> + 'a>(
        &'a self,
        target: Target,
        parameters: crate::container::ParameterOverrides,
    ) -> Result<R, crate::contracts::container::BindingResolutionError> {
        crate::support::facades::application_scope(
            self.container_handle(),
            self.shared.container.call(target, parameters),
        )
        .await
    }

    pub async fn call_method_binding<C: ?Sized + Send + Sync + 'static, R: Send + 'static>(
        &self,
        method: &str,
        receiver: Arc<C>,
    ) -> Result<R, crate::contracts::container::BindingResolutionError> {
        crate::support::facades::application_scope(
            self.container_handle(),
            self.shared
                .container
                .call_method_binding::<C, R>(method, receiver),
        )
        .await
    }

    pub async fn call_static_method_binding<C: ?Sized + 'static, R: Send + 'static>(
        &self,
        method: &str,
    ) -> Result<R, crate::contracts::container::BindingResolutionError> {
        crate::support::facades::application_scope(
            self.container_handle(),
            self.shared
                .container
                .call_static_method_binding::<C, R>(method),
        )
        .await
    }

    pub fn is_deferred_service(&self, key: impl Into<ServiceKey>) -> bool {
        use crate::container::deferred::DeferredServices as _;
        self.shared
            .deferred
            .get()
            .expect("provider registry initialized")
            .contains(&key.into())
    }

    pub async fn load_deferred_providers(
        &self,
    ) -> Result<(), crate::contracts::container::BindingResolutionError> {
        self.shared
            .deferred
            .get()
            .expect("provider registry initialized")
            .load_all()
            .await
    }

    pub(super) fn booting_started(&self) -> bool {
        self.shared.booting_started.load(Ordering::Acquire)
    }

    pub(super) fn configured_middleware(&self) -> &Middleware {
        self.shared.middleware.get_or_init(|| {
            let mut middleware = std::mem::take(
                &mut self
                    .shared
                    .package_http
                    .lock()
                    .expect("扩展 HTTP 配置锁中毒")
                    .0,
            );
            let configure = std::mem::take(
                &mut *self
                    .shared
                    .middleware_configurators
                    .lock()
                    .expect("middleware configuration lock poisoned"),
            );
            if !configure.is_empty() {
                let config = self
                    .configuration_repository()
                    .expect("应用注册后应已加载配置");
                for callback in configure {
                    callback(&mut middleware, config.as_ref());
                }
            }
            #[cfg(feature = "inertia")]
            if self
                .configuration_repository()
                .is_ok_and(|config| config.has("inertia"))
            {
                use crate::inertia::{HandleInertiaRequests, middleware as adapter};
                middleware.web(|web| {
                    if !web.contains::<crate::inertia::AdapterMarker>() {
                        web.append(adapter(HandleInertiaRequests));
                    }
                });
            }
            middleware
        })
    }

    pub(super) fn include_configured_health_path(&self, exceptions: &mut Vec<String>) {
        if let Some(path) = self.shared.health_path.get() {
            let path = if path == "/" {
                "/"
            } else {
                path.trim_matches('/')
            };
            if !exceptions.iter().any(|exception| exception == path) {
                exceptions.push(path.to_owned());
            }
        }
    }

    /// 启动应用，然后在独立的应用执行作用域中运行异步回调。
    ///
    /// # Panics
    ///
    /// 应用启动失败时会 panic。需要处理启动错误时，先调用 [Self::boot]。
    pub async fn scope<T, Kind>(&self, callback: impl ScopeCallback<Kind, Output = T>) -> T {
        self.boot_or_panic().await;
        crate::support::facades::isolated_scope(
            self.container_handle(),
            crate::log::context::Origin::without(async move { callback.run().await }),
        )
        .await
    }

    /// 停止接收普通后台任务，允许在途事务提交后派发。
    pub fn begin_shutdown(&self) {
        self.background_tasks().begin();
    }

    /// 执行具名周期任务，供测试和应用内直接调用。
    pub async fn tick(&self, name: &str) -> crate::Result<()> {
        self.container_handle()
            .make::<crate::task::ticks::Registry>()?
            .run_named(self, name)
            .await
    }

    pub fn host(&self) -> Option<super::Host> {
        self.container_handle()
            .make::<crate::task::ticks::Registry>()
            .ok()?
            .host()
            .cloned()
    }

    pub(crate) fn start_ticks(&self, host: super::Host) {
        self.container_handle()
            .make::<crate::task::ticks::Registry>()
            .expect("已绑定周期任务注册表")
            .start(self, host);
    }

    pub(crate) fn background_tasks(&self) -> Arc<super::background::BackgroundTasks> {
        self.container_handle()
            .make::<super::background::BackgroundTasks>()
            .expect("应用已绑定后台任务状态")
    }

    /// 等待后台工作，超过配置的关闭时限后取消剩余工作。
    pub async fn finish_background(&self) {
        let timeout = self.shutdown_timeout();
        let start = tokio::time::Instant::now();
        let tasks = self.background_tasks();
        tasks.finish(timeout).await;
        let registry = self
            .container_handle()
            .make::<crate::task::ticks::Registry>()
            .expect("已绑定周期任务注册表");
        if tokio::time::timeout(
            timeout.saturating_sub(start.elapsed()),
            registry.finish(self),
        )
        .await
        .is_err()
        {
            tasks.cut_off();
        }
    }

    pub(crate) async fn finish_runtime(&self) {
        let tasks = self.background_tasks();
        let timeout = self.shutdown_timeout();
        tasks.begin();
        if tokio::time::timeout(tasks.remaining(timeout), self.finish_background())
            .await
            .is_err()
        {
            tasks.cut_off();
        }
        let Some(manager) = self
            .container_handle()
            .built::<crate::database::DatabaseManager>()
        else {
            return;
        };
        if tokio::time::timeout(tasks.remaining(timeout), manager.shutdown())
            .await
            .is_err()
        {
            tracing::warn!("数据库关闭超时，仍有连接未归还");
        }
    }

    pub(crate) fn shutdown_timeout(&self) -> std::time::Duration {
        let seconds = self
            .configuration_repository()
            .ok()
            .and_then(|config| config.get("server.shutdown_timeout"))
            .and_then(|value| value.as_u64())
            .unwrap_or(20);
        std::time::Duration::from_secs(seconds)
    }

    /// 按 UTC 日历计算应用时间并冻结于计算结果。
    #[track_caller]
    pub fn travel(&self, amount: impl Into<crate::time::ZonedDateTimeArithmetic>) -> &Self {
        let time = self
            .application_clock()
            .now()
            .unwrap_or_else(crate::time::Timestamp::now)
            .to_zoned(crate::time::tz::TimeZone::UTC)
            .checked_add(amount)
            .expect("测试时间超出 1970 至 2554 年范围");
        self.travel_to(time)
    }

    /// 将应用时钟冻结于指定时间点。
    #[track_caller]
    pub fn travel_to(&self, time: impl Into<crate::time::Timestamp>) -> &Self {
        let time = time.into();
        assert!(
            u64::try_from(time.as_nanosecond())
                .ok()
                .and_then(|nanos| nanos.checked_add(1))
                .is_some(),
            "测试时间超出 1970 至 2554 年范围：{time}"
        );
        self.application_clock().set(Some(time));
        self
    }

    /// 冻结当前应用时间。
    pub fn freeze_time(&self) -> &Self {
        self.travel_to(
            self.application_clock()
                .now()
                .unwrap_or_else(crate::time::Timestamp::now),
        )
    }

    /// 冻结在当前秒的起点。
    pub fn freeze_second(&self) -> &Self {
        let time = self
            .application_clock()
            .now()
            .unwrap_or_else(crate::time::Timestamp::now);
        self.travel_to(crate::time::Timestamp::from_second(time.as_second()).expect("秒时间戳有效"))
    }

    /// 恢复系统时钟。
    pub fn travel_back(&self) -> &Self {
        self.application_clock().set(None);
        self
    }

    pub(crate) fn application_clock(&self) -> Arc<crate::support::TestClock> {
        self.shared.container.make().expect("应用时钟已初始化")
    }

    pub(crate) fn container_handle(&self) -> Arc<Container> {
        self.shared.container.clone()
    }

    pub(crate) fn register_deferred_load_events(
        &self,
        dispatcher: &crate::events::Dispatcher,
    ) -> crate::events::EventResult<()> {
        self.shared
            .deferred
            .get()
            .expect("provider registry initialized")
            .register_load_events(dispatcher)
    }

    pub fn maintenance_mode(
        &self,
    ) -> Result<
        Arc<dyn crate::contracts::foundation::MaintenanceMode>,
        crate::contracts::container::BindingResolutionError,
    > {
        self.shared.container.make()
    }

    pub async fn is_down_for_maintenance(
        &self,
    ) -> Result<bool, super::maintenance::MaintenanceError> {
        self.maintenance_mode()?.active().await
    }

    /// 启动应用。取消等待时保留进度，后续启动调用接续同一次启动。
    pub async fn boot(&mut self) -> Result<(), BootstrapError> {
        self.boot_with_environment(None).await
    }

    pub(crate) async fn boot_with_environment(
        &mut self,
        selected: Option<&str>,
    ) -> Result<(), BootstrapError> {
        self.boot_with_configuration_signal(selected, None).await
    }

    pub(crate) fn use_testing_environment(&self) {
        self.shared
            .testing_environment
            .store(true, Ordering::Relaxed);
    }

    pub(super) async fn boot_with_configuration_signal(
        &mut self,
        selected: Option<&str>,
        configuration_ready: Option<tokio::sync::oneshot::Sender<()>>,
    ) -> Result<(), BootstrapError> {
        self.boot_in_scope(selected, configuration_ready, true)
            .await
    }

    pub(super) async fn boot_without_config_cache(
        &mut self,
        selected: Option<&str>,
    ) -> Result<(), BootstrapError> {
        self.boot_in_scope(selected, None, false).await
    }

    async fn boot_in_scope(
        &mut self,
        selected: Option<&str>,
        configuration_ready: Option<tokio::sync::oneshot::Sender<()>>,
        use_cache: bool,
    ) -> Result<(), BootstrapError> {
        let shared = self.shared.clone();
        if shared.state.load(Ordering::Acquire) == BOOTED {
            if let Some(ready) = configuration_ready {
                let _ = ready.send(());
            }
            return Ok(());
        }
        // 保留启动回调的重入检查，也避免多个应用通过回调互相等待。
        if Self::is_bootstrapping(&shared.container) {
            return if foundation::Application::is_booted(self) {
                Ok(())
            } else {
                Err(BootstrapError::PreviousBootFailed)
            };
        }
        let work = shared
            .boot_work
            .upgrade()
            .ok_or(BootstrapError::PreviousBootFailed)?;
        let mut work = if BOOTSTRAPPING.try_with(|_| ()).is_ok() {
            work.try_lock()
                .map_err(|_| BootstrapError::PreviousBootFailed)?
        } else {
            work.lock().await
        };
        let running = work.get_or_insert_with(|| {
            let mut application = Self {
                shared: shared.clone(),
                _boot_work: None,
            };
            let selected = selected.map(str::to_owned);
            let container = shared.container.clone();
            Box::pin(BOOTSTRAPPING.scope(
                container.clone(),
                crate::support::facades::scope(container, async move {
                    application
                        .boot_application(selected.as_deref(), use_cache)
                        .await
                }),
            ))
        });
        let result = crate::errors::panic::catch(false, async {
            let Some(ready) = configuration_ready else {
                return running.await;
            };
            let mut configuration = shared.configuration_ready.subscribe();
            tokio::select! {
                biased;
                _ = async { drop(configuration.wait_for(|configured| *configured).await) } => {
                    let _ = ready.send(());
                    running.await
                }
                result = &mut *running => {
                    if *shared.configuration_ready.borrow() {
                        let _ = ready.send(());
                    }
                    result
                }
            }
        })
        .await;
        *work = None;
        result.unwrap_or_else(|panic| {
            Err(BootstrapError::LifecycleFailed {
                source: panic.into_error().into(),
            })
        })
    }

    fn read_boot_configuration(
        &self,
        selected: Option<&str>,
        use_cache: bool,
        testing: bool,
        environment_input: EnvironmentOptions,
    ) -> Result<ConfigurationCache, ConfigError> {
        let mut configuration = ConfigurationCache::bootstrap(
            &self.shared.base_path,
            selected,
            use_cache && !self.shared.console_only,
            testing,
            environment_input,
        )?;
        configuration.environment.paths = Arc::downgrade(&self.shared.paths);
        Ok(configuration)
    }

    pub(super) fn load_repository(
        &self,
        environment: &Environment,
        cached: Option<BTreeMap<String, Value>>,
    ) -> Result<Repository, ConfigError> {
        if let Some(values) = cached {
            return Ok(Repository::new(values));
        }
        let repository = LoadConfiguration::bootstrap(
            &self.shared.base_path,
            environment,
            self.shared.load_config,
        )?;
        if let Some(crates) = self.shared.service_crates.get() {
            crate::config::load_sections(&repository, environment, crates)?;
        }
        let providers = self.shared.providers.lock().expect("服务提供者锁中毒");
        let mut eager = providers.iter();
        let mut deferred_index = 0;
        for is_deferred in &self.shared.provider_config_order {
            if *is_deferred {
                self.shared
                    .deferred
                    .get()
                    .expect("延迟服务提供者已装配")
                    .configure(deferred_index, &repository, environment)?;
                deferred_index += 1;
                continue;
            }
            let Some(provider) = eager.next() else {
                break;
            };
            provider
                .config(&repository, environment)
                .map_err(|source| ConfigError::ProviderConfiguration {
                    name: provider.name(),
                    source,
                })?;
        }
        Ok(repository)
    }

    async fn boot_application(
        &mut self,
        selected: Option<&str>,
        use_cache: bool,
    ) -> Result<(), BootstrapError> {
        match self.shared.state.compare_exchange(
            PENDING,
            FAILED,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => {}
            Err(BOOTED) => return Ok(()),
            Err(_) => return Err(BootstrapError::PreviousBootFailed),
        }

        let configuration_failed = |source| BootstrapError::ConfigurationFailed { source };
        let prepared = self
            .shared
            .prepared_configuration
            .lock()
            .expect("应用配置准备锁已损坏")
            .take();
        let testing = self.shared.testing_environment.load(Ordering::Relaxed);
        let environment_input = std::mem::take(
            &mut *self
                .shared
                .environment_input
                .lock()
                .expect("环境配置锁已损坏"),
        );
        let startup_selected = prepared
            .as_ref()
            .filter(|config| config.bound_callbacks)
            .and_then(|config| config.selected.clone());
        let selected = selected.or(startup_selected.as_deref());
        // 同步装配完成的应用不能通过第二次环境选择替换启动回调已读取的配置。
        if prepared.as_ref().is_some_and(|config| {
            config.bound_callbacks && !config.matches(testing, selected, use_cache)
        }) {
            return Err(BootstrapError::LifecycleFailed {
                source: "应用启动配置已定稿，请在调用 create 前选择环境和缓存模式".into(),
            });
        }
        let (cache_path, environment, from_cache, cached, prepared_repository) =
            if let Some(prepared) =
                prepared.filter(|config| config.matches(testing, selected, use_cache))
            {
                (
                    prepared.path,
                    prepared.environment,
                    prepared.cached,
                    None,
                    Some(prepared.repository),
                )
            } else {
                let ConfigurationCache {
                    path,
                    environment,
                    values,
                } = self
                    .read_boot_configuration(selected, use_cache, testing, environment_input)
                    .map_err(configuration_failed)?;
                (path, Arc::new(environment), values.is_some(), values, None)
            };
        self.shared.paths.environment(environment.clone());
        let package_cache = self.shared.base_path.join(
            environment
                .values
                .get("APP_PACKAGES_CACHE")
                .filter(|path| !path.is_empty())
                .map_or_else(|| Path::new("bootstrap/cache/packages.json"), Path::new),
        );
        let _ = self.shared.package_cache_path.set(package_cache);
        let route_cache_path = self.shared.base_path.join(
            environment
                .values
                .get("APP_ROUTES_CACHE")
                .filter(|path| !path.is_empty())
                .map_or_else(
                    || Path::new("storage/framework/cache/routes.json"),
                    Path::new,
                ),
        );
        let event_cache_path = self.shared.base_path.join(
            environment
                .values
                .get("APP_EVENTS_CACHE")
                .filter(|path| !path.is_empty())
                .map_or_else(
                    || Path::new("storage/framework/cache/events.json"),
                    Path::new,
                ),
        );
        let _ = self.shared.event_cache_path.set(event_cache_path);
        self.shared
            .container
            .instance_named("config.cache.path", Arc::new(cache_path))?;
        self.shared
            .container
            .instance_named("config_loaded_from_cache", Arc::new(from_cache))?;
        self.shared
            .container
            .scoped::<crate::config::LocaleOverrides, _>(|_| Ok(Arc::default()))?;
        self.shared
            .container
            .instance(Arc::new(crate::config::ConfigMacroRegistry::default()))?;
        self.shared
            .container
            .singleton::<crate::testing::ParallelTesting, _>(|_| {
                Ok(Arc::new(
                    crate::testing::ParallelTesting::default().with_default_isolation(),
                ))
            })?;
        let config = Arc::new(
            Repository::new(Default::default()).with_owner(Arc::downgrade(&self.shared.container)),
        );
        self.shared
            .container
            .instance_named::<dyn config::Repository>("config", config.clone())?;
        #[cfg(feature = "grpc")]
        let grpc_options = Arc::new(grpc::GrpcServerOptions::default());
        #[cfg(feature = "grpc")]
        self.shared.container.instance(grpc_options.clone())?;
        let loaded = match prepared_repository {
            Some(repository) => repository,
            None => self
                .load_repository(&environment, cached)
                .map_err(configuration_failed)?,
        };
        config.replace_with(loaded);
        #[cfg(feature = "grpc")]
        self.shared
            .container
            .instance(Arc::new(grpc::GrpcClients::new(config.clone())))?;
        self.shared
            .container
            .instance_named("env.file", Arc::new(environment.file.clone()))?;
        self.shared.container.instance(environment)?;
        let name: Arc<str> = match selected {
            Some(name) => Arc::from(name),
            None => match config::Repository::get(config.as_ref(), "app.env") {
                None => Arc::from("production"),
                Some(Value::String(name)) => Arc::from(name),
                Some(_) => {
                    return Err(configuration_failed(ConfigError::InvalidType {
                        key: "app.env".into(),
                        expected: "a string",
                    }));
                }
            },
        };
        if self
            .shared
            .container
            .bound::<crate::testing::RefreshDatabase>()
            && &*name != "testing"
        {
            return Err(BootstrapError::RefreshDatabase(name.to_string()));
        }
        environment_detector::install(&self.shared.container, name)?;
        if self
            .shared
            .public_path
            .read()
            .expect("application path lock poisoned")
            .is_none()
        {
            let key = "app.public_path";
            let directory = config::Repository::get(config.as_ref(), key);
            match directory {
                None | Some(Value::Null) => {}
                Some(Value::String(path)) if !path.trim().is_empty() => {
                    self.use_public_path(path);
                }
                _ => {
                    return Err(configuration_failed(ConfigError::InvalidType {
                        key: key.into(),
                        expected: "a non-empty directory path",
                    }));
                }
            }
        }
        self.shared.configuration_ready.send_replace(true);

        let mut providers = std::mem::take(
            &mut *self
                .shared
                .providers
                .lock()
                .expect("provider list lock poisoned"),
        );
        let deferred = self
            .shared
            .deferred
            .get()
            .expect("provider registry initialized");
        let mut boot_positions = Vec::with_capacity(providers.len());
        for provider in &mut providers {
            let (provider_type, name) = (provider.provider_type(), provider.name());
            run_startup_hook(async { provider.register(self).await })
                .await
                .map_err(|source| match source.downcast_ref::<BootstrapError>() {
                    Some(BootstrapError::Migrations(message)) => {
                        BootstrapError::Migrations(format!("{name} 注册迁移失败，{message}"))
                    }
                    _ => BootstrapError::ProviderRegistrationFailed {
                        provider: provider_type,
                        name,
                        source,
                    },
                })?;
            self.mark_as_registered(provider.as_ref());
            boot_positions.push(deferred.registered_count());
        }
        for name in self
            .shared
            .service_crates
            .get()
            .into_iter()
            .flatten()
            .copied()
            .chain(std::iter::once("app"))
        {
            self.discover_crate(name)
                .await
                .map_err(|source| BootstrapError::ServiceDiscoveryFailed { source })?;
        }
        self.run_lifecycle(0).await?;
        if self.shared.process_logging.load(Ordering::Acquire) {
            self.install_process_logging()
                .map_err(|error| BootstrapError::LifecycleFailed {
                    source: Box::new(error),
                })?;
        }
        self.run_lifecycle(1).await?;
        self.shared.booting_started.store(true, Ordering::Release);
        deferred.boot_prepared().await?;
        let mut previous_position = 0;
        for (provider, position) in providers.iter_mut().zip(boot_positions) {
            if previous_position != position {
                deferred
                    .boot_registration_range(previous_position..position)
                    .await?;
                previous_position = position;
            }
            let (provider_type, name) = (provider.provider_type(), provider.name());
            run_startup_hook(async { provider.boot(self).await })
                .await
                .map_err(|source| match source.downcast::<BootstrapError>() {
                    Ok(error) => *error,
                    Err(source) => BootstrapError::ProviderBootFailed {
                        provider: provider_type,
                        name,
                        source,
                    },
                })?;
        }
        deferred.boot_registered().await?;
        self.run_lifecycle(2).await?;
        if !self.shared.console_only {
            use crate::database::DatabaseServiceProvider;

            self.shared
                .container
                .make::<crate::session::SessionManager>()
                .map_err(|error| BootstrapError::Session(error.to_string()))?
                .validate_driver()
                .map_err(BootstrapError::Session)?;
            crate::testing::RefreshDatabase::prepare(self)
                .await
                .map_err(|source| BootstrapError::ProviderBootFailed {
                    provider: TypeId::of::<DatabaseServiceProvider>(),
                    name: type_name::<DatabaseServiceProvider>(),
                    source: Box::new(source),
                })?;
        }
        crate::localization::default_source::boot(&self.shared.container)
            .await
            .map_err(|source| BootstrapError::LocalizationFailed { source })?;
        let configure = self
            .shared
            .routing_configurator
            .lock()
            .expect("路由配置锁中毒")
            .take();
        if let Some(configure) = configure {
            let config = self.configuration_repository()?;
            let routing = configure(config.as_ref());
            if let Some(path) = routing.normalized_health_path() {
                self.shared
                    .health_path
                    .set(path)
                    .expect("健康路径只配置一次");
            }
            if let Some(register) = routing.command_routes {
                self.shared
                    .command_routes
                    .set(Some(register))
                    .expect("命令路由只配置一次");
            }
            *self
                .shared
                .routing
                .lock()
                .expect("application routing lock poisoned") = Some(routing);
        }
        // 纯命令应用不会装配 HTTP 路由，须在取走扩展路由前选定命令文件。
        self.shared.command_routes.get_or_init(|| {
            self.shared
                .package_http
                .lock()
                .expect("扩展 HTTP 配置锁中毒")
                .1
                .command_routes()
        });
        if !self.shared.console_only {
            self.boot_routes(
                route_cache_path,
                #[cfg(feature = "grpc")]
                grpc_options,
            )?;
        }

        *self
            .shared
            .providers
            .lock()
            .expect("provider list lock poisoned") = providers;
        self.shared
            .deferred
            .get()
            .expect("provider registry initialized")
            .boot_registered()
            .await?;
        self.shared.state.store(FINALIZING_BOOT, Ordering::Release);
        self.run_lifecycle(3).await?;
        // booted 可注册驱动并改写配置。以下校验读取最终设置。
        if !self.shared.console_only {
            self.shared
                .container
                .make::<crate::hashing::HashManager>()
                .map_err(|error| BootstrapError::Hashing(error.to_string()))?
                .validate_configuration()
                .map_err(BootstrapError::Hashing)?;
            self.shared
                .container
                .make::<crate::cache::CacheManager>()?
                .validate_drivers()
                .map_err(BootstrapError::Cache)?;
            let config = self.configuration_repository()?;
            if config.get("search").is_some() {
                self.shared
                    .container
                    .make::<crate::search::SearchRuntime>()?
                    .validate(config.as_ref())
                    .map_err(|error| BootstrapError::Search(error.to_string()))?;
            }
            let queues = self.shared.container.make::<crate::queue::QueueManager>()?;
            queues.validate_drivers().map_err(BootstrapError::Queue)?;
            self.shared
                .container
                .make::<crate::broadcasting::BroadcastManager>()?
                .validate(&queues)
                .map_err(BootstrapError::Broadcast)?;
            self.shared
                .container
                .make::<crate::mail::MailManager>()?
                .validate_drivers(&queues)
                .map_err(BootstrapError::Mail)?;
            let workflow = crate::config::workflow::Workflow::read(config.as_ref())
                .map_err(|error| BootstrapError::Workflow(error.to_string()))?;
            self.shared
                .container
                .make::<crate::workflow::StoreManager>()?
                .validate(&workflow)
                .map_err(|error| BootstrapError::Workflow(error.to_string()))?;
        }
        self.shared
            .static_commands
            .validate(self.version())
            .map_err(|source| BootstrapError::CommandRegistrationFailed { source })?;
        self.shared
            .container
            .make::<crate::task::ticks::Registry>()?
            .validate(&self.shared.container)
            .map_err(BootstrapError::Ticks)?;
        let schedule = self
            .shared
            .registered_schedule
            .lock()
            .expect("调度注册锁中毒")
            .registration_snapshot();
        schedule
            .validate(&self.shared.container)
            .map_err(|error| BootstrapError::Schedule(error.to_string()))?;
        self.shared.state.store(BOOTED, Ordering::Release);
        Ok(())
    }

    fn boot_routes(
        &self,
        route_cache_path: PathBuf,
        #[cfg(feature = "grpc")] grpc_options: Arc<grpc::GrpcServerOptions>,
    ) -> Result<(), BootstrapError> {
        let configuration_failed = |source| BootstrapError::ConfigurationFailed { source };
        let routing_failed = |source| BootstrapError::RoutingFailed { source };
        let routing = self
            .shared
            .routing
            .lock()
            .expect("application routing lock poisoned")
            .take()
            .unwrap_or_default();
        let packages = std::mem::take(
            &mut self
                .shared
                .package_http
                .lock()
                .expect("扩展 HTTP 配置锁中毒")
                .1,
        );
        let routing = packages.merge(routing);
        if let Some(path) = routing.normalized_health_path() {
            self.shared.health_path.get_or_init(|| path);
        }
        let routing_config = self.configuration_repository()?;
        let api_prefix = routing
            .resolve_api_prefix(routing_config.as_ref())
            .map_err(configuration_failed)?;
        let health = self.shared.health_path.get();
        let mut routes = routing
            .register(self, &api_prefix)
            .map_err(routing_failed)?;
        self.shared
            .api_prefix
            .set(api_prefix)
            .expect("application API prefix resolved once");
        let package_routes = self
            .shared
            .package_routes
            .lock()
            .expect("package route list lock poisoned")
            .take()
            .expect("package routes assembled once");
        for register in package_routes {
            crate::support::facades::Route::register(&mut routes, self, register)
                .map_err(routing_failed)?;
        }
        routes
            .mount_static("/", &self.public_path())
            .map_err(routing_failed)?;
        routes.resolve_static_directories(&self.shared.base_path);
        let config = self.configuration_repository()?;
        crate::filesystem::register_signed_routes(&mut routes, config.as_ref())
            .map_err(routing_failed)?;
        crate::workflow::routes(&mut routes).map_err(routing_failed)?;
        routes.validate_unique_routes().map_err(routing_failed)?;
        if let Some(uri) = health {
            if routes.has_health_route_conflict(uri) {
                return Err(routing_failed(
                    crate::routing::RoutingError::ConflictingHealthRoute { uri: uri.clone() },
                ));
            }
            routes
                .try_on(
                    &[crate::http::Method::GET],
                    uri,
                    super::http::HealthCheck::new(self.container_handle()),
                )
                .map_err(routing_failed)?;
        }
        let loaded = routes.load_cache(&route_cache_path);
        self.shared
            .route_cache
            .set((route_cache_path, loaded))
            .expect("application route cache loaded once");
        self.shared.container.instance_named(
            "url",
            Arc::new(
                crate::routing::UrlGenerator::new(routes.url_routes(), config.clone())
                    .with_owner(Arc::downgrade(&self.container_handle())),
            ),
        )?;
        self.shared
            .container
            .alias("url", ServiceKey::typed::<crate::routing::UrlGenerator>())?;
        let mut middleware = self.configured_middleware().clone();
        middleware
            .configure_web(config.as_ref())
            .map_err(configuration_failed)?;
        let route_table = routes
            .route_table(&middleware.registry, &middleware.set_locale)
            .map_err(routing_failed)?;
        let auth_crates = if self.shared.container.bound::<AuthPageCrates>() {
            self.shared.container.make::<AuthPageCrates>()?
        } else {
            Arc::default()
        };
        let pages = AuthPages::discover(
            &route_table,
            self.shared.service_crates.get().map_or(&[], Vec::as_slice),
            &auth_crates,
        )
        .map_err(routing_failed)?;
        crate::auth::Registry::install(&self.shared.container, pages)?;
        self.shared.container.instance(Arc::new(pages))?;
        self.shared
            .routes
            .lock()
            .expect("application routes lock poisoned")
            .pending = Some(routes);
        #[cfg(feature = "grpc")]
        let grpc = self
            .shared
            .grpc_registrar
            .lock()
            .expect("gRPC registration lock poisoned")
            .take();
        #[cfg(feature = "grpc")]
        if let Some(register) = grpc {
            let mut routes = grpc::RoutesBuilder::default();
            register(self, &mut routes)
                .map_err(|source| BootstrapError::GrpcRegistrationFailed { source })?;
            self.register_runner(Arc::new(grpc::ConfiguredServer::new(
                routes.routes(),
                config,
                grpc_options,
            )));
        }

        self.shared
            .route_table
            .set(route_table)
            .expect("应用路由表只装配一次");

        Ok(())
    }
}

fn executable_base_path() -> io::Result<PathBuf> {
    let mut path = std::env::current_exe()?.canonicalize()?;
    if !path.pop() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "executable has no parent directory",
        ));
    }
    Ok(path)
}

impl foundation::Application for Application {
    type Container = Container;

    fn base_path(&self) -> &Path {
        &self.shared.base_path
    }
    fn config(
        &self,
    ) -> Result<Arc<dyn config::Repository>, crate::contracts::container::BindingResolutionError>
    {
        self.configuration_repository()
    }
    fn container(&self) -> &Container {
        &self.shared.container
    }
    fn is_booted(&self) -> bool {
        match self.shared.state.load(Ordering::Acquire) {
            BOOTED => true,
            FINALIZING_BOOT => Self::is_bootstrapping(&self.shared.container),
            _ => false,
        }
    }
    fn lang_path(&self, path: &str) -> PathBuf {
        self.shared.paths.lang_path(path)
    }
    fn storage_path(&self, path: &str) -> PathBuf {
        self.shared.paths.storage_path(path)
    }
}
