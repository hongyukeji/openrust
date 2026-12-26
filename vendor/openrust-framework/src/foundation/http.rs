//! HTTP request lifecycle for a bootstrapped application.

mod access_log;
pub mod events;
mod form_request;
mod health_check;
pub mod middleware;
mod prerender;
mod server;
mod termination;

use crate::http::middleware::{SecurityHeaders, TrustHosts};

use termination::Termination;
pub(crate) use termination::terminable;
use tokio_util::task::TaskTracker;

pub use form_request::{FormRequest, FormRequestDefaults, FormRequestError, ValidatedFormRequest};
pub use health_check::HealthCheck;

/// Runs an owned callback after response termination middleware and deferred work.
/// All callbacks receive the same request duration, regardless of response status.
pub fn after_termination<F, E>(
    callback: impl FnOnce(std::time::Duration) -> F + Send + 'static,
) -> crate::concurrency::Result<()>
where
    F: Future<Output = Result<(), E>> + Send + 'static,
    E: std::error::Error + Send + Sync + 'static,
{
    crate::concurrency::enqueue_after_http(callback)
}

use std::sync::Arc;

use axum::body::HttpBody as _;
use tracing::Instrument as _;

use super::observability::{self, Execution, Operation, Outcome};
use super::{Application, BootstrapError, configuration::Middleware};
use crate::{
    concurrency::DeferredCallbacks,
    contracts::{
        container::Container as _, foundation::Application as _, http,
        http::Middleware as HttpMiddleware, routing::Handler as _,
    },
    http::{
        BodyTimeout, BorrowedNext, HttpFuture, Method, Request, RequestParts, Response,
        ResponseParts, StatusCode,
        middleware::{BodyLimits, MethodOverrideApplied, SpoofMethods, Timeout},
        request_id::{self, RequestId},
    },
    routing::MiddlewareEntry,
    view::Factory,
};

#[derive(Clone)]
struct TransportRequestId(RequestId);

#[derive(Clone)]
pub(crate) struct RequestSpan(tracing::Span);

impl RequestSpan {
    pub(crate) fn record_route(request: &Request, route: &str) {
        if let Some(span) = request.extensions().get::<Self>() {
            let method = super::observability::http_span_method(request.method());
            span.0.record(
                "sentry.name",
                tracing::field::display(format_args!("{method} {route}")),
            );
            // 路由匹配后才写入模板，避免将令牌、用户标识和未匹配路径发送到追踪后端。
            span.0.record("url.path", route);
            span.0.record("http.route", route);
            span.0.record(
                "otel.name",
                tracing::field::display(format_args!("{method} {route}")),
            );
            #[cfg(feature = "opentelemetry")]
            {
                use opentelemetry::trace::TraceContextExt as _;
                use tracing_opentelemetry::OpenTelemetrySpanExt as _;
                let context = span.0.context();
                let exported = context.span();
                exported.update_name(format!("{method} {route}"));
            }
        }
    }
}

struct RequestObservation {
    span: tracing::Span,
    execution: Execution,
}

struct RequestSpanScope<'a>(&'a mut Request);

impl Drop for RequestSpanScope<'_> {
    fn drop(&mut self) {
        self.0.extensions_mut().remove::<RequestSpan>();
    }
}

impl RequestObservation {
    fn is_disabled(&self) -> bool {
        self.span.is_disabled() && self.execution.is_disabled()
    }

    fn finish(&mut self, outcome: Outcome) {
        if matches!(outcome, Outcome::HttpBodyFailed(_)) {
            self.span.record("otel.status_code", "ERROR");
        }
        self.execution.finish(outcome);
    }
}

/// Dispatches requests and coordinates middleware and error rendering.
pub struct Kernel {
    application: Application,
    middleware: Middleware,
    global: Vec<Arc<dyn HttpMiddleware>>,
    global_security_headers: bool,
    origin_hosts: Vec<TrustHosts>,
    views: Option<Arc<Factory>>,
    browser_logs: Option<Arc<crate::log::browser::Control>>,
    timeout: Timeout,
    body_timeout: BodyTimeout,
    body_limits: BodyLimits,
    ready: bool,
    termination_tasks: TaskTracker,
    routes: Option<Arc<crate::routing::Router>>,
}

