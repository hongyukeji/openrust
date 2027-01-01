use std::sync::Arc;

use crate::{
    broadcasting::{BroadcastController, BroadcastResult},
    config::{ConfigError, Value},
    console::ConsoleError,
    contracts::{config::Repository, foundation::Application as _},
    embed::{Embedded, plain_path},
    foundation::Application,
    routing::{Group, RouteGroup, Router, RoutingError},
    support::facades::Route,
};

type CustomRoutes = fn(&Application) -> Result<Router, RoutingError>;
type RouteRegistration =
    Box<dyn FnOnce(&mut Router, &Application) -> Result<(), RoutingError> + Send>;
pub(in crate::foundation) type CommandRoutes = fn() -> Result<(), ConsoleError>;
type ChannelRegistration = Box<dyn FnOnce(&mut crate::broadcast::Channels) + Send>;
pub(super) enum ChannelRoutes {
    Legacy(fn() -> BroadcastResult<()>),
    Typed(ChannelRegistration),
}
pub(in crate::foundation) type RoutingConfigurator =
    Box<dyn FnOnce(&crate::config::Config) -> Routing + Send>;

/// 适配显式 Router 回调及已有的无参路由文件。
#[doc(hidden)]
pub trait RouteFileRegistration<Arguments>: Send + 'static {
    fn register(self, router: &mut Router, application: &Application) -> Result<(), RoutingError>;
}

impl<F> RouteFileRegistration<()> for F
where
    F: FnOnce() -> Result<(), RoutingError> + Send + 'static,
{
    fn register(self, router: &mut Router, application: &Application) -> Result<(), RoutingError> {
        Route::register(router, application, self)
    }
}

impl<F, R: RouteFileResult> RouteFileRegistration<(Router, R)> for F
where
    F: FnOnce(&mut Router) -> R + Send + 'static,
{
    fn register(self, router: &mut Router, _: &Application) -> Result<(), RoutingError> {
        self(router).into_route_result()
    }
}

/// Declares the application's HTTP routes, console routes and health endpoint.
#[derive(Default)]
pub struct Routing {
    custom: Option<CustomRoutes>,
    files: Vec<(Option<Group>, RouteRegistration)>,
    api_prefix: Option<String>,
    health: Option<String>,
    channels: Option<ChannelRoutes>,
    assets: Vec<(String, Embedded)>,
    pub(in crate::foundation) command_routes: Option<CommandRoutes>,
}

/// 扩展在注册阶段按声明顺序追加路由文件。
#[derive(Default)]
pub struct PackageRouting(pub(super) Routing);

#[doc(hidden)]
pub trait RouteFileResult {
    fn into_route_result(self) -> Result<(), RoutingError>;
}

impl RouteFileResult for () {
    fn into_route_result(self) -> Result<(), RoutingError> {
        Ok(())
    }
}

impl RouteFileResult for Result<(), RoutingError> {
    fn into_route_result(self) -> Result<(), RoutingError> {
        self
    }
}

impl PackageRouting {
    fn push<R: RouteFileResult>(
        &mut self,
        group: Option<Group>,
        register: impl FnOnce(&mut Router) -> R + Send + 'static,
    ) -> &mut Self {
        self.0.files.push((
            group,
            Box::new(move |router, _| register(router).into_route_result()),
        ));
        self
    }

    pub fn web<R: RouteFileResult>(
        &mut self,
        register: impl FnOnce(&mut Router) -> R + Send + 'static,
    ) -> &mut Self {
        self.push(Some(Group::Web), register)
    }

    pub fn api<R: RouteFileResult>(
        &mut self,
        register: impl FnOnce(&mut Router) -> R + Send + 'static,
    ) -> &mut Self {
        self.push(Some(Group::Api), register)
    }

    pub fn routes<R: RouteFileResult>(
        &mut self,
        register: impl FnOnce(&mut Router) -> R + Send + 'static,
    ) -> &mut Self {
        self.push(None, register)
    }

    #[track_caller]
    pub fn assets(&mut self, namespace: &str, files: Embedded) -> &mut Self {
        self.0 = std::mem::take(&mut self.0).assets(namespace, files);
        self
    }

    pub fn api_prefix(&mut self, prefix: &str) -> &mut Self {
        self.0.api_prefix = Some(prefix.to_owned());
        self
    }

    pub fn channels(
        &mut self,
        register: impl FnOnce(&mut crate::broadcast::Channels) + Send + 'static,
    ) -> &mut Self {
        self.0.channels = Some(ChannelRoutes::Typed(Box::new(register)));
        self
    }

    pub(in crate::foundation) fn command_routes(&self) -> Option<CommandRoutes> {
        self.0.command_routes
    }

    pub fn commands(&mut self, register: CommandRoutes) -> &mut Self {
        self.0.command_routes = Some(register);
        self
    }

    pub fn health(&mut self, path: &str) -> &mut Self {
        self.0.health = Some(path.to_owned());
        self
    }

    pub(in crate::foundation) fn merge(mut self, mut application: Routing) -> Routing {
        self.0.files.append(&mut application.files);
        self.0.assets.append(&mut application.assets);
        application.files = self.0.files;
        application.assets = self.0.assets;
        application.api_prefix = application.api_prefix.or(self.0.api_prefix);
        application.health = application.health.or(self.0.health);
        application.channels = application.channels.or(self.0.channels);
        application
    }
}

