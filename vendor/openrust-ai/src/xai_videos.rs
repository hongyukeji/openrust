use std::time::Duration;

use openrust::http::{HttpFuture, client::Response};
use serde_json::Value;

use crate::{AiError, AiResult, connection::Connection, text::transport_error};

#[derive(Clone, Copy)]
pub enum XaiVideoOperation {
    Generate,
    Edit,
    Extend,
}

/// 复用具名 xAI 连接提交视频请求和查询任务状态。
pub trait XaiVideoGateway: Send + Sync {
    fn video_scope(&self) -> AiResult<String>;

    fn submit_video<'a>(
        &'a self,
        operation: XaiVideoOperation,
        payload: &'a Value,
    ) -> HttpFuture<'a, AiResult<Response>>;

    fn get_video<'a>(&'a self, id: &'a str) -> HttpFuture<'a, AiResult<Response>>;
}

impl XaiVideoGateway for Connection {
    fn video_scope(&self) -> AiResult<String> {
        self.request_namespace("xai-videos")
    }

    fn submit_video<'a>(
        &'a self,
        operation: XaiVideoOperation,
        payload: &'a Value,
    ) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async move {
            if !payload.is_object() {
                return Err(AiError::InvalidPrompt);
            }
            let path = match operation {
                XaiVideoOperation::Generate => "videos/generations",
                XaiVideoOperation::Edit => "videos/edits",
                XaiVideoOperation::Extend => "videos/extensions",
            };
            self.request(None)?
                .retry(1, Duration::ZERO)
                .post(path, payload)
                .await
                .map_err(transport_error)
        })
    }

    fn get_video<'a>(&'a self, id: &'a str) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async move {
            if !(1..=128).contains(&id.len())
                || !id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            {
                return Err(AiError::InvalidPrompt);
            }
            self.request(None)?
                .get(&format!("videos/{id}"))
                .await
                .map_err(transport_error)
        })
    }
}