impl Kernel {
    async fn render_exception(
        &self,
        request: &mut Request,
        error: crate::http::HttpError,
    ) -> Response {
        match self.application.exception_handler() {
            Ok(handler) => {
                super::exceptions::handle_http_error(handler.as_ref(), request, error).await
            }
            Err(source) => crate::http::HttpError::from(source).bare_response(),
        }
    }

    pub fn new(application: Application) -> Self {
        let middleware = Middleware::default();
        Self {
            views: None,
            browser_logs: None,
            application,
            timeout: Timeout::DEFAULT,
            body_timeout: BodyTimeout::default(),
            body_limits: BodyLimits::default(),
            global: Vec::new(),
            global_security_headers: false,
            origin_hosts: Vec::new(),
            middleware,
            ready: false,
            termination_tasks: TaskTracker::new(),
            routes: None,
        }
    }

    fn request_received(
        &self,
        request: &Request,
    ) -> impl Future<Output = Result<(), crate::http::HttpError>> + Send + use<> {
        use crate::contracts::events::Dispatcher as _;
        let dispatcher = self
            .application
            .container()
            .make::<crate::events::Dispatcher>();
        let event = dispatcher
            .as_ref()
            .ok()
            .filter(|dispatcher| dispatcher.observes_or_defers(events::RequestReceived::NAME))
            .map(|_| events::RequestReceived::new(request));
        async move {
            let dispatcher = dispatcher?;
            if let Some(event) = event {
                dispatcher
                    .dispatch(Arc::new(event), &mut crate::events::EventContext::new())
                    .await?;
            }
            Ok(())
        }
    }

    async fn request_handled(
        &self,
        request: &mut Request,
        mut response: Response,
        started_at: std::time::Instant,
        request_started_at: i64,
        head: bool,
    ) -> Response {
        self.prepare_response(request, &mut response, head).await;
        let dispatched = match self
            .application
            .container()
            .make::<crate::events::Dispatcher>()
        {
            Ok(dispatcher) if dispatcher.observes_or_defers(events::RequestHandled::NAME) => {
                use crate::contracts::events::Dispatcher as _;
                let event = Arc::new(events::RequestHandled::new(
                    request,
                    &response,
                    request_started_at,
                    started_at.elapsed(),
                ));
                dispatcher
                    .dispatch(event, &mut crate::events::EventContext::new())
                    .await
                    .map(|_| ())
                    .map_err(Into::into)
            }
            Ok(_) => Ok(()),
            Err(source) => Err(crate::http::HttpError::Internal {
                source: Box::new(source),
            }),
        };
        if let Err(error) = dispatched {
            response = self.render_exception(request, error).await;
            self.prepare_response(request, &mut response, head).await;
        }
        if response
            .parts_mut()
            .extensions
            .remove::<crate::http::ResponseFlash>()
            .is_some()
        {
            let _ = crate::log::Log::log(
                crate::log::Level::Warning,
                "响应闪存需要启用会话中间件",
                &Default::default(),
            );
        }
        if let Some(control) = &self.browser_logs {
            crate::log::browser::append(
                &self.application.container_handle(),
                control,
                &mut response,
                head,
            );
        }
        response.retain_stream_scope();
        response
    }

    async fn prepare_response(&self, request: &mut Request, response: &mut Response, head: bool) {
        if let Err(error) = response
            .resolve_pending_file(request.method(), request.headers())
            .await
        {
            let mut rendered = self.render_exception(request, error).await;
            rendered.preserve_non_file_headers(response);
            if let Err(error) = rendered
                .resolve_pending_file(request.method(), request.headers())
                .await
            {
                rendered = error.bare_response();
            }
            *response = rendered;
        }
        response.prepare_binary_file(request.method(), request.headers());
        // 来源校验失败、健康检查和异常替换响应可能未经过全局管线。
        if self.global_security_headers {
            SecurityHeaders::apply(response);
        }
        if !Response::allows_body(response.status()) {
            drop(response.take_body());
            for name in [
                ::http::header::CONTENT_TYPE,
                ::http::header::CONTENT_LENGTH,
                ::http::header::TRANSFER_ENCODING,
            ] {
                response.parts_mut().headers.remove(name);
            }
        } else if head {
            let body = response.take_body();
            if let Some(length) = body.size_hint().exact() {
                response
                    .parts_mut()
                    .headers
                    .entry(::http::header::CONTENT_LENGTH)
                    .or_insert_with(|| ::http::HeaderValue::from(length));
            }
        }
    }

