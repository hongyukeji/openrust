use std::{error::Error, io, sync::Arc};

use axum::{
    extract::{Request as TransportRequest, State},
    handler::Handler as _,
    response::{IntoResponse as _, Response as TransportResponse},
};
use tokio::net::TcpListener;

use super::Kernel;
use crate::{
    config::{ConfigError, Value},
    contracts::{config::Repository, foundation::Application as _, http::Kernel as _},
    foundation::{
        Runner, RunnerContext, RunningService, RuntimeResult, runner, runner_pattern::RunnerFilter,
    },
    http::Request,
};

impl Kernel {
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
        let service = handle
            .with_state((self, shutdown.clone()))
            .into_make_service_with_connect_info::<std::net::SocketAddr>();
        let server = axum::serve(listener, service).with_graceful_shutdown(async move {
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

    /// Dispatches an HTTP transport request and schedules any post-response middleware.
    pub async fn handle_transport(
        self: Arc<Self>,
        incoming: TransportRequest,
    ) -> TransportResponse {
        let mut request = Request::from_http(incoming.map(|body| self.body_timeout.wrap(body)));
        let response = self.handle(&mut request).await;
        if request
            .parts()
            .extensions
            .get::<super::Termination>()
            .is_none()
            && request
                .parts()
                .extensions
                .get::<crate::concurrency::DeferredCallbacks>()
                .is_none()
        {
            return response.into();
        }
        let (parts, body) = response.into_parts();
        let (request, _) = request.into_parts();
        let body = super::termination::ResponseBody::wrap(body, self, request, parts.clone());
        TransportResponse::from_parts(parts, body)
    }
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
