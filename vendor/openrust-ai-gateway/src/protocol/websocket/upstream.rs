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
    socket: WebSocket,
}

pub(in crate::protocol) struct Upstream {
    idle: Arc<Mutex<VecDeque<IdleConnection>>>,
    lane: StreamId,
}

impl Upstream {
    pub(super) fn new(idle: Arc<Mutex<VecDeque<IdleConnection>>>, lane: StreamId) -> Self {
        Self { idle, lane }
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
        let mut socket = match cached {
            Some(entry) => entry.socket,
            None => provider.connect_responses_websocket().await?,
        };
        let fields = data.as_object_mut().ok_or(AiError::InvalidPrompt)?;
        fields.remove("stream");
        fields.insert("type".into(), "response.create".into());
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
        let idle = self.idle.clone();
        let lane = self.lane.clone();
        let stream = async_stream::stream! {
            // 只有读到完整终态的连接才允许复用。断流或下游关闭会丢弃连接。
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
                let bytes = format!("data: {event}\n\n").into();
                if matches!(kind, "response.completed" | "response.incomplete") {
                    if let Ok(mut idle) = idle.lock() {
                        if idle.len() == MAX_STREAMS {
                            idle.pop_front();
                        }
                        idle.push_back(IdleConnection { lane, scope, socket });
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