    async fn prepare_request_origin(
        &self,
        request: &mut Request,
    ) -> Result<(), crate::http::HttpError> {
        request.proxy = Default::default();
        self.middleware
            .trusted_proxies
            .as_ref()
            .expect("ready kernel has a proxy policy")
            .apply(request)?;
        for rule in &self.origin_hosts {
            if rule.uses_default() {
                if let Some(hosts) = &self.middleware.trusted_hosts {
                    hosts.snapshot().await?.check_request(request)?;
                }
            } else {
                rule.check(request, None)?;
            }
        }
        Ok(())
    }

    fn check_auth_pages(&self) -> Result<(), BootstrapError> {
        let container = self.application.container();
        container
            .make::<crate::auth::pages::AuthPages>()?
            .check_verification(container)
    }

    fn bootstrap_http(
        &mut self,
        configuration_ready: Option<tokio::sync::oneshot::Sender<()>>,
    ) -> HttpFuture<'_, Result<(), BootstrapError>> {
        Box::pin(async move {
            if !self.ready {
                self.application
                    .boot_with_configuration_signal(None, configuration_ready)
                    .await?;
                self.middleware = self.application.configured_middleware().clone();
                self.application
                    .include_configured_health_path(&mut self.middleware.maintenance_exceptions);
                self.middleware
                    .set_locale
                    .configure(&self.application)
                    .await
                    .map_err(|source| BootstrapError::LifecycleFailed {
                        source: Box::new(source),
                    })?;
                let config = self.application.config()?;
                self.body_timeout = BodyTimeout::from_config(config.as_ref())?;
                let container = self.application.container();
                let managed_cloud = config
                    .get(crate::config::CLOUD_CONFIG)
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false);
                if self.middleware.trusted_proxies.is_none() {
                    self.middleware.trusted_proxies = Some(crate::http::ProxyPolicy::from_config(
                        config.as_ref(),
                        managed_cloud,
                    )?);
                }
                let environment = container.get::<str>("env")?;
                if matches!(environment.as_ref(), "local" | "testing") {
                    self.middleware.trusted_hosts = None;
                } else {
                    self.middleware
                        .trusted_hosts
                        .get_or_insert_with(crate::http::TrustedHosts::application_url)
                        .configure(config.as_ref())?;
                }
                self.middleware.configure_web(config.as_ref())?;
                let cors = crate::http::middleware::HandleCors::from_config(
                    config.get("cors"),
                    &self.middleware.cors_skip_callbacks,
                )?;
                let mut defaults = vec![
                    MiddlewareEntry::from(SecurityHeaders),
                    MiddlewareEntry::from(TrustHosts::new()),
                ];
                defaults.extend(cors.map(MiddlewareEntry::from));
                defaults.push(MiddlewareEntry::from(
                    middleware::PreventRequestsDuringMaintenance::for_application(
                        Arc::downgrade(&self.application.container_handle()),
                        self.middleware.maintenance_exceptions.clone(),
                    ),
                ));
                defaults.push(MiddlewareEntry::from(SpoofMethods));
                defaults.push(MiddlewareEntry::from(self.middleware.trim_strings.clone()));
                defaults.push(MiddlewareEntry::from(
                    self.middleware.empty_strings_to_null.clone(),
                ));
                let mut global = self.middleware.global_stack(defaults)?;
                // 主机校验须在生成请求来源和提前响应之前执行，保留全局栈编辑结果。
                self.origin_hosts.clear();
                global.retain(|entry| {
                    let item: &dyn std::any::Any = entry.as_ref();
                    let Some(rule) = item.downcast_ref::<TrustHosts>() else {
                        return true;
                    };
                    if !matches!(environment.as_ref(), "local" | "testing") {
                        self.origin_hosts.push(rule.clone());
                    }
                    false
                });
                #[cfg(feature = "inertia")]
                if config.boolean_with_default("inertia.devtools", false)?
                    && self.application.container().get::<str>("env")?.as_ref() == "local"
                {
                    global.push(Arc::new(crate::inertia::DevToolsRecorder::default()));
                }
                let browser_logs = self
                    .application
                    .container()
                    .make::<crate::log::browser::Control>()?;
                if config
                    .get("logging.channels")
                    .and_then(|v| v.as_object().cloned())
                    .is_some_and(|channels| {
                        channels.values().any(|channel| {
                            channel.get("handler").and_then(serde_json::Value::as_str)
                                == Some("browser_console")
                        })
                    })
                {
                    browser_logs
                        .0
                        .store(true, std::sync::atomic::Ordering::Release);
                }
                self.browser_logs = Some(browser_logs);
                self.views = Some(
                    self.application
                        .container()
                        .get::<Factory>(crate::container::ServiceKey::typed::<Factory>())?,
                );
                self.application.maintenance_mode()?;
                if self.routes.is_none() {
                    self.routes = Some(self.application.activate_routes(&self.middleware)?);
                }
                self.application.container().instance_named(
                    "router",
                    self.routes
                        .as_ref()
                        .expect("boot assembled the application routes")
                        .clone(),
                )?;
                self.application.container().alias(
                    "router",
                    crate::container::ServiceKey::typed::<crate::routing::Router>(),
                )?;
                if self
                    .application
                    .shared
                    .prefer_json
                    .load(std::sync::atomic::Ordering::Acquire)
                {
                    global.insert(0, Arc::new(crate::http::middleware::PrefersJsonResponses));
                }
                self.timeout = Timeout::closest(&global).unwrap_or(Timeout::DEFAULT);
                self.body_limits = BodyLimits::closest(&global);
                self.global_security_headers = global.iter().any(|entry| {
                    entry.matches_middleware_type(std::any::TypeId::of::<SecurityHeaders>())
                });
                self.global = global;
                self.ready = true;
            }
            Ok(())
        })
    }
}