impl Routing {
    pub fn new(register: CustomRoutes) -> Self {
        Self {
            custom: Some(register),
            ..Self::default()
        }
    }

    /// 追加一组使用 `web` 中间件的路由。
    pub fn web<A>(self, register: impl RouteFileRegistration<A>) -> Self {
        self.add(Some(Group::Web), register)
    }

    /// 追加一组带 API 前缀和 `api` 中间件的路由。
    pub fn api<A>(self, register: impl RouteFileRegistration<A>) -> Self {
        self.add(Some(Group::Api), register)
    }

    /// 追加无默认路由组和前缀的路由，可在路由文件内指定中间件。
    pub fn routes<A>(self, register: impl RouteFileRegistration<A>) -> Self {
        self.add(None, register)
    }

    /// 将包资源挂在 `/vendor/<namespace>`，同名公共文件优先。
    #[track_caller]
    pub fn assets(mut self, namespace: &str, files: Embedded) -> Self {
        assert!(
            plain_path(namespace) && !namespace.contains('/'),
            "包资源命名空间必须是一个普通的路径段：{namespace}"
        );
        self.assets.push((namespace.to_owned(), files));
        self
    }

    fn add<A>(mut self, file: Option<Group>, register: impl RouteFileRegistration<A>) -> Self {
        self.files.push((
            file,
            Box::new(move |router, application| register.register(router, application)),
        ));
        self
    }

    /// Overrides the configured URL prefix for API routes.
    pub fn api_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.api_prefix = Some(prefix.into());
        self
    }

    /// Enables broadcast authentication and loads the application's channel rules.
    pub fn channels(
        self,
        register: impl FnOnce(&mut crate::broadcast::Channels) + Send + 'static,
    ) -> Self {
        self.channel_routes(ChannelRoutes::Typed(Box::new(register)))
    }

    pub(super) fn channel_routes(mut self, register: ChannelRoutes) -> Self {
        self.channels = Some(register);
        self
    }

    /// Declares console routes to load after the console kernel boots the application.
    pub fn commands(mut self, register: CommandRoutes) -> Self {
        self.command_routes = Some(register);
        self
    }

    pub fn health(mut self, path: impl Into<String>) -> Self {
        self.health = Some(path.into());
        self
    }

    pub(in crate::foundation) fn health_path(&self) -> Option<&str> {
        self.health.as_deref()
    }

    pub(in crate::foundation) fn normalized_health_path(&self) -> Option<String> {
        self.health_path()
            .map(|path| format!("/{}", path.trim_matches('/')))
    }

    pub(crate) fn resolve_api_prefix(
        &self,
        config: &dyn Repository,
    ) -> Result<Arc<str>, ConfigError> {
        if let Some(prefix) = &self.api_prefix {
            return Ok(Arc::from(prefix.trim_matches('/')));
        }
        match config.get("api.prefix") {
            None => Ok(Arc::from("api")),
            Some(Value::String(prefix)) => Ok(Arc::from(prefix.trim_matches('/'))),
            Some(_) => Err(ConfigError::InvalidType {
                key: "api.prefix".into(),
                expected: "a string",
            }),
        }
    }

    pub(crate) fn register(
        self,
        app: &Application,
        api_prefix: &str,
    ) -> Result<Router, RoutingError> {
        let mut router = match self.custom {
            Some(register) => register(app)?,
            None => Router::new(),
        };
        if !self.assets.is_empty() {
            let debug = app.config()?.get("app.debug") == Some(Value::Bool(true));
            router.register_package_assets(self.assets, &app.public_path(), debug)?;
        }
        if self.files.iter().any(|(file, _)| *file == Some(Group::Api)) {
            router.group_with(
                RouteGroup::for_route_file(Group::Api).prefix(api_prefix),
                |router| {
                    router.fallback(|| async { Err::<(), _>(crate::http::HttpError::NotFound) });
                    Ok::<(), RoutingError>(())
                },
            )?;
        }
        for (file, register) in self.files {
            match file {
                Some(Group::Web) => {
                    router.group_with(RouteGroup::for_route_file(Group::Web), |router| {
                        register(router, app)
                    })?;
                }
                Some(Group::Api) => {
                    router.group_with(
                        RouteGroup::for_route_file(Group::Api).prefix(api_prefix),
                        |router| register(router, app),
                    )?;
                }
                None => register(&mut router, app)?,
            }
        }
        #[cfg(feature = "sanctum")]
        crate::sanctum::register_routes(app, &mut router)?;
        if let Some(register) = self.channels {
            let typed = matches!(&register, ChannelRoutes::Typed(_));
            let channels = match register {
                ChannelRoutes::Legacy(register) => {
                    crate::support::facades::Broadcast::register(register)
                        .map_err(|source| RoutingError::BroadcastRegistration { source })?
                }
                ChannelRoutes::Typed(register) => {
                    let mut channels = crate::broadcast::Channels::default();
                    register(&mut channels);
                    channels.into_registry()
                }
            };
            BroadcastController::register(app, &mut router, channels, typed)?;
        }
        Ok(router)
    }
}
