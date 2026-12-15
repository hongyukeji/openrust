use std::sync::Arc;

use crate::{
    contracts::{
        broadcasting::Factory,
        container::Container as _,
        foundation::Application as _,
        routing::{Handler, Registrar},
        session::Session as _,
    },
    foundation::Application,
    http::{HttpError, HttpFuture, Method, Request, Response},
    routing::{RouteGroup, Router, RoutingError},
    support::facades::Broadcast,
};

use super::{BroadcastException, ChannelRegistry};

/// Handles broadcast channel authentication.
pub struct BroadcastController {
    channels: Arc<ChannelRegistry>,
    factory: Option<Arc<dyn Factory>>,
    typed: bool,
}

impl BroadcastController {
    pub(crate) fn custom(channels: ChannelRegistry) -> Self {
        Self {
            channels: Arc::new(channels),
            factory: None,
            typed: true,
        }
    }

    pub(crate) fn register(
        app: &Application,
        router: &mut Router,
        mut channels: ChannelRegistry,
        typed: bool,
    ) -> Result<(), RoutingError> {
        channels.use_route_bindings(router.parameter_bindings());
        let channels = Arc::new(channels);
        let container = app.container();
        container.instance(channels.clone())?;
        let factory = if container.bound::<dyn Factory>() {
            Some(container.make::<dyn Factory>().map_err(|error| {
                RoutingError::BroadcastRegistration {
                    source: BroadcastException::Backend(Box::new(error)),
                }
            })?)
        } else {
            None
        };
        router.group_with(RouteGroup::new().middleware_name("web"), |router| {
            let methods = if typed {
                &[Method::POST][..]
            } else {
                &[Method::GET, Method::POST][..]
            };
            let route = router.add_route(
                methods,
                "/broadcasting/auth",
                Arc::new(Self {
                    channels,
                    factory,
                    typed,
                }),
            )?;
            if typed {
                route.scope_bindings();
            } else {
                route.without_middleware("framework.prevent_request_forgery");
            }
            Ok(())
        })
    }

    async fn authorize(&self, request: &mut Request) -> Result<Response, HttpError> {
        if let Ok(session) = request.session_mut() {
            session.reflash();
        }
        let container = crate::support::facades::current_container()
            .ok_or_else(|| http_error(BroadcastException::NoRegistrationScope))?;
        if self.channels.is_empty() || (self.factory.is_none() && !container.bound::<dyn Factory>())
        {
            return Err(http_error(BroadcastException::AccessDenied));
        }
        let factory = match &self.factory {
            Some(factory) => factory.clone(),
            None => container.make::<dyn Factory>()?,
        };
        let broadcaster = factory
            .connection(self.channels.connection())
            .map_err(http_error)?;
        Broadcast::with_channel_registry(
            container,
            self.channels.clone(),
            broadcaster.auth(request),
        )
        .await
        .map_err(http_error)
    }
}

impl Handler for BroadcastController {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let result = self.authorize(request).await;
            if !self.typed {
                return result;
            }
            let response = match result {
                Ok(response) => response,
                Err(error) => crate::http::BorrowedNext::render_error(request, error).await,
            };
            Ok(response.header(
                http::header::CACHE_CONTROL,
                http::HeaderValue::from_static("no-store, private"),
            ))
        })
    }
}

fn http_error(error: BroadcastException) -> HttpError {
    match error {
        BroadcastException::AccessDenied => {
            HttpError::AuthorizationDenied("Broadcast channel access denied.".into())
        }
        BroadcastException::Binding(error) => error,
        BroadcastException::InvalidChannel => HttpError::InvalidRequest,
        source => HttpError::Internal {
            source: Box::new(source),
        },
    }
}

/// 用户认证与频道授权分别注册，复用现有 web 中间件和请求身份。
pub(super) struct UserBroadcastController {
    pub connection: Option<String>,
}
impl Handler for UserBroadcastController {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if let Ok(session) = request.session_mut() {
                session.reflash();
            }
            Broadcast::authenticate_user(request, self.connection.as_deref())
                .await
                .map_err(http_error)
        })
    }
}
