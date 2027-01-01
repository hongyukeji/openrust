#[cfg(feature = "grpc")]
use crate::grpc;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    future::Future,
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use super::routing::ChannelRoutes;
use super::{Exceptions, Middleware, Routing};
use crate::{
    config::{Environment, EnvironmentOptions, EnvironmentSource},
    console::{Application as Artisan, ConsoleError},
    contracts::{config::Repository, container::Container as _, foundation::Application as _},
    database::{
        SchemaDumps,
        migrations::{MigrationRegistry, Migrations},
        seeder::{__CompiledSeeder, CompiledSeeders, SeederEntry, SeederRegistry, compiled_seeder},
    },
    foundation::{
        Application, BootstrapError, ProviderRegistrar, Runner,
        application::{
            CommandRegistrar, HttpBootstrap, LifecycleCallback, MiddlewareConfigurator,
            RunnerRegistrar,
        },
        bootstrap::ConfigLoader,
    },
    support::ServiceProvider,
};

type StartupConfiguration<T> = Box<dyn FnOnce(&mut T, &crate::config::Config)>;

enum StartupCallback {
    Commands(usize, StartupConfiguration<crate::console::Commands>),
    Schedule(usize, StartupConfiguration<crate::schedule::Schedule>),
    Auth(usize, StartupConfiguration<crate::auth::AuthConfig>),
    Routing(StartupConfiguration<crate::routing::Routing>),
    Middleware(StartupConfiguration<Middleware>),
}

/// Collects the configuration used to create an application.
pub struct ApplicationBuilder {
    base_path: PathBuf,
    source_root: Option<&'static str>,
    environment: EnvironmentOptions,
    lifecycle: [Vec<LifecycleCallback>; 4],
    schedule_configurators: Vec<super::super::application::ScheduleConfigurator>,
    load_config: ConfigLoader,
    providers: Vec<Box<dyn ServiceProvider>>,
    console_only: bool,
    testing_environment: bool,
    packages: crate::foundation::PackageManifest,
    migrations: Migrations,
    schema_dumps: Option<SchemaDumps>,
    seeders: Option<&'static [SeederEntry]>,
    refresh_database: bool,
    seed_once: Option<&'static __CompiledSeeder>,
    test_seeders: Vec<crate::testing::TestSeeder>,
    routing: Option<Routing>,
    startup: Vec<StartupCallback>,
    channels: Option<ChannelRoutes>,
    middleware_configurators: Vec<MiddlewareConfigurator>,
    commands: CommandRegistrar,
    command_types: Vec<crate::foundation::console::command_types::CommandType>,
    service_crates: Vec<&'static str>,
    #[cfg(feature = "grpc")]
    grpc: Option<grpc::Registrar>,
    exceptions: Option<Exceptions>,
    runners: Option<RunnerRegistrar>,
}

/// 应用启动钩子可返回空值或应用错误。
pub trait BootCallbackResult {
    #[doc(hidden)]
    fn into_result(self) -> crate::support::ProviderResult;
}

impl BootCallbackResult for () {
    fn into_result(self) -> crate::support::ProviderResult {
        Ok(())
    }
}

impl BootCallbackResult for crate::Result<()> {
    fn into_result(self) -> crate::support::ProviderResult {
        self.map_err(Into::into)
    }
}

impl ApplicationBuilder {
    pub(crate) fn new(base_path: PathBuf) -> Self {
        Self {
            base_path,
            source_root: None,
            environment: EnvironmentOptions::default(),
            lifecycle: Default::default(),
            schedule_configurators: Vec::new(),
            load_config: |_, _| Ok(BTreeMap::new()),
            providers: Vec::new(),
            console_only: false,
            testing_environment: false,
            packages: Default::default(),
            migrations: Migrations::default(),
            schema_dumps: None,
            seeders: None,
            refresh_database: false,
            seed_once: None,
            test_seeders: Vec::new(),
            routing: None,
            startup: Vec::new(),
            channels: None,
            middleware_configurators: Vec::new(),
            commands: Box::new(|_, _| Ok(())),
            command_types: Vec::new(),
            service_crates: Vec::new(),
            #[cfg(feature = "grpc")]
            grpc: None,
            exceptions: None,
            runners: None,
        }
    }