impl Kernel {
    async fn handle_observed(&self, request: &mut Request) -> (Response, RequestObservation) {
        let id = request
            .extensions_mut()
            .remove::<TransportRequestId>()
            .map(|id| id.0)
            .unwrap_or_else(|| RequestId::of(request.headers()));
        let trace_id =
            (!request.headers().contains_key(request_id::HEADER_NAME)).then(|| id.as_str());
        let method = observability::http_span_method(request.method());
        let original = (method == "HTTP").then(|| request.method().as_str());
        let span = tracing::info_span!(
            target: "http",
            "request",
            sentry.name = method,
            sentry.op = "http.server",
            otel.kind = "server",
            otel.name = method,
            http.request.method = if original.is_some() { "_OTHER" } else { method },
            http.request.method_original = original,
            url.path = tracing::field::Empty,
            url.scheme = request.get_scheme(),
            http.route = tracing::field::Empty,
            openrust.request.id = trace_id,
            http.response.status_code = tracing::field::Empty,
            otel.status_code = tracing::field::Empty,
            error.type = tracing::field::Empty,
        );
        let execution = observability::begin(
            self.application.container(),
            Operation::Http {
                method: request.method(),
                headers: request.headers(),
            },
        );
        if span.is_disabled() {
            let response = execution.scope(self.handle_request(request, id)).await;
            return (response, RequestObservation { span, execution });
        }
        #[cfg(feature = "opentelemetry")]
        {
            let health = matches!(*request.get_real_method(), Method::GET | Method::HEAD)
                && self
                    .application
                    .shared
                    .health_path
                    .get()
                    .is_some_and(|path| path == request.get_path_info());
            observability::continue_http_trace(&span, request.headers(), health);
        }
        let response = {
            request.extensions_mut().insert(RequestSpan(span.clone()));
            let request = RequestSpanScope(request);
            execution
                .scope(self.handle_request(request.0, id))
                .instrument(span.clone())
                .await
        };
        let status = response.status();
        span.record("http.response.status_code", status.as_u16());
        if status.is_server_error() {
            span.record("otel.status_code", "ERROR");
            #[cfg(feature = "opentelemetry")]
            observability::failure::http(&span, status, true);
        }
        (response, RequestObservation { span, execution })
    }

