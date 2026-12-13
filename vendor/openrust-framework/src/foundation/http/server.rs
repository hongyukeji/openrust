use std::{error::Error, io, net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    Router,
    body::Body,
    extract::{Request as TransportRequest, State},
    response::{Html, IntoResponse as _, Response as TransportResponse},
};
use futures_util::FutureExt as _;
use hyper::{body::Incoming, server::conn::http1};
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use tokio::{net::TcpListener, sync::watch, task::JoinSet};
use tower::{Service, ServiceExt as _};

use super::Kernel;
use crate::{
    config::{ConfigError, Value},
    contracts::{config::Repository, foundation::Application as _, http::Kernel as _},
    foundation::{
        Runner, RunnerContext, RunningService, RuntimeResult, runner, runner_pattern::RunnerFilter,
    },
    http::{Request, request_id::RequestId},
};

impl Kernel {
    pub(in crate::foundation) fn into_router(mut self) -> Router {
        // 共享启动 Future，使首个客户端断开时，其余请求仍可继续完成启动。
        let kernel = Box::pin(async move {
            let result = crate::errors::panic::catch(false, self.bootstrap())
                .await
                .unwrap_or_else(|panic| {
                    Err(super::BootstrapError::LifecycleFailed {
                        source: panic.into_error().into(),
                    })
                });
            match result {
                Ok(()) => Ok(Arc::new(self)),
                Err(error) => {
                    tracing::error!(%error, "HTTP 应用启动失败");
                    Err(self.application.shared.health_path.get().cloned())
                }
            }
        })
        .shared();
        Router::new().fallback(move |request: TransportRequest| {
            let kernel = kernel.clone();
            async move {
                match kernel.await {
                    Ok(kernel) => kernel.handle_transport(request).await,
                    Err(health_path)
                        if matches!(*request.method(), http::Method::GET | http::Method::HEAD)
                            && health_path.as_deref() == Some(request.uri().path()) =>
                    {
                        let body = if request.method() == http::Method::HEAD {
                            ""
                        } else {
                            "<!DOCTYPE html><html lang=\"en\"><title>Application down</title></html>"
                        };
                        let mut response =
                            (http::StatusCode::SERVICE_UNAVAILABLE, Html(body)).into_response();
                        let id = RequestId::of(request.headers());
                        response.headers_mut().insert(
                            crate::http::request_id::HEADER_NAME,
                            http::HeaderValue::from_str(id.as_str()).expect("请求 ID 已验证"),
                        );
                        response
                    }
                    Err(_) => http::StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                }
            }
        })
    }

    /// Boots the application and binds its configured HTTP address.
    pub async fn listen(&mut self) -> Result<TcpListener, Box<dyn Error + Send + Sync>> {
        self.bootstrap().await?;
        listen_for(self.get_application()).await
    }

    pub(in crate::foundation) async fn serve(mut self) -> Result<(), Box<dyn Error + Send + Sync>> {
        let marker = self.application.storage_path("framework/down");
        if super::prerender::has_template(&marker).await {
            return super::prerender::serve(self, marker).await;
        }
        self.bootstrap_http(None).await?;
        self.serve_ready().await
    }

    pub(super) async fn serve_ready(self) -> RuntimeResult<()> {
        let app = self.application.share();
        let filter = RunnerFilter::from_config(app.config()?.as_ref())?;
        let http = Arc::new(HttpRunner(Arc::new(self)));
        let runners = runner::configured(&app, Some(http), &filter).await?;
        runner::run_until(runners, runner::wait_for_shutdown()).await
    }
}

struct HttpRunner(Arc<Kernel>);

impl Runner for HttpRunner {
    fn signature(&self) -> &str {
        runner::HTTP
    }

    fn should_run(&self) -> crate::http::HttpFuture<'_, RuntimeResult<bool>> {
        Box::pin(
            async move { http_eligible(self.0.application.config()?.as_ref()).map_err(Into::into) },
        )
    }

    fn run(&self, context: RunnerContext) -> crate::http::HttpFuture<'_, RuntimeResult<()>> {
        Box::pin(async move {
            self.prepare(context)
                .await?
                .expect("HTTP runner prepares a listener")
                .await
        })
    }

    fn prepare(
        &self,
        context: RunnerContext,
    ) -> crate::http::HttpFuture<'_, RuntimeResult<Option<RunningService>>> {
        Box::pin(async move {
            self.0.check_auth_pages()?;
            let listener = listen_for(&self.0.application).await?;
            let kernel = self.0.clone();
            let run: RunningService = Box::pin(async move {
                println!("Server running on http://{}", listener.local_addr()?);
                kernel.serve_on(listener, context).await
            });
            Ok(Some(run))
        })
    }
}

