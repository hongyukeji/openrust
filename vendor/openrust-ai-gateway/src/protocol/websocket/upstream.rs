use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use http::{HeaderMap, HeaderValue, StatusCode, header};
use openrust::http::client::{Response, WebSocket, WebSocketMessage};
use openrust_ai::{AiError, AiResult, TextProvider};
use serde_json::Value;

use super::{MAX_STREAMS, StreamId, WRITE_TIMEOUT};

pub(super) struct IdleConnection {
    lane: StreamId,
    scope: String,
    previous: Option<String>,
    socket: WebSocket,
}

pub(super) struct Continuation {
    pub(super) parent: String,
    pub(super) input: Vec<Value>,
}

pub(in crate::protocol) struct Upstream {
    idle: Arc<Mutex<VecDeque<IdleConnection>>>,
    completed: Arc<Mutex<Option<IdleConnection>>>,
    lane: StreamId,
    continuation: Option<Continuation>,
    pub(in crate::protocol) warmup: bool,
}

impl Upstream {
    pub(super) fn new(
        idle: Arc<Mutex<VecDeque<IdleConnection>>>,
        lane: StreamId,
        continuation: Option<Continuation>,
        warmup: bool,
    ) -> Self {
        Self {
            idle,
            completed: Arc::new(Mutex::new(None)),
            lane,
            continuation,
            warmup,
        }
    }

    pub(super) fn cache_completed(&self) {
        let Some(connection) = self
            .completed
            .lock()
            .ok()
            .and_then(|mut entry| entry.take())
        else {
            return;
        };
        if let Ok(mut idle) = self.idle.lock() {
            if idle.len() == MAX_STREAMS {
                idle.pop_front();
            }
            idle.push_back(connection);
        }
    }

    pub(in crate::protocol) async fn relay(
        &self,
        provider: &dyn TextProvider,
        scope: String,
        mut data: Value,
    ) -> AiResult<Response> {
        let cached = {
            let mut idle = self.idle.lock().map_err(|_| AiError::Transport)?;
            idle.iter()
                .position(|entry| entry.lane == self.lane)
                .and_then(|index| idle.remove(index))
                .filter(|entry| entry.scope == scope)
        };
        let fields = data.as_object_mut().ok_or(AiError::InvalidPrompt)?;
        if let Some(continuation) = &self.continuation
            && cached.as_ref().and_then(|entry| entry.previous.as_deref())
                == Some(&continuation.parent)
        {
            fields.insert("input".into(), Value::Array(continuation.input.clone()));
            fields.insert(
                "previous_response_id".into(),
                continuation.parent.clone().into(),
            );
        }
        let mut socket = match cached {
            Some(entry) => entry.socket,
            None => provider.connect_responses_websocket().await?,
        };
        fields.remove("stream");
        fields.insert("type".into(), "response.create".into());
        if self.warmup {
            fields.insert("generate".into(), false.into());
        }
        tokio::time::timeout(
            WRITE_TIMEOUT,
            socket.send(WebSocketMessage::Text(data.to_string().into())),
        )
        .await
        .map_err(|_| AiError::Timeout)?
        .map_err(|_| AiError::Transport)?;

        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/event-stream"),
        );
        let completed = self.completed.clone();
        let lane = self.lane.clone();
        let stream = async_stream::stream! {
            let mut response_id = None;
            // 终态通过网关校验和结算后，下游回合才会将连接移入空闲池。
            loop {
                let Ok(Some(Ok(frame))) = tokio::time::timeout(Duration::from_secs(60), socket.next()).await else {
                    break;
                };
                let text = match frame {
                    WebSocketMessage::Text(text) => text,
                    WebSocketMessage::Ping(_) => {
                        if !matches!(tokio::time::timeout(WRITE_TIMEOUT, socket.flush()).await, Ok(Ok(()))) {
                            break;
                        }
                        continue;
                    }
                    WebSocketMessage::Pong(_) => continue,
                    _ => break,
                };
                let Ok(event) = serde_json::from_str::<Value>(text.as_str()) else {
                    break;
                };
                let Some(kind) = event["type"].as_str() else {
                    break;
                };
                let id = event["response"]["id"].as_str();
                if kind == "response.created" {
                    let Some(id) = id.filter(|id| crate::gateway::valid_reported_identifier(id)) else {
                        break;
                    };
                    if response_id.as_deref().is_some_and(|previous| previous != id) {
                        break;
                    }
                    response_id = Some(id.to_owned());
                }
                if matches!(kind, "response.completed" | "response.incomplete" | "response.failed" | "response.cancelled")
                    && response_id.as_deref().is_some_and(|expected| id != Some(expected))
                {
                    break;
                }
                let bytes = format!("data: {event}\n\n").into();
                if matches!(kind, "response.completed" | "response.incomplete") {
                    if let Ok(mut completed) = completed.lock() {
                        let previous = (kind == "response.completed").then(|| {
                            event["response"]["id"].as_str().map(str::to_owned)
                        }).flatten();
                        *completed = Some(IdleConnection { lane, scope, previous, socket });
                    }
                    yield Ok(bytes);
                    break;
                }
                yield Ok(bytes);
                if matches!(kind, "error" | "response.failed" | "response.cancelled") {
                    break;
                }
            }
        };
        Ok(Response::new_stream(
            StatusCode::OK,
            headers,
            Box::pin(stream),
        ))
    }
}