    fn handle_request<'a>(
        &'a self,
        request: &'a mut Request,
        id: RequestId,
    ) -> HttpFuture<'a, Response> {
        request.extensions_mut().insert(id.clone());
        let response_id = id.clone();
        let lifecycle = crate::support::facades::scope(
            self.application.container_handle(),
            Box::pin(async move {
                let _ = crate::log::context::Context::add("request_id", id.as_str().into());
                if !self.ready {
                    return Response::empty(StatusCode::SERVICE_UNAVAILABLE);
                }
                request
                    .extensions_mut()
                    .insert(crate::http::RequestServices(Arc::downgrade(
                        &self.application.container_handle(),
                    )));
                request
                    .extensions_mut()
                    .insert(crate::encryption::RequestEncrypter::new(
                        &self.application.container_handle(),
                    ));
                request
                    .extensions_mut()
                    .insert(crate::routing::signed::SigningApplication(Arc::downgrade(
                        &self.application.container_handle(),
                    )));
                crate::http::middleware::ProtectSensitiveData::clear(request);
                if let Some(router) = &self.routes {
                    router.protect_sensitive_request(request);
                }
                let started_at = std::time::Instant::now();
                let request_started_at = jiff::Timestamp::now().as_millisecond();
                request
                    .extensions_mut()
                    .remove::<crate::http::middleware::LocaleSelection>();
                request
                    .extensions_mut()
                    .remove::<crate::http::middleware::PrivateLocaleResponse>();
                request.matched_route = false;
                request.api_route = false;
                request.extensions_mut().remove::<MethodOverrideApplied>();
                request
                    .extensions_mut()
                    .insert(self.middleware.method_override.clone());
                request.route_name = None;
                request
                    .extensions_mut()
                    .remove::<crate::routing::RouteMetadata>();
                request
                    .extensions_mut()
                    .remove::<crate::routing::CurrentRoute>();
                let previous_api_prefix = request.api_prefix.replace(
                    self.application
                        .shared
                        .api_prefix
                        .get()
                        .expect("ready kernel has an API prefix")
                        .clone(),
                );
                request
                    .extensions_mut()
                    .insert(crate::auth::AuthCache::default());
                if let Err(error) = self.prepare_request_origin(request).await {
                    return crate::http::request_context::scope(
                        self.application.container_handle(),
                        crate::http::request_context::Metadata::capture(request),
                        async {
                            let response = self.render_exception(request, error).await;
                            let head = request.method() == Method::HEAD;
                            let response = self
                                .request_handled(
                                    request,
                                    response,
                                    started_at,
                                    request_started_at,
                                    head,
                                )
                                .await;
                            request.api_prefix = previous_api_prefix;
                            response
                        },
                    )
                    .await;
                }
                let previous_exceptions = request
                    .exceptions
                    .replace(Arc::downgrade(&self.application.container_handle()));
                let config = self.application.config().ok();
                request.configure_input_limits(
                    config.as_ref().and_then(|config| config.get("app")),
                    config.as_ref().and_then(|config| config.get("server")),
                );
                request.configure_global_body_limits(self.body_limits);
                request.extensions_mut().insert(self.timeout);
                request.extensions_mut().insert(self.body_timeout);
                if let Some(router) = &self.routes {
                    router.prepare_streaming_body(request);
                }
                let previous_views = request.extensions_mut().insert(
                    self.views
                        .as_ref()
                        .expect("ready kernel has a view factory")
                        .clone(),
                );
                let head = request.method() == Method::HEAD;
                let health = matches!(*request.get_real_method(), Method::GET | Method::HEAD)
                    && self
                        .application
                        .shared
                        .health_path
                        .get()
                        .is_some_and(|path| path == request.get_path_info());
                crate::auth::reset_request(request);
                #[cfg(feature = "sanctum")]
                crate::auth::AuthManager::apply_test_identity(request);
                request.set_route_parameters(None);
                request.route_terminators.clear();
                request.matched_route = false;
                let deferred = DeferredCallbacks::for_http(started_at);
                let log_origin = crate::log::context::Origin::enabled(self.application.container())
                    .then(|| {
                        let default_guard = self
                            .application
                            .config()
                            .ok()
                            .and_then(|config| config.get("auth.defaults.guard"))
                            .and_then(|value| value.as_str().map(str::to_owned))
                            .unwrap_or_else(|| "web".into());
                        crate::log::context::Origin::http(request, default_guard)
                    });
                let debug = config.as_ref().is_some_and(|config| {
                    config.get("app.debug") == Some(serde_json::Value::Bool(true))
                });
                let request_lifecycle = Box::pin(crate::http::request_context::scope(
                    self.application.container_handle(),
                    crate::http::request_context::Metadata::capture(request),
                    crate::view::middleware::request_scope(
                        crate::cookie::middleware::request_scope(Box::pin(async {
                            let dispatched = crate::errors::panic::catch(debug, async {
                                match self.request_received(request).await {
                                    Ok(())
                                        if debug
                                            && request.method() == Method::GET
                                            && request.path() == super::vite::reload::PATH =>
                                    {
                                        match super::vite::reload::response() {
                                            Ok(response) => response,
                                            Err(error) => {
                                                self.render_exception(request, error).await
                                            }
                                        }
                                    }
                                    Ok(()) if health => {
                                        match HealthCheck::new(self.application.container_handle())
                                            .handle(request)
                                            .await
                                        {
                                            Ok(response) => response,
                                            Err(error) => {
                                                self.render_exception(request, error).await
                                            }
                                        }
                                    }
                                    Ok(()) => {
                                        BorrowedNext::new(
                                            &self.global,
                                            self.routes
                                                .as_deref()
                                                .expect("ready kernel has routes"),
                                        )
                                        .run(request)
                                        .await
                                    }
                                    Err(error) => self.render_exception(request, error).await,
                                }
                            })
                            .await;
                            let response = match dispatched {
                                Ok(response) => response,
                                Err(error) => {
                                    self.render_exception(request, error.into_error().into())
                                        .await
                                }
                            };
                            self.request_handled(
                                request,
                                response,
                                started_at,
                                request_started_at,
                                head,
                            )
                            .await
                        })),
                    ),
                ));
                let request_lifecycle = crate::log::context::Origin::scope(
                    self.application.container_handle(),
                    log_origin,
                    request_lifecycle,
                );
                let response = crate::session::BranchSessions::request_scope(
                    deferred.scope(request_lifecycle),
                )
                .await;
                request.exceptions = previous_exceptions;
                request.api_prefix = previous_api_prefix;
                let mut middleware = std::mem::take(&mut request.route_terminators);
                if !health {
                    middleware.extend(
                        self.global
                            .iter()
                            .filter(|middleware| middleware.terminable().is_some())
                            .cloned(),
                    );
                }
                let extensions = request.extensions_mut();
                if deferred.is_empty() {
                    extensions.remove::<DeferredCallbacks>();
                } else {
                    extensions.insert(deferred);
                }
                if middleware.is_empty() {
                    extensions.remove::<Termination>();
                } else {
                    extensions.insert(Termination::new(middleware));
                }
                if let Some(views) = previous_views {
                    extensions.insert(views);
                } else {
                    extensions.remove::<Arc<Factory>>();
                }
                response
            }),
        );
        Box::pin(async move {
            let mut response = lifecycle.await;
            if let Ok(value) = ::http::HeaderValue::try_from(response_id.as_str()) {
                response
                    .parts_mut()
                    .headers
                    .entry(request_id::HEADER_NAME)
                    .or_insert(value);
            }
            response
        })
    }
}