pub(super) fn http_eligible(config: &dyn Repository) -> Result<bool, ConfigError> {
    match config.get("app.host") {
        None | Some(Value::Null) => Ok(false),
        Some(Value::String(host)) => Ok(!host.trim().is_empty()),
        _ => Err(ConfigError::InvalidType {
            key: "app.host".into(),
            expected: "a string",
        }),
    }
}

pub(super) async fn listen_for(
    application: &super::Application,
) -> Result<TcpListener, Box<dyn Error + Send + Sync>> {
    let (host, port) = listener_address(application.config()?.as_ref())?;
    TcpListener::bind((host.as_str(), port))
        .await
        .map_err(|error| {
            io::Error::new(error.kind(), format!("cannot bind HTTP listener: {error}")).into()
        })
}

async fn handle(
    State((kernel, shutdown)): State<(Arc<Kernel>, RunnerContext)>,
    mut request: TransportRequest,
) -> TransportResponse {
    request
        .extensions_mut()
        .insert(crate::http::RequestSecurity(false));
    let tasks = kernel.application.background_tasks();
    tokio::select! {
        response = crate::http::request_context::SERVER_SHUTDOWN.scope(shutdown, kernel.handle_transport(request)) => response,
        _ = tasks.cancelled() => http::StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

impl Kernel {
    async fn serve_on(
        self: Arc<Self>,
        listener: TcpListener,
        shutdown: RunnerContext,
    ) -> RuntimeResult<()> {
        let termination_tasks = self.termination_tasks.clone();
        let application = self.application.share();
        application.start_ticks(crate::foundation::Host::Server);
        let shutdown_application = application.share();
        let deadline = shutdown.clone();
        let idle = idle_timeout(application.config()?.as_ref())?;
        let router = Router::new()
            .fallback(handle)
            .with_state((self, shutdown.clone()));
        let server = serve_connections(listener, router, idle, async move {
            shutdown.cancelled_owned().await;
            shutdown_application.begin_shutdown();
        });
        let drain = async {
            let result = server.await;
            application.begin_shutdown();
            termination_tasks.close();
            termination_tasks.wait().await;
            application.finish_background().await;
            result.map_err(Into::into)
        };
        drain_with_deadline(&application, deadline, drain).await
    }

    pub(in crate::foundation) async fn serve_development(
        self,
        listener: TcpListener,
        shutdown: impl Future<Output = io::Result<()>>,
    ) -> RuntimeResult<()> {
        let cancellation = RunnerContext::new();
        let server = Arc::new(self).serve_on(listener, cancellation.clone());
        tokio::pin!(server);
        tokio::select! {
            result = &mut server => result,
            signal = shutdown => {
                cancellation.cancel();
                server.await?;
                Ok(signal?)
            }
        }
    }

    /// Dispatches an HTTP transport request and tracks response transmission and termination.
    pub async fn handle_transport(
        self: Arc<Self>,
        incoming: TransportRequest,
    ) -> TransportResponse {
        let id = RequestId::of(incoming.headers());
        let access = super::access_log::AccessLog::start(&self.application, &incoming, &id);
        self.handle_transport_with_log(incoming, id, access).await
    }

    pub(super) async fn handle_transport_with_log(
        self: Arc<Self>,
        incoming: TransportRequest,
        id: RequestId,
        mut access: Option<super::access_log::AccessLog>,
    ) -> TransportResponse {
        let method = incoming.method().clone();
        let mut request = Request::from_http(incoming.map(|body| self.body_timeout.wrap(body)));
        request
            .extensions_mut()
            .insert(super::TransportRequestId(id));
        let (response, observation) = self.handle_observed(&mut request).await;
        if let Some(access) = &mut access
            && request
                .extensions()
                .get::<super::access_log::RedactPath>()
                .is_some()
        {
            access.redact_path();
        }
        let terminate = request
            .parts()
            .extensions
            .get::<super::Termination>()
            .is_some()
            || request
                .parts()
                .extensions
                .get::<crate::concurrency::DeferredCallbacks>()
                .is_some();
        let (parts, mut body) = response.into_parts();
        if terminate {
            let (request, _) = request.into_parts();
            body = super::termination::ResponseBody::wrap(body, self, request, parts.clone());
        }
        body = super::access_log::track_response(access, Some(observation), &method, &parts, body);
        TransportResponse::from_parts(parts, body)
    }
}

pub(super) fn idle_timeout(config: &dyn Repository) -> Result<Option<Duration>, ConfigError> {
    let seconds = match config.get("server.idle_timeout") {
        None | Some(Value::Null) => 75,
        Some(value) => value.as_u64().ok_or_else(|| ConfigError::InvalidType {
            key: "server.idle_timeout".into(),
            expected: "a non-negative integer in seconds",
        })?,
    };
    // 与上游一致，限制极大配置值以避免计时器的截止时间溢出。
    const MAX_SECONDS: u64 = 365 * 24 * 60 * 60;
    Ok((seconds != 0).then(|| Duration::from_secs(seconds.min(MAX_SECONDS))))
}

pub(super) async fn serve_connections(
    mut listener: TcpListener,
    router: Router,
    idle: Option<Duration>,
    shutdown: impl Future<Output = ()>,
) -> io::Result<()> {
    let mut builder = http1::Builder::new();
    builder.timer(TokioTimer::new()).header_read_timeout(idle);
    let mut make_service = router.into_make_service_with_connect_info::<SocketAddr>();
    let (signal, stopped) = watch::channel(());
    let mut connections = JoinSet::new();
    tokio::pin!(shutdown);

    loop {
        let (stream, peer) = tokio::select! {
            () = &mut shutdown => break,
            _ = connections.join_next(), if !connections.is_empty() => continue,
            accepted = axum::serve::Listener::accept(&mut listener) => accepted,
        };
        // 尽快发送小块响应，避免为合并 TCP 数据而等待。
        let _ = stream.set_nodelay(true);
        let service = make_service
            .call(peer)
            .await
            .unwrap_or_else(|never| match never {});
        let service =
            service.map_request(|request: http::Request<Incoming>| request.map(Body::new));
        let builder = builder.clone();
        let mut stopped = stopped.clone();
        connections.spawn(async move {
            let connection = builder
                .serve_connection(TokioIo::new(stream), TowerToHyperService::new(service))
                .with_upgrades();
            tokio::pin!(connection);
            tokio::select! {
                _ = &mut connection => {},
                _ = stopped.changed() => {
                    connection.as_mut().graceful_shutdown();
                    let _ = connection.await;
                }
            }
        });
    }

    drop(listener);
    drop(signal);
    while connections.join_next().await.is_some() {}
    Ok(())
}

pub(super) async fn drain_with_deadline(
    application: &super::Application,
    deadline: RunnerContext,
    drain: impl Future<Output = RuntimeResult<()>>,
) -> RuntimeResult<()> {
    let mut drain = std::pin::pin!(drain);
    tokio::select! {
        result = drain.as_mut() => result,
        _ = async {
            deadline.cancelled().await;
            tokio::time::sleep(application.shutdown_timeout()).await;
        } => {
            application.background_tasks().cut_off();
            // 给收到取消信号的请求和后台任务留出最后的资源释放时间。
            match tokio::time::timeout(std::time::Duration::from_secs(1), drain.as_mut()).await {
                Ok(result) => result,
                Err(_) => Ok(()),
            }
        }
    }
}

fn listener_address(config: &dyn Repository) -> Result<(String, u16), ConfigError> {
    let host = match config.get("app.host") {
        Some(Value::String(host)) if !host.trim().is_empty() => host,
        _ => {
            return Err(ConfigError::InvalidType {
                key: "app.host".to_owned(),
                expected: "a non-empty host",
            });
        }
    };
    let port = config
        .get("app.port")
        .and_then(|port| port.as_u64())
        .and_then(|port| u16::try_from(port).ok())
        .ok_or_else(|| ConfigError::InvalidType {
            key: "app.port".to_owned(),
            expected: "an integer from 0 to 65535",
        })?;
    Ok((host, port))
}
