use std::time::Duration;

use openrust::http::{HttpFuture, client::Response};
use serde_json::Value;

use crate::{AiError, AiResult, connection::Connection, text::transport_error};

const TASKS: &str = "contents/generations/tasks";

/// 通过已启用方舟视频任务的具名连接访问原生任务接口。
pub trait ArkVideoGateway: Send + Sync {
    fn ark_video_scope(&self) -> AiResult<String>;
    fn create_ark_video<'a>(&'a self, payload: &'a Value) -> HttpFuture<'a, AiResult<Response>>;
    fn get_ark_video<'a>(&'a self, id: &'a str) -> HttpFuture<'a, AiResult<Response>>;
    fn delete_ark_video<'a>(&'a self, id: &'a str) -> HttpFuture<'a, AiResult<Response>>;
}

impl ArkVideoGateway for Connection {
    fn ark_video_scope(&self) -> AiResult<String> {
        self.request_namespace("ark-videos")
    }

    fn create_ark_video<'a>(&'a self, payload: &'a Value) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async move {
            if !payload.is_object() {
                return Err(AiError::InvalidPrompt);
            }
            self.request(None)?
                .retry(1, Duration::ZERO)
                .post(TASKS, payload)
                .await
                .map_err(transport_error)
        })
    }

    fn get_ark_video<'a>(&'a self, id: &'a str) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async move {
            self.request(None)?
                .get(&task_path(id)?)
                .await
                .map_err(transport_error)
        })
    }

    fn delete_ark_video<'a>(&'a self, id: &'a str) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async move {
            self.request(None)?
                .retry(1, Duration::ZERO)
                .send(http::Method::DELETE, &task_path(id)?)
                .await
                .map_err(transport_error)
        })
    }
}

fn task_path(id: &str) -> AiResult<String> {
    if !(1..=128).contains(&id.len())
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(AiError::InvalidPrompt);
    }
    Ok(format!("{TASKS}/{id}"))
}