    /// 源码运行时使用项目根目录，独立部署时使用可执行文件目录。
    pub fn with_source_root(mut self, root: &'static str) -> Self {
        self.source_root = Some(root);
        self
    }

    /// 使用显式环境快照读取配置。
    pub fn replace_env(mut self, environment: Environment) -> Self {
        self.environment.source = EnvironmentSource::Replaced(environment);
        self
    }

    /// 以指定目录为应用根，读取测试环境并填充本地测试默认值。
    pub fn for_testing(mut self, base_path: impl AsRef<Path>) -> Self {
        self.source_root = None;
        self.base_path = base_path.as_ref().to_owned();
        self.environment.source = EnvironmentSource::Testing;
        self.testing_environment = true;
        self
    }

    pub(crate) fn testing_environment(mut self) -> Self {
        self.testing_environment = true;
        self
    }

    /// 在测试环境中迁移独立的 SQLite、MySQL 或 PostgreSQL 测试库，测试结束后回滚写入。
    pub fn refresh_database(mut self) -> Self {
        self.refresh_database = true;
        self
    }

    /// 在迁移后为独立测试数据库播种一次，保留已提交的基线数据。
    ///
    /// 需要启用 `refresh_database`。再次设置会替换先前的函数。
    ///
    /// # Panics
    ///
    /// 传入的函数未使用 `#[seeder]` 登记时会 panic。
    #[track_caller]
    pub fn seed_once<S, F>(mut self, seeder: S) -> Self
    where
        S: Fn() -> F,
        F: std::future::Future,
    {
        self.seed_once = Some(compiled_seeder(&seeder).unwrap_or_else(|| {
            panic!(
                "seed_once 需要 #[seeder] 登记的函数：{}",
                std::any::type_name::<S>()
            )
        }));
        self
    }

    /// 在每次应用测试的事务内运行播种函数，需要启用 `refresh_database`。
    pub fn seed<S, F>(mut self, seeder: S) -> Self
    where
        S: FnOnce() -> F + Send + 'static,
        F: std::future::Future<Output = crate::support::ProviderResult> + Send + 'static,
    {
        self.test_seeders.push(Box::new(move || Box::pin(seeder())));
        self
    }

    /// 覆盖此应用读取的一个环境值。
    pub fn with_env(self, key: impl Into<String>, value: impl Into<OsString>) -> Self {
        self.with_envs([(key, value)])
    }

    /// 覆盖此应用读取的环境值，重复键以后一次声明为准。
    pub fn with_envs<K: Into<String>, V: Into<OsString>>(
        mut self,
        values: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        self.environment.overrides.extend(
            values
                .into_iter()
                .map(|(key, value)| (key.into(), value.into())),
        );
        self
    }

    pub fn registered(
        mut self,
        callback: impl FnOnce(&Application) -> crate::support::ProviderResult + Send + 'static,
    ) -> Self {
        self.lifecycle[0].push(LifecycleCallback::Sync(Box::new(callback)));
        self
    }

    /// 按编译期用户提供器配置应用的会话认证。
    pub fn with_auth(
        mut self,
        configure: impl FnOnce(&mut crate::auth::AuthConfig, &crate::config::Config) + 'static,
    ) -> Self {
        let index = self.lifecycle[0].len();
        self.lifecycle[0].push(LifecycleCallback::Sync(Box::new(|_| Ok(()))));
        self.startup
            .push(StartupCallback::Auth(index, Box::new(configure)));
        self
    }

    /// 配置当前应用页面头部的默认值与错误页元数据。
    pub fn with_head(
        self,
        configure: impl FnOnce(&mut crate::head::HeadConfig, &dyn Repository) + Send + Sync + 'static,
    ) -> Self {
        self.registered(move |application| {
            let repository = application.configuration_repository()?;
            let mut head = crate::head::HeadConfig::default();
            configure(&mut head, repository.as_ref());
            head.install(&application.container_handle())?;
            Ok(())
        })
    }

