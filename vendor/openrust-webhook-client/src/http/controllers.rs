use crate::{
    Error, Result, WebhookConfig, WebhookProcessor, WebhookRequest, WebhookRuntime,
    events::{ReceiptOutcome, WebhookReceiptObserved},
};
use openrust::{
    contracts::{container::Container as _, foundation::Application as _, routing::Handler},
    events::Dispatcher,
    http::{HttpError, HttpFuture, Request, Response},
    support::facades::{App, Facade},
};
use std::{sync::Arc, time::Instant};

/// 显式注册的接收控制器；与手动 Processor 共享流程，不自动绕过 CSRF。
pub struct WebhookController;
impl WebhookController {
    pub async fn invoke(
        &self,
        request: &mut Request,
        config: Arc<WebhookConfig>,
    ) -> Result<Response> {
        let app = App::get_facade_root().map_err(Error::binding)?;
        let started = Instant::now();
        let snapshot = match WebhookRequest::from_request(request, &config).await {
            Ok(snapshot) => snapshot,
            Err(error) => {
                if config.observe_receipts().unwrap_or(false)
                    && let Ok(events) = app.container().get::<Dispatcher>("events")
                {
                    request
                        .with_container(async {
                            WebhookReceiptObserved {
                                outcome: ReceiptOutcome::Rejected,
                                elapsed: started.elapsed(),
                            }
                            .dispatch(events.as_ref())
                            .await;
                        })
                        .await;
                }
                return Err(error);
            }
        };
        // 工厂、处理流程共用同一次原生请求借用，允许合法的请求依赖在流程内使用。
        request
            .with_container(async {
                let runtime = WebhookRuntime::from_application(app, config.clone()).await?;
                WebhookProcessor::new(&snapshot, &config, &runtime)
                    .process()
                    .await
            })
            .await
    }
}
impl Handler for WebhookController {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, std::result::Result<Response, HttpError>> {
        Box::pin(async move {
            let app = App::get_facade_root()?;
            let config = request.with_container(app.make::<WebhookConfig>()).await?;
            self.invoke(request, config)
                .await
                .map_err(Error::into_http_error)
        })
    }
}
