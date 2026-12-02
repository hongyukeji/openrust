use std::sync::Arc;

use crate::{
    broadcasting::{BroadcastController, BroadcastResult},
    config::{ConfigError, Value},
    console::ConsoleError,
    contracts::config::Repository,
    foundation::Application,
    routing::{RouteGroup, Router, RoutingError},
    support::facades::Route,
};

type CustomRoutes = fn(&Application) -> Result<Router, RoutingError>;
type RouteRegistration = fn() -> Result<(), RoutingError>;
pub(in crate::foundation) type CommandRoutes = fn() -> Result<(), ConsoleError>;
pub(super) type ChannelRoutes = fn() -> BroadcastResult<()>;
pub(in crate::foundation) type RoutingConfigurator =
    Box<dyn FnOnce(&dyn Repository) -> Routing + Send>;

enum RouteFile {
    Web(RouteRegistration),
    Api(RouteRegistration),
    Ungrouped(RouteRegistration),
}

/// Declares the application's HTTP routes, console routes and health endpoint.
#[derive(Default)]
pub struct Routing {
    custom: Option<CustomRoutes>,
    files: Vec<RouteFile>,
    api_prefix: Option<String>,
    health: Option<String>,
    channels: Option<ChannelRoutes>,
    pub(in crate::foundation) command_routes: Option<CommandRoutes>,
}

impl Routing {
    pub fn new(register: CustomRoutes) -> Self {
        Self {
            custom: Some(register),
            ..Self::default()
        }
    }

    /// 追加一组使用 `web` 中间件的路由。
    pub fn web(mut self, register: RouteRegistration) -> Self {
        self.files.push(RouteFile::Web(register));
        self
    }

    /// 追加一组带 API 前缀和 `api` 中间件的路由。
    pub fn api(mut self, register: RouteRegistration) -> Self {
        self.files.push(RouteFile::Api(register));
        self
    }

    /// 追加无默认路由组和前缀的路由，可在路由文件内指定中间件。
    pub fn routes(mut self, register: RouteRegistration) -> Self {
        self.files.push(RouteFile::Ungrouped(register));
        self
    }

    /// Overrides the configured URL prefix for API routes.
    pub fn api_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.api_prefix = Some(prefix.into());
        self
    }

    /// Enables broadcast authentication and loads the application's channel rules.
    pub fn channels(mut self, register: ChannelRoutes) -> Self {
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
        for file in self.files {
            match file {
                RouteFile::Web(register) => {
                    router.group(RouteGroup::new().middleware_name("web"), |router| {
                        Route::register(router, app, register)
                    })?;
                }
                RouteFile::Api(register) => {
                    router.group(
                        RouteGroup::new().prefix(api_prefix).middleware_name("api"),
                        |router| Route::register(router, app, register),
                    )?;
                }
                RouteFile::Ungrouped(register) => Route::register(&mut router, app, register)?,
            }
        }
        #[cfg(feature = "sanctum")]
        crate::sanctum::register_routes(app, &mut router)?;
        if let Some(register) = self.channels {
            BroadcastController::register(app, &mut router, register)?;
        }
        Ok(router)
    }
}