    /// 在 Provider 注册后，按最终应用配置声明视图。
    pub fn with_views(
        self,
        configure: impl FnOnce(&mut crate::view::ViewConfig, &dyn Repository) + Send + Sync + 'static,
    ) -> Self {
        self.registered(move |app| {
            let repository = app.configuration_repository()?;
            let mut views = crate::view::ViewConfig::default();
            configure(&mut views, repository.as_ref());
            views.install(app, crate::view::ViewOrigin::Application)
        })
    }

    /// 在 Provider 与工厂发现后声明服务。与 `registered` 一起按声明顺序执行。
    pub fn with_services(
        mut self,
        configure: impl FnOnce(&mut crate::container::Registrar<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.lifecycle[0].push(LifecycleCallback::Services(Box::new(configure)));
        self
    }

    /// 发现指定 crate 声明的服务工厂。工厂在 Provider 注册后、应用注册回调前装配。
    pub fn discover_services(mut self, crate_name: &'static str) -> Self {
        self.service_crates.push(crate_name);
        self
    }
    pub fn booting(
        mut self,
        callback: impl FnOnce(&Application) -> crate::support::ProviderResult + Send + Sync + 'static,
    ) -> Self {
        self.lifecycle[1].push(LifecycleCallback::Sync(Box::new(callback)));
        self
    }
    /// 等待所有服务提供者启动后，按注册顺序执行异步钩子。
    pub fn booted<F, Fut, R>(mut self, callback: F) -> Self
    where
        F: FnOnce(Arc<crate::container::Container>) -> Fut + Send + 'static,
        Fut: Future<Output = R> + Send + 'static,
        R: BootCallbackResult + 'static,
    {
        self.lifecycle[3].push(LifecycleCallback::Async(Box::new(move |container| {
            Box::pin(async move { callback(container).await.into_result() })
        })));
        self
    }

    /// 注册使用 Application 引用的同步启动钩子。
    pub fn booted_sync(
        mut self,
        callback: impl FnOnce(&Application) -> crate::support::ProviderResult + Send + Sync + 'static,
    ) -> Self {
        self.lifecycle[3].push(LifecycleCallback::Sync(Box::new(callback)));
        self
    }

    /// Rust 按类型注册单项工厂，可连续调用以声明多个绑定。
    pub fn with_bindings<T, F>(self, factory: F) -> Self
    where
        T: ?Sized + Send + Sync + 'static,
        F: Fn(
                &crate::container::Container,
            ) -> Result<Arc<T>, crate::contracts::container::BindingResolutionError>
            + Send
            + Sync
            + 'static,
    {
        self.registered(move |app| {
            app.container_handle().bind::<T, _>(factory)?;
            Ok(())
        })
    }
    pub fn with_singletons<T, F>(self, factory: F) -> Self
    where
        T: ?Sized + Send + Sync + 'static,
        F: Fn(
                &crate::container::Container,
            ) -> Result<Arc<T>, crate::contracts::container::BindingResolutionError>
            + Send
            + Sync
            + 'static,
    {
        self.registered(move |app| {
            app.container_handle().singleton::<T, _>(factory)?;
            Ok(())
        })
    }
    pub fn with_scoped_singletons<T, F>(self, factory: F) -> Self
    where
        T: ?Sized + Send + Sync + 'static,
        F: Fn(
                &crate::container::Container,
            ) -> Result<Arc<T>, crate::contracts::container::BindingResolutionError>
            + Send
            + Sync
            + 'static,
    {
        self.registered(move |app| {
            app.container_handle().scoped::<T, _>(factory)?;
            Ok(())
        })
    }
    /// 使用最终应用配置声明计划任务。
    pub fn with_schedule(
        mut self,
        configure: impl FnOnce(&mut crate::schedule::Schedule, &crate::config::Config) + 'static,
    ) -> Self {
        let index = self.lifecycle[0].len();
        self.lifecycle[0].push(LifecycleCallback::Sync(Box::new(|_| Ok(()))));
        self.startup
            .push(StartupCallback::Schedule(index, Box::new(configure)));
        self
    }

    /// 在 Artisan 注册阶段声明任务，并传播配置错误。
    pub fn with_schedule_fallible(
        mut self,
        callback: impl Fn(
            &mut crate::console::scheduling::Schedule,
        ) -> Result<(), crate::console::ConsoleError>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.schedule_configurators.push(Box::new(callback));
        self
    }
    pub fn prefers_json_responses(self, prefer: bool) -> Self {
        if prefer {
            self.booted_sync(|app| {
                app.shared
                    .prefer_json
                    .store(true, std::sync::atomic::Ordering::Release);
                Ok(())
            })
        } else {
            self
        }
    }

    pub fn with_config(mut self, load: ConfigLoader) -> Self {
        self.load_config = load;
        self
    }

    pub fn with_providers(mut self, providers: Vec<Box<dyn ServiceProvider>>) -> Self {
        self.providers.extend(providers);
        self
    }

    /// 调用闭包向应用追加 Provider，包 Provider 仍先于应用 Provider 装配。
    pub fn with_providers_config(
        mut self,
        configure: impl FnOnce(&mut ProviderRegistrar<'_>),
    ) -> Self {
        configure(&mut ProviderRegistrar(&mut self.providers));
        self
    }

    /// 仅启动控制台及其基础服务，额外服务由应用显式注册。
    pub fn with_console_only(mut self) -> Self {
        self.console_only = true;
        self
    }

    /// Installs the package catalog generated for this application's Cargo target.
    pub fn with_packages(mut self, manifest: crate::foundation::PackageManifest) -> Self {
        self.packages = manifest;
        self
    }

    /// 追加一组应用迁移，构建时统一检查各组迁移名称。
    pub fn with_migrations(mut self, entries: impl Into<Migrations>) -> Self {
        self.migrations.add(entries);
        self
    }

    /// 为当前应用登记编译嵌入的 Schema 快照。
    pub fn with_schema(mut self, dumps: SchemaDumps) -> Self {
        self.schema_dumps = Some(dumps);
        self
    }

    /// Registers the application's compiled seeder entries for Artisan.
    pub fn with_seeders(mut self, entries: &'static [SeederEntry]) -> Self {
        self.seeders = Some(entries);
        self
    }

    /// 在服务提供者注册后使用最终配置发现编译期播种函数。
    pub fn with_compiled_seeders(
        self,
        configure: impl FnOnce(&mut crate::database::Seeders, &dyn Repository) + Send + Sync + 'static,
    ) -> Self {
        self.registered(move |app| {
            let mut seeders = crate::database::Seeders::default();
            let config = app.configuration_repository()?;
            configure(&mut seeders, config.as_ref());
            seeders.install(app)
        })
    }

    /// 使用最终应用配置登记周期任务。
    pub fn with_ticks(
        self,
        configure: impl FnOnce(&mut crate::task::Ticks, &dyn Repository) + Send + Sync + 'static,
    ) -> Self {
        self.registered(move |app| {
            let mut ticks = crate::task::Ticks::default();
            let config = app.configuration_repository()?;
            configure(&mut ticks, config.as_ref());
            ticks.install(&app.container_handle())
        })
    }

    /// 读取最终配置，在扩展注册的日志层之后追加应用日志层。
    pub fn with_logging(
        self,
        configure: impl FnOnce(&mut crate::foundation::LogLayers, &dyn Repository)
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.registered(move |app| {
            let config = app.configuration_repository()?;
            let mut layers = crate::foundation::LogLayers::default();
            configure(&mut layers, config.as_ref());
            app.register_log_layers(layers)?;
            Ok(())
        })
    }

    /// 在 Provider 注册和应用监听器发现完成后、Provider 启动前登记监听器。
    pub fn with_events(
        self,
        configure: impl FnOnce(&mut crate::event::Dispatcher, &dyn Repository) + Send + Sync + 'static,
    ) -> Self {
        self.registered(move |app| {
            let mut events = crate::event::Dispatcher::for_application(app)?;
            let config = app.configuration_repository()?;
            configure(&mut events, config.as_ref());
            Ok(())
        })
    }

    /// Adds a compiled manifest of event listeners to application boot.
    pub fn with_event_manifest(
        mut self,
        manifest: crate::foundation::events::DiscoverEvents,
    ) -> Self {
        self.providers.push(Box::new(
            crate::foundation::support::providers::EventServiceProvider::new(manifest),
        ));
        self
    }

    /// Adds custom runners after provider contributions.
    pub fn with_runners(
        mut self,
        runners: impl FnOnce() -> Vec<Arc<dyn Runner>> + Send + 'static,
    ) -> Self {
        self.runners = Some(Box::new(runners));
        self
    }

    pub fn with_routing(
        mut self,
        configure: impl FnOnce(&mut crate::routing::Routing, &crate::config::Config) + 'static,
    ) -> Self {
        self.startup
            .push(StartupCallback::Routing(Box::new(configure)));
        self
    }

    /// 使用宿主预先构建的路由文件集合。
    pub fn with_route_files(mut self, routing: Routing) -> Self {
        self.routing = Some(routing);
        self.startup
            .retain(|callback| !matches!(callback, StartupCallback::Routing(_)));
        self
    }

    /// Enables broadcast authentication and loads the application's channel rules.
    pub fn with_broadcasting(
        mut self,
        register: fn() -> crate::broadcasting::BroadcastResult<()>,
    ) -> Self {
        self.channels = Some(ChannelRoutes::Legacy(register));
        self
    }

    /// 按声明顺序应用安装器生成的可选扩展。
    pub fn with_extension(self, configure: impl FnOnce(Self) -> Self) -> Self {
        configure(self)
    }

    /// Registers gRPC services during application boot.
    #[cfg(feature = "grpc")]
    pub fn with_grpc(mut self, register: grpc::Registrar) -> Self {
        self.grpc = Some(register);
        self
    }

    /// Configures this application’s middleware when the configuration is first needed.
    pub fn with_middleware(
        mut self,
        configure: impl FnOnce(&mut crate::http::MiddlewareConfig, &crate::config::Config) + 'static,
    ) -> Self {
        self.startup
            .push(StartupCallback::Middleware(Box::new(configure)));
        self
    }

    /// 在服务提供者注册后，按应用最终配置声明命令。多次调用按顺序生效。
    pub fn with_commands(
        mut self,
        configure: impl FnOnce(&mut crate::console::Commands, &crate::config::Config) + 'static,
    ) -> Self {
        let index = self.lifecycle[0].len();
        self.lifecycle[0].push(LifecycleCallback::Sync(Box::new(|_| Ok(()))));
        self.startup
            .push(StartupCallback::Commands(index, Box::new(configure)));
        self
    }

    /// Registers application commands when Artisan starts.
    pub fn with_artisan_commands(
        mut self,
        register: fn(&mut Artisan) -> Result<(), ConsoleError>,
    ) -> Self {
        self.commands = Box::new(move |artisan, _| register(artisan));
        self
    }

    /// 在 Artisan 装配命令时读取应用配置。应用命令在套件命令之后注册。
    /// 与 `with_artisan_commands` 共享注册入口，最后一次配置生效。
    pub fn with_commands_config(
        mut self,
        register: impl Fn(&mut Artisan, &dyn Repository) -> Result<(), ConsoleError>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.commands = Box::new(move |artisan, app| {
            let config = app
                .configuration_repository()
                .map_err(ConsoleError::from_source)?;
            register(artisan, config.as_ref())
        });
        self
    }

    /// 通过应用容器构造并注册命令类型，复用同一应用的实际命令实例。
    pub fn with_command<C: crate::console::ArtisanCommand + 'static>(mut self) -> Self {
        let command = crate::foundation::console::command_types::CommandType::of::<C>();
        if !self
            .command_types
            .iter()
            .any(|entry| entry.id == command.id)
        {
            self.command_types.push(command);
        }
        self
    }

    /// 在服务提供者登记之后，使用最终配置声明应用的异常处理规则。
    pub fn with_errors(
        self,
        configure: impl FnOnce(&mut crate::errors::Errors, &dyn Repository) + Send + Sync + 'static,
    ) -> Self {
        self.registered(move |app| {
            let config = app.configuration_repository()?;
            let mut errors = crate::errors::Errors::default();
            configure(&mut errors, config.as_ref());
            errors.install(app.container(), crate::errors::ErrorOrigin::Application)?;
            Ok(())
        })
    }

    /// Configures exception rendering for the HTTP kernel.
    pub fn with_exceptions(mut self, configure: impl FnOnce(&mut Exceptions)) -> Self {
        configure(self.exceptions.get_or_insert_with(Exceptions::default));
        self
    }

    #[track_caller]
    pub fn create(self) -> Application {
        self.try_create().unwrap_or_else(|error| panic!("{error}"))
    }

    /// 预检显式环境和数据库刷新。继承进程环境时保留 Artisan 启动时选择环境的能力。
    pub fn try_create(mut self) -> Result<Application, BootstrapError> {
        let refresh = self.refresh_database;
        let explicit = !matches!(&self.environment.source, EnvironmentSource::Inherited)
            || !self.environment.overrides.is_empty();
        let callbacks = std::mem::take(&mut self.startup);
        let configure_routing = callbacks
            .iter()
            .any(|callback| matches!(callback, StartupCallback::Routing(_)));
        let mut routing = super::PackageRouting(if configure_routing {
            self.routing.take().unwrap_or_default()
        } else {
            Routing::default()
        });
        let channels = if configure_routing {
            self.channels.take()
        } else {
            None
        };
        let selected = crate::foundation::entry::startup_options();
        let testing = self.testing_environment;
        let app = self.assemble()?;
        if testing {
            app.use_testing_environment();
        }
        if explicit
            || refresh
            || !callbacks.is_empty()
            || selected.environment.is_some()
            || !selected.use_cache
        {
            let bound_callbacks = !callbacks.is_empty();
            app.prepare_startup_configuration(
                refresh,
                selected.environment.as_deref(),
                selected.use_cache,
                bound_callbacks,
                |config| {
                    let mut original_registry = None;
                    for callback in callbacks {
                        match callback {
                            StartupCallback::Commands(index, apply) => {
                                let mut commands = crate::console::Commands::default();
                                apply(&mut commands, config);
                                app.shared.lifecycle.lock().expect("应用生命周期锁中毒")[0]
                                    [index] = LifecycleCallback::Sync(Box::new(move |app| {
                                    app.shared.static_commands.extend(commands);
                                    Ok(())
                                }));
                            }
                            StartupCallback::Schedule(index, apply) => {
                                let mut schedule = crate::schedule::Schedule::default();
                                apply(&mut schedule, config);
                                app.shared.lifecycle.lock().expect("应用生命周期锁中毒")[0]
                                    [index] = LifecycleCallback::Sync(Box::new(move |app| {
                                    app.append_schedule(schedule);
                                    Ok(())
                                }));
                            }
                            StartupCallback::Auth(index, apply) => {
                                let mut auth = crate::auth::AuthConfig::default();
                                apply(&mut auth, config);
                                // 绑定容器依赖仍在 Provider 注册之后，回调本身在调用线程完成。
                                app.shared.lifecycle.lock().expect("应用生命周期锁中毒")[0]
                                    [index] = LifecycleCallback::Sync(Box::new(move |app| {
                                    let repository = app.configuration_repository()?;
                                    auth.install(app, repository.as_ref())
                                }));
                            }
                            StartupCallback::Routing(apply) => apply(&mut routing, config),
                            StartupCallback::Middleware(apply) => {
                                let mut http = app
                                    .shared
                                    .package_http
                                    .lock()
                                    .expect("扩展 HTTP 配置锁中毒");
                                original_registry.get_or_insert_with(|| http.0.registry.clone());
                                apply(&mut http.0, config);
                            }
                        }
                    }
                    if let Some(registry) = original_registry {
                        let edits = app
                            .shared
                            .package_http
                            .lock()
                            .expect("扩展 HTTP 配置锁中毒")
                            .0
                            .defer_stack_edits(registry);
                        app.shared
                            .middleware_configurators
                            .lock()
                            .expect("中间件配置锁中毒")
                            .push(edits);
                    }
                    Ok(())
                },
            )?;
        }
        if configure_routing {
            let routing = if let Some(channels) = channels {
                routing.0.channel_routes(channels)
            } else {
                routing.0
            };
            *app.shared
                .routing_configurator
                .lock()
                .expect("路由配置锁中毒") = Some(Box::new(move |_| routing));
        }
        Ok(app)
    }

    fn assemble(mut self) -> Result<Application, BootstrapError> {
        if self.seed_once.is_some() && !self.refresh_database {
            return Err(BootstrapError::SeedOnceWithoutRefresh);
        }
        self.migrations
            .validate()
            .map_err(BootstrapError::Migrations)?;
        if let Some(root) = self.source_root {
            self.base_path = Application::infer_source_base_path(root)?;
        }
        let invalid_path = |source| BootstrapError::InvalidBasePath {
            path: self.base_path.clone(),
            source,
        };
        let base_path = self.base_path.canonicalize().map_err(invalid_path)?;
        if !base_path.is_dir() {
            return Err(invalid_path(io::Error::new(
                io::ErrorKind::NotADirectory,
                "expected a directory",
            )));
        }
        let routing = match self.channels {
            Some(register) => Some(self.routing.unwrap_or_default().channel_routes(register)),
            None => self.routing,
        };
        if let Some(path) = routing.as_ref().and_then(Routing::health_path) {
            let path = path.trim_matches('/');
            let path = if path.is_empty() { "/" } else { path }.to_owned();
            self.middleware_configurators
                .push(Box::new(move |middleware, _| {
                    middleware.prevent_requests_during_maintenance([path]);
                }));
        }
        let mut providers = self.packages.providers();
        providers.extend(self.providers);
        let application = Application::new(
            base_path,
            self.load_config,
            providers,
            HttpBootstrap {
                routing,
                middleware: self.middleware_configurators,
                exceptions: self.exceptions,
            },
            self.commands,
            self.console_only,
        );
        *application
            .shared
            .environment_input
            .lock()
            .expect("环境配置锁已损坏") = self.environment;
        *application
            .shared
            .lifecycle
            .lock()
            .expect("应用生命周期锁中毒") = self.lifecycle;
        *application
            .shared
            .schedule_configurators
            .lock()
            .expect("调度配置锁中毒") = self.schedule_configurators;
        let _ = application.shared.package_manifest.set(self.packages);
        let compiled =
            CompiledSeeders::discover(&self.service_crates, self.seeders.unwrap_or_default())?;
        let _ = application.shared.service_crates.set(self.service_crates);
        let container = &application.shared.container;
        if let Some(compiled) = compiled {
            container.instance(Arc::new(compiled))?;
        }
        if !self.command_types.is_empty() {
            container.instance(Arc::new(
                crate::foundation::console::command_types::CommandTypeCatalog(self.command_types),
            ))?;
        }
        let mut groups = self.migrations.0.into_iter();
        if let Some(entries) = groups.next() {
            container.instance(Arc::new(MigrationRegistry(entries)))?;
            if groups.len() != 0 {
                container.instance(Arc::new(crate::database::migrations::AdditionalMigrations(
                    std::sync::RwLock::new(Migrations(groups.collect())),
                )))?;
            }
        }
        if let Some(dumps) = self.schema_dumps {
            container.instance(Arc::new(dumps))?;
        }
        if let Some(entries) = self.seeders {
            container.instance(Arc::new(SeederRegistry(entries)))?;
        }
        if self.refresh_database {
            container.instance(Arc::new(crate::testing::RefreshDatabase::new(
                self.seed_once,
            )))?;
        }
        if !self.test_seeders.is_empty() {
            container.instance(Arc::new(crate::testing::TestSeeders(
                self.test_seeders.into(),
            )))?;
        }
        #[cfg(feature = "grpc")]
        {
            *application
                .shared
                .grpc_registrar
                .lock()
                .expect("gRPC registration lock poisoned") = self.grpc;
        }
        application.set_custom_runners(self.runners);
        Ok(application)
    }
}
