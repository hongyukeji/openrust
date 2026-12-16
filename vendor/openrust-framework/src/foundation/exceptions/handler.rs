use std::{
    error::Error,
    fmt::Write as _,
    io::{self, Write as _},
    sync::{Mutex, RwLock, Weak},
};

use crate::{
    cache::{
        RateLimiter,
        rate_limiting::{
            Limit,
            counters::{self, Admission, Quota},
        },
    },
    console::Output,
    container::Container,
    contracts::container::Container as _,
    contracts::debug::{Exception, ExceptionHandler, SharedException},
    foundation::configuration::{Exceptions, ReportThrottle},
    http::{HttpError, HttpFuture, HttpResponseException, Request, Response},
    log::{Level, LogError, LogResult},
};

tokio::task_local! {static CURRENTLY_REPORTING:Option<(usize,usize)>; static RESOLVING_CONTEXT_USER: Vec<usize>;}
pub(crate) fn reporting() -> bool {
    CURRENTLY_REPORTING
        .try_with(Option::is_some)
        .unwrap_or(false)
}

fn exception_identity(exception: &Exception<'_>) -> usize {
    if let Some(shared) = exception.error().downcast_ref::<SharedException>() {
        return shared.identity().as_ptr() as *const () as usize;
    }
    exception.error() as *const (dyn Error + 'static) as *const () as usize
}

/// Reports application exceptions and renders HTTP or console responses.
pub struct Handler {
    configuration: RwLock<Option<Exceptions>>,
    owner: Weak<Container>,
    reported: Mutex<Vec<Weak<dyn Error + Send + Sync>>>,
}

impl Handler {
    pub(crate) fn new(configuration: Option<Exceptions>, owner: Weak<Container>) -> Self {
        Self {
            configuration: RwLock::new(configuration),
            owner,
            reported: Mutex::default(),
        }
    }

    fn merge_context_user(&self, fields: &mut crate::log::LogContext) {
        if let Some(user) = self
            .owner
            .upgrade()
            .and_then(|owner| owner.get::<crate::auth::AuthManager>("auth").ok())
            .and_then(|auth| auth.resolved_user(None))
        {
            let id = serde_json::to_value(user.get_auth_identifier()).expect("认证标识可序列化");
            if id != serde_json::Value::Null
                && id != serde_json::Value::Bool(false)
                && id != serde_json::json!(0)
                && id != serde_json::json!("")
                && id != serde_json::json!("0")
            {
                fields.insert("userId".into(), id);
            }
        }
    }
    async fn resolve_context_user(&self, request: Option<&mut Request>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let identity = std::sync::Arc::as_ptr(&owner) as usize;
        let mut resolving = RESOLVING_CONTEXT_USER
            .try_with(Clone::clone)
            .unwrap_or_default();
        if resolving.contains(&identity) {
            return;
        }
        let Ok(auth) = owner.get::<crate::auth::AuthManager>("auth") else {
            return;
        };
        resolving.push(identity);
        if auth.resolved_user(None).is_some() {
            return;
        }
        RESOLVING_CONTEXT_USER
            .scope(resolving, async move {
                let _ = crate::testing::exception_handler_fake::catch_reported(async move {
                    match request {
                        Some(request) => {
                            let _ = auth.user_for_guard(request, None).await;
                        }
                        None => {
                            if let Ok(request) = crate::support::facades::Request::instance() {
                                let _ = request
                                    .with_async(move |request| {
                                        Box::pin(async move {
                                            let _ = auth.user_for_guard(request, None).await;
                                            Ok(())
                                        })
                                    })
                                    .await;
                            }
                        }
                    }
                })
                .await;
            })
            .await;
    }

    fn configuration(&self) -> Option<Exceptions> {
        self.configuration.read().unwrap().clone()
    }

    fn configured_http_error(&self, error: &HttpError) -> Option<HttpError> {
        let HttpError::Application(error) = error else {
            return None;
        };
        self.configuration()?
            .application_status(error)
            .map(Into::into)
    }

    pub(crate) async fn render_http(&self, request: &mut Request, error: &HttpError) -> Response {
        let configured = self.configured_http_error(error);
        let error = configured.as_ref().unwrap_or(error);
        if matches!(error, HttpError::DumpAndDie(_)) {
            return error.bare_response();
        }
        let original = Exception::Http(error);
        let mapped = self
            .configuration()
            .and_then(|config| config.map_exception(&original));
        let exception = mapped.as_ref().map(Exception::Mapped).unwrap_or(original);
        if self.should_report(&exception).await && !self.duplicate(&exception, true) {
            let _ = self.write_report(&exception, Some(request), true).await;
        }
        self.render_http_response_only(request, error).await
    }

    async fn render_http_response_only(
        &self,
        request: &mut Request,
        error: &HttpError,
    ) -> Response {
        let configured = self.configured_http_error(error);
        let error = configured.as_ref().unwrap_or(error);
        if matches!(error, HttpError::DumpAndDie(_)) {
            return error.bare_response();
        }
        let original = Exception::Http(error);
        if let Some(mapped) = self
            .configuration()
            .and_then(|config| config.map_exception(&original))
        {
            let exception = Exception::Mapped(&mapped);
            if let Some(error) = exception.downcast_ref::<HttpError>() {
                return super::view_exception::scope_shared(
                    mapped.clone(),
                    self.render_http_unmapped_response(request, error),
                )
                .await;
            }
            return match self.render_async_core(request, &exception).await {
                Ok(response) => self.finish_render(request, &exception, response).await,
                Err(error) => self.render_callback_failure(request, error).await,
            };
        }
        Box::pin(self.render_http_unmapped_response(request, error)).await
    }

    async fn render_http_unmapped_response(
        &self,
        request: &mut Request,
        error: &HttpError,
    ) -> Response {
        if matches!(error, HttpError::DumpAndDie(_)) {
            return error.bare_response();
        }
        crate::http::request_context::with_page_head(|head| {
            head.status = Some(error.for_rendering().status());
        });
        let exception = Exception::Http(error);
        let configuration_snapshot = self.configuration();
        let config = configuration_snapshot.as_ref();
        let custom = match config {
            Some(config) => config.render_using_async(&exception, request).await,
            None => Ok(None),
        };
        let custom = match custom {
            Ok(custom) => custom,
            Err(error) => return Box::pin(self.render_callback_failure(request, error)).await,
        };
        let response = match custom {
            Some(response) => response,
            None => Box::pin(self.render_http_fallback(request, error, config)).await,
        };
        Box::pin(self.finish_render(request, &exception, response)).await
    }

    async fn render_http_fallback(
        &self,
        request: &mut Request,
        error: &HttpError,
        config: Option<&Exceptions>,
    ) -> Response {
        let exception = Exception::Http(error);
        if let Some(response) = exception
            .downcast_ref::<HttpResponseException>()
            .and_then(HttpResponseException::take_response)
        {
            return response;
        }
        let json = self.renders_json(request, &exception);
        let redirect = match error.for_rendering() {
            HttpError::Unauthenticated if !json && !request.expects_json() => {
                if let Some((owner, pages)) = self.owner.upgrade().and_then(|owner| {
                    let pages = owner.make::<crate::auth::pages::AuthPages>().ok()?;
                    Some((owner, pages))
                }) {
                    match pages.redirect_guest(&owner, request) {
                        Ok(response) => response,
                        Err(error) => {
                            let error = Exception::Http(&error);
                            let _ = self.report_with_request(request, &error).await;
                            return self.render_default(request, &error, json);
                        }
                    }
                } else {
                    None
                }
            }
            HttpError::Validation(validation) if !json && validation.should_redirect() => {
                super::validation_redirect::response(request, validation, config).await
            }
            _ => None,
        };
        redirect.unwrap_or_else(|| self.render_default(request, &exception, json))
    }

    async fn render_async_core(
        &self,
        request: &mut Request,
        exception: &Exception<'_>,
    ) -> Result<Response, HttpError> {
        let custom = match self.configuration() {
            Some(config) => config.render_using_async(exception, request).await?,
            None => None,
        };
        Ok(custom
            .or_else(|| {
                exception
                    .downcast_ref::<HttpResponseException>()
                    .and_then(HttpResponseException::take_response)
            })
            .unwrap_or_else(|| {
                self.render_default(request, exception, self.renders_json(request, exception))
            }))
    }

    async fn render_callback_failure(&self, request: &mut Request, error: HttpError) -> Response {
        if matches!(error, HttpError::DumpAndDie(_)) {
            return error.bare_response();
        }
        let error = std::sync::Arc::new(error);
        super::view_exception::scope(error.clone(), async {
            let exception = Exception::Http(&error);
            let _ = self.report_with_request(request, &exception).await;
            let configuration = self.configuration();
            let response = self
                .render_http_fallback(request, &error, configuration.as_ref())
                .await;
            self.finish_render(request, &exception, response).await
        })
        .await
    }

    async fn finish_render(
        &self,
        request: &mut Request,
        exception: &Exception<'_>,
        response: Response,
    ) -> Response {
        let response = self
            .resolve_exception_response(request, exception, response)
            .await;
        let response = self
            .respond_async(
                with_exception_headers(response, exception),
                exception,
                request,
            )
            .await;
        let mut response = self
            .resolve_exception_response(request, exception, response)
            .await;
        // 最终回调可以替换待发送的文件。打开失败时直接走默认渲染，
        // 以免内核把它当作新的路由错误再次调用异常回调。
        if let Err(error) = response
            .resolve_pending_file(request.method(), request.headers())
            .await
        {
            return self.render_response_failure(request, error).await;
        }
        response
    }

    async fn resolve_exception_response(
        &self,
        request: &mut Request,
        exception: &Exception<'_>,
        mut response: Response,
    ) -> Response {
        let render_error = if let Some(error) = response.take_build_error() {
            Some(error)
        } else {
            let view = response.pending_view_name().map(str::to_owned);
            response
                .resolve_pending_view(request)
                .await
                .err()
                .map(|error| match view {
                    Some(name) => name_view_failure(error, &name),
                    None => error,
                })
        };
        if let Some(failed) = render_error {
            response = self.render_response_failure(request, failed).await;
            if let Some(original) = exception.downcast_ref::<HttpError>() {
                response = original.with_response_headers(response);
            }
            return response;
        }
        self.report_failed_error_view(request, response).await
    }

    async fn render_response_failure(&self, request: &mut Request, failed: HttpError) -> Response {
        let failed = std::sync::Arc::new(self.configured_http_error(&failed).unwrap_or(failed));
        let response = super::view_exception::scope(failed.clone(), async {
            let failure = Exception::Http(&failed);
            let _ = self.report_with_request(request, &failure).await;
            let json = self.renders_json(request, &failure);
            crate::http::request_context::with_page_head(|head| {
                head.status = Some(failed.for_rendering().status());
            });
            self.render_default(request, &failure, json)
        })
        .await;
        self.report_failed_error_view(request, response).await
    }

    async fn report_failed_error_view(
        &self,
        request: &mut Request,
        mut response: Response,
    ) -> Response {
        if let Some(failure) = response
            .parts_mut()
            .extensions
            .remove::<super::render::ViewFailure>()
        {
            let view_error = Exception::Error(&failure.error);
            let _ = self.report_with_request(request, &view_error).await;
        }
        response
    }

    fn render_unmapped(&self, request: &Request, exception: &Exception<'_>) -> Response {
        let response = self.render_unmapped_core(request, exception);
        self.respond(
            with_exception_headers(response, exception),
            exception,
            request,
        )
    }

    fn render_unmapped_core(&self, request: &Request, exception: &Exception<'_>) -> Response {
        self.configuration()
            .as_ref()
            .and_then(|config| config.render_using(exception, request))
            .or_else(|| {
                exception
                    .downcast_ref::<HttpResponseException>()
                    .and_then(HttpResponseException::take_response)
            })
            .unwrap_or_else(|| {
                let json = self.renders_json(request, exception);
                self.render_default(request, exception, json)
            })
    }

    fn renders_json(&self, request: &Request, exception: &Exception<'_>) -> bool {
        self.configuration().as_ref().map_or_else(
            || request.is_api_request() || request.expects_json(),
            |config| config.renders_json(request, exception),
        )
    }

    fn render_default(&self, request: &Request, exception: &Exception<'_>, json: bool) -> Response {
        let error = exception
            .downcast_ref::<HttpError>()
            .map(HttpError::for_rendering);
        let debug = || {
            self.owner
                .upgrade()
                .and_then(|owner| {
                    owner
                        .get::<dyn crate::contracts::config::Repository>("config")
                        .ok()
                })
                .is_some_and(|config| {
                    config.get("app.debug") == Some(serde_json::Value::Bool(true))
                })
        };
        super::render::default_response(request, exception, error, json, debug)
    }

    async fn respond_async(
        &self,
        response: Response,
        exception: &Exception<'_>,
        request: &mut Request,
    ) -> Response {
        match self.configuration() {
            Some(config) => {
                config
                    .respond_using_async(response, exception, request)
                    .await
            }
            None => response,
        }
    }

    fn respond(
        &self,
        response: Response,
        exception: &Exception<'_>,
        request: &Request,
    ) -> Response {
        match self.configuration().as_ref() {
            Some(config) => config.respond_using(response, exception, request),
            None => response,
        }
    }

    fn duplicate(&self, exception: &Exception<'_>, claim: bool) -> bool {
        if !self
            .configuration()
            .as_ref()
            .is_some_and(Exceptions::suppress_duplicates)
        {
            return false;
        }
        let Some(shared) = exception
            .error()
            .downcast_ref::<SharedException>()
            .or_else(|| exception.downcast_chain_ref::<SharedException>())
        else {
            return false;
        };
        let identity = shared.identity();
        let mut reported = self
            .reported
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        reported.retain(|entry| entry.strong_count() > 0);
        let duplicate = reported.iter().any(|entry| entry.ptr_eq(&identity));
        if claim && !duplicate {
            reported.push(identity);
        }
        duplicate
    }

    fn allowed(&self, exception: &Exception<'_>) -> bool {
        if exception.suppresses_reporting() {
            return false;
        }
        let default = exception.downcast_ref::<HttpResponseException>().is_none()
            && exception
                .downcast_ref::<HttpError>()
                .is_none_or(|error| match error {
                    HttpError::Application(error) => error.status().is_server_error(),
                    HttpError::Internal { .. } | HttpError::TimedOut(_) => true,
                    _ => false,
                });
        self.configuration()
            .as_ref()
            .map_or(default, |configuration| {
                configuration.allows_reporting(exception, default)
            })
    }

    async fn allows_throttle(&self, exception: &Exception<'_>) -> bool {
        match self
            .configuration()
            .as_ref()
            .and_then(|config| config.report_throttle(exception))
        {
            Some((ReportThrottle::Lottery(lottery), _)) => lottery.choose(),
            Some((ReportThrottle::Limit(limit), kind)) => {
                // 类型已被擦除且没有显式键时，按上游限流失败的规则放行原异常。
                if limit.key.is_empty() && kind.is_none() {
                    return true;
                }
                // 同步入口先登记工作，不能在移交前获取缓存锁。
                if super::native_report::starting_report() {
                    tokio::task::yield_now().await;
                }
                self.admit_report(limit, kind.unwrap_or_default()).await
            }
            Some((ReportThrottle::Unlimited, _)) | None => true,
        }
    }

    async fn admit_report(&self, limit: Limit, kind: &str) -> bool {
        let Some(repository) = self.owner.upgrade().and_then(|owner| {
            owner
                .get::<RateLimiter>("rateLimiter")
                .ok()?
                .repository()
                .ok()
        }) else {
            return true;
        };
        let key = if limit.key.is_empty() {
            counters::key("exception-report-type", "", kind)
        } else {
            counters::key("exception-report", "", &limit.key)
        };
        let quota = Quota {
            key,
            max: limit.max_attempts,
            decay: limit.decay_seconds,
            charge: true,
        };
        // A failed throttle must leave the original exception reportable.
        !matches!(
            counters::admit(repository.as_ref(), &[quota]).await,
            Ok(Admission::Denied { .. })
        )
    }

    fn configured_shared_error(&self, exception: &Exception<'_>) -> Option<SharedException> {
        let HttpError::Application(error) = exception.downcast_ref::<HttpError>()? else {
            return None;
        };
        if error.has_explicit_status() {
            return None;
        }
        self.configuration()?
            .application_status(error)
            .map(SharedException::application)
    }

    pub(super) async fn report_application(&self, shared: &SharedException) -> LogResult<()> {
        let original = Exception::Error(shared);
        let configured = self.configured_shared_error(&original);
        let exception = configured
            .as_ref()
            .map_or(original, |error| Exception::Error(error));
        self.report_contextual(&exception, None, false).await
    }

    async fn report_contextual(
        &self,
        original: &Exception<'_>,
        request: Option<&mut Request>,
        resolve_user: bool,
    ) -> LogResult<()> {
        let mapped = self
            .configuration()
            .and_then(|config| config.map_exception(original));
        let exception = mapped.as_ref().map(Exception::Mapped).unwrap_or(*original);
        if !self.should_report(&exception).await || self.duplicate(&exception, true) {
            return Ok(());
        }
        self.write_report(&exception, request, resolve_user).await
    }

    async fn write_report(
        &self,
        exception: &Exception<'_>,
        request: Option<&mut Request>,
        resolve_user: bool,
    ) -> LogResult<()> {
        let identity = (self as *const Self as usize, exception_identity(exception));
        CURRENTLY_REPORTING
            .scope(
                Some(identity),
                self.write_report_inner(exception, request, resolve_user),
            )
            .await
    }
    async fn write_report_inner(
        &self,
        exception: &Exception<'_>,
        mut request: Option<&mut Request>,
        resolve_user: bool,
    ) -> LogResult<()> {
        if self
            .configuration()
            .as_ref()
            .is_some_and(|configuration| !configuration.should_continue_reporting(exception))
        {
            return Ok(());
        }
        crate::testing::exception_handler_fake::record_response_exception(|| {
            super::view_exception::shared_owner(exception)
        });
        let owner = self.owner.upgrade();
        let logger = owner
            .as_ref()
            .and_then(|owner| owner.make::<dyn crate::contracts::log::Logger>().ok());
        if let Some(logger) = logger {
            let configuration_snapshot = self.configuration();
            let configuration = configuration_snapshot.as_ref();
            let level = configuration.map_or(Level::Error, |config| config.report_level(exception));
            let mut context = match request.as_deref_mut() {
                Some(request) => {
                    self.context_for_exception_with_request(request, exception)
                        .await?
                        .fields
                }
                None if resolve_user => self.context_for_exception(exception).await?.fields,
                None => {
                    let mut fields = self.build_context_for_exception(exception)?;
                    self.merge_context_user(&mut fields);
                    fields
                }
            };
            if let Some(error) = exception.downcast_ref::<HttpError>() {
                context.insert("status".into(), error.status().as_u16().into());
            }
            let snapshot = self.build_log_exception(exception, None, true);
            if let Some(owner) = &owner {
                let identity = exception
                    .error()
                    .downcast_ref::<SharedException>()
                    .map(|shared| {
                        crate::foundation::observability::ExceptionIdentity::new(shared.identity())
                    });
                let telemetry_snapshot = context
                    .get("stacktrace")
                    .filter(|value| value.is_string())
                    .and_then(|trace| {
                        let mut snapshot = snapshot.as_object()?.clone();
                        snapshot.insert("stacktrace".into(), trace.clone());
                        Some(serde_json::Value::Object(snapshot))
                    });
                crate::foundation::observability::report(
                    owner,
                    identity,
                    telemetry_snapshot.as_ref().unwrap_or(&snapshot),
                );
            }
            if let Some(request) = request {
                return logger
                    .log_with_exception_for_request(
                        request,
                        level,
                        &exception.error().to_string(),
                        &context,
                        &snapshot,
                    )
                    .await;
            }
            return logger.log_with_exception(
                level,
                &exception.error().to_string(),
                &context,
                None,
                &snapshot,
            );
        }
        // Startup can fail before the log binding is installed.
        if let Exception::Http(error) = exception {
            writeln!(io::stderr().lock(), "HTTP exception: {error}")
                .map_err(|error| LogError::WriteFailed(Box::new(error)))?;
        }
        Ok(())
    }
}

impl ExceptionHandler for Handler {
    fn register(&self) -> Result<(), crate::contracts::container::BindingResolutionError> {
        Ok(())
    }
    fn configure(
        &self,
        update: &mut dyn FnMut(&mut Exceptions),
    ) -> Result<(), crate::contracts::container::BindingResolutionError> {
        let mut configuration = self
            .configuration
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut candidate = configuration.clone().unwrap_or_default();
        update(&mut candidate);
        let retired = configuration.replace(candidate);
        drop(configuration);
        drop(retired);
        Ok(())
    }
    fn flash_exclusions(&self) -> Vec<String> {
        self.configuration()
            .as_ref()
            .map_or_else(Vec::new, |config| config.flash_exclusions().to_vec())
    }

    fn is_reporting(&self, exception: &Exception<'_>) -> Option<bool> {
        let identity = (self as *const Self as usize, exception_identity(exception));
        Some(
            CURRENTLY_REPORTING
                .try_with(|current| *current == Some(identity))
                .unwrap_or(false),
        )
    }
    fn render_http<'a>(
        &'a self,
        request: &'a mut Request,
        error: &'a HttpError,
    ) -> HttpFuture<'a, Response> {
        Box::pin(async move { Handler::render_http(self, request, error).await })
    }

    fn render_http_response<'a>(
        &'a self,
        request: &'a mut Request,
        error: &'a HttpError,
    ) -> HttpFuture<'a, Response> {
        Box::pin(async move { self.render_http_response_only(request, error).await })
    }

    fn build_context_for_exception(
        &self,
        exception: &Exception<'_>,
    ) -> Result<crate::log::LogContext, crate::contracts::container::BindingResolutionError> {
        Ok(self
            .configuration()
            .as_ref()
            .map(|config| config.report_context(exception))
            .unwrap_or_default())
    }
    fn context_for_exception<'a, 'e>(
        &'a self,
        exception: &'a Exception<'e>,
    ) -> HttpFuture<
        'a,
        Result<
            crate::contracts::debug::ExceptionContext<'e>,
            crate::contracts::container::BindingResolutionError,
        >,
    > {
        Box::pin(async move {
            let mut fields = self.build_context_for_exception(exception)?;
            self.resolve_context_user(None).await;
            self.merge_context_user(&mut fields);
            Ok(crate::contracts::debug::ExceptionContext {
                fields,
                exception: *exception,
            })
        })
    }
    fn context_for_exception_with_request<'a, 'e>(
        &'a self,
        request: &'a mut Request,
        exception: &'a Exception<'e>,
    ) -> HttpFuture<
        'a,
        Result<
            crate::contracts::debug::ExceptionContext<'e>,
            crate::contracts::container::BindingResolutionError,
        >,
    > {
        Box::pin(async move {
            let mut fields = self.build_context_for_exception(exception)?;
            self.resolve_context_user(Some(request)).await;
            self.merge_context_user(&mut fields);
            Ok(crate::contracts::debug::ExceptionContext {
                fields,
                exception: *exception,
            })
        })
    }

    fn build_log_exception(
        &self,
        exception: &Exception<'_>,
        name: Option<&'static str>,
        reported: bool,
    ) -> serde_json::Value {
        let configuration_snapshot = self.configuration();
        let configuration = configuration_snapshot.as_ref();
        let name = name
            .or_else(|| configuration.and_then(|config| config.node_name(exception.root_error())));
        let context = configuration
            .filter(|_| !reported)
            .map(|config| config.report_context(exception))
            .unwrap_or_default();
        crate::log::json::snapshot(
            exception,
            name,
            |error| {
                configuration
                    .map(|config| config.node_context(error))
                    .unwrap_or_default()
            },
            context,
        )
    }

    fn should_stop_retries(&self, exception: &Exception<'_>) -> bool {
        self.configuration()
            .as_ref()
            .is_some_and(|configuration| configuration.stops_retries(exception))
    }

    fn should_report<'a>(&'a self, exception: &'a Exception<'_>) -> HttpFuture<'a, bool> {
        Box::pin(async move {
            if self.duplicate(exception, false) {
                return false;
            }
            let configured = self.configured_shared_error(exception);
            let exception = configured
                .as_ref()
                .map_or(*exception, |error| Exception::Error(error));
            self.allowed(&exception) && self.allows_throttle(&exception).await
        })
    }

    fn report<'a>(&'a self, exception: &'a Exception<'_>) -> HttpFuture<'a, LogResult<()>> {
        Box::pin(async move { self.report_contextual(exception, None, true).await })
    }
    fn report_with_request<'a>(
        &'a self,
        request: &'a mut Request,
        exception: &'a Exception<'_>,
    ) -> HttpFuture<'a, LogResult<()>> {
        Box::pin(async move { self.report_contextual(exception, Some(request), true).await })
    }

    fn render(&self, request: &Request, exception: &Exception<'_>) -> Response {
        let mapped = self
            .configuration()
            .and_then(|config| config.map_exception(exception));
        let exception = mapped.as_ref().map(Exception::Mapped).unwrap_or(*exception);
        self.render_unmapped(request, &exception)
    }

    fn render_for_console(&self, output: &mut Output, exception: &Exception<'_>) {
        writeln!(output.stderr, "{}", exception.error()).expect("writing to String");
    }
}

fn name_view_failure(error: HttpError, view: &str) -> HttpError {
    let HttpError::Internal { source } = error else {
        return error;
    };
    match source.downcast::<crate::view::ViewError>() {
        Ok(error) => crate::Error::from(*error)
            .context(format!("无法渲染视图 {view}"))
            .into(),
        Err(source) => HttpError::Internal { source },
    }
}

fn with_exception_headers(response: Response, exception: &Exception<'_>) -> Response {
    let response = match exception.downcast_ref::<HttpError>() {
        Some(error @ HttpError::Application(_)) => error.with_response_headers(response),
        _ => response,
    };
    if exception
        .downcast_ref::<crate::http::middleware::TokenMismatch>()
        .is_some()
    {
        HttpError::TokenMismatch.with_response_headers(response)
    } else {
        response
    }
}