impl http::Kernel for Kernel {
    fn bootstrap(&mut self) -> HttpFuture<'_, Result<(), BootstrapError>> {
        Box::pin(async move {
            self.bootstrap_http(None).await?;
            self.check_auth_pages()
        })
    }

    fn get_application(&self) -> &Application {
        &self.application
    }

    fn handle<'a>(&'a self, request: &'a mut Request) -> HttpFuture<'a, Response> {
        Box::pin(async move {
            let (response, mut observation) = self.handle_observed(request).await;
            observation.finish(Outcome::Http(response.status()));
            response
        })
    }

    fn terminate<'a>(
        &'a self,
        request: &'a RequestParts,
        response: &'a ResponseParts,
    ) -> HttpFuture<'a, ()> {
        Box::pin(async move {
            let termination = request.extensions.get::<Termination>();
            let deferred = request.extensions.get::<DeferredCallbacks>();
            if termination.is_none() && deferred.is_none() {
                return;
            }
            if deferred.is_some_and(|deferred| !deferred.begin_http_termination()) {
                return;
            }
            crate::support::facades::scope(self.application.container_handle(), async move {
                if let Some(id) = request.extensions.get::<RequestId>() {
                    let _ = crate::log::context::Context::add("request_id", id.as_str().into());
                }
                if let Some(termination) = termination {
                    for middleware in termination.take() {
                        if let Some(terminable) = middleware.terminable() {
                            terminable.terminate(request, response).await;
                        }
                    }
                }
                if let Some(deferred) = deferred {
                    deferred
                        .invoke(&self.application, response.status.as_u16() < 400)
                        .await;
                    deferred.invoke_after_http(&self.application).await;
                }
            })
            .await;
        })
    }
}
