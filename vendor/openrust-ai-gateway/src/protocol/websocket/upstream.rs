use std::{
    collections::{HashSet, VecDeque},
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use http::{HeaderMap, HeaderValue, StatusCode, header};
use openrust::http::client::{Response, WebSocket, WebSocketMessage};
use openrust_ai::{AiError, AiResult, TextProvider};
use serde_json::{Value, json};

use super::{MAX_STREAMS, Steering, SteeringAdmission, StreamId, WRITE_TIMEOUT};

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
    pub(in crate::protocol) steering: Arc<Steering>,
}

impl Upstream {
    pub(super) fn new(
        idle: Arc<Mutex<VecDeque<IdleConnection>>>,
        lane: StreamId,
        continuation: Option<Continuation>,
        warmup: bool,
        steering: Arc<Steering>,
    ) -> Self {
        Self {
            idle,
            completed: Arc::new(Mutex::new(None)),
            lane,
            continuation,
            warmup,
            steering,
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
        admission: Option<SteeringAdmission>,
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
        let steering = self.steering.clone();
        let stream = async_stream::stream! {
            let mut response_id = None;
            let mut commands = admission.as_ref().and_then(|_| steering.receive());
            let mut successor = None;
            let mut submissions = Vec::<(Value, Option<String>)>::new();
            let mut parent_finished = false;
            let mut waiting_for_tools = false;
            let mut pending_announced = HashSet::new();
            let mut tool_continued = false;
            let mut finished_parents = HashSet::new();
            // 终态通过网关校验和结算后，下游回合才会将连接移入空闲池。
            loop {
                let frame = tokio::select! {
                    input = async { commands.as_mut().expect("转向接收器已启用").recv().await },
                        if commands.is_some() && response_id.is_some()
                            && (!parent_finished || waiting_for_tools && submissions.iter().all(|(_, id)| id.is_some())) => {
                        let Some(request) = input else {
                            commands = None;
                            continue;
                        };
                        let parent = request.parent;
                        let input = request.input;
                        if response_id.as_deref() != Some(parent.as_str()) {
                            yield Ok(sse(&json!({"type":"response.steer.failed",
                                "steer":{"previous_response_id":parent},
                                "error":{"code":"response_not_found","message":"活动响应已结束"}})));
                            continue;
                        }
                        if let Some(settings) = request.continuation {
                            if !waiting_for_tools {
                                break;
                            }
                            let mut frame = json!({"type":"response.create","previous_response_id":parent,
                                "model":data["model"],"store":false,"input":&input});
                            for key in ["max_output_tokens", "service_tier"] {
                                if let Some(value) = data.get(key).filter(|value| !value.is_null()) {
                                    frame[key] = value.clone();
                                }
                            }
                            if let Some(instructions) = settings.instructions {
                                frame["instructions"] = instructions;
                            }
                            if let Some(limit) = settings.max_output_tokens {
                                frame["max_output_tokens"] = limit.into();
                            }
                            if input.as_array().is_some_and(|items| items.iter().any(|item| item["type"] == "mcp_approval_response"))
                                && let Some(tools) = data["tools"].as_array()
                            {
                                frame["tools"] = Value::Array(tools.iter().filter(|tool| tool["type"] == "mcp").cloned().collect());
                            }
                            if !matches!(tokio::time::timeout(WRITE_TIMEOUT,
                                socket.send(WebSocketMessage::Text(frame.to_string().into()))).await, Ok(Ok(()))) {
                                break;
                            }
                            steering.save_tool_input(input);
                            frame.as_object_mut().expect("续接帧为 JSON 对象").remove("previous_response_id");
                            data = frame;
                            waiting_for_tools = false;
                            tool_continued = true;
                            continue;
                        }
                        if parent_finished || submissions.len() >= 4 {
                            yield Ok(sse(&json!({"type":"response.steer.failed",
                                "steer":{"previous_response_id":parent,"input":input},
                                "error":{"code":"too_many_pending_steers","message":"当前响应无法继续接收转向"}})));
                            continue;
                        }
                        if successor.is_none() {
                            match admission.as_ref().expect("转向用量已配置").register(data.clone()).await {
                                Ok(call) => successor = Some(call),
                                Err(code) => {
                                    yield Ok(sse(&json!({"type":"response.steer.failed",
                                        "steer":{"previous_response_id":parent},
                                        "error":{"code":code,"message":"无法登记后继响应用量"}})));
                                    continue;
                                }
                            }
                        }
                        let frame = json!({"type":"response.steer","previous_response_id":parent,"input":&input});
                        if !matches!(tokio::time::timeout(WRITE_TIMEOUT,
                            socket.send(WebSocketMessage::Text(frame.to_string().into()))).await, Ok(Ok(()))) {
                            break;
                        }
                        steering.begin();
                        submissions.push((input, None));
                        continue;
                    }
                    frame = tokio::time::timeout(Duration::from_secs(60), socket.next()) => frame,
                };
                let Ok(Some(Ok(frame))) = frame else {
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
                if matches!(kind, "response.steer.accepted" | "response.steer.failed" | "response.steer.pending") {
                    if successor.is_none() || event["steer"]["previous_response_id"].as_str() != response_id.as_deref() {
                        break;
                    }
                    let id = event["steer"]["id"].as_str().filter(|id| crate::gateway::valid_reported_identifier(id));
                    match kind {
                        "response.steer.accepted" => {
                            let Some(id) = id else { break };
                            if submissions.iter().any(|(_, known)| known.as_deref() == Some(id)) {
                                continue;
                            }
                            let Some((_, slot)) = submissions.iter_mut().find(|(_, known)| known.is_none()) else { break };
                            *slot = Some(id.to_owned());
                        }
                        "response.steer.failed" => {
                            if !event["error"]["code"].is_string() || !event["steer"].as_object().is_some_and(|steer| steer.contains_key("input")) {
                                break;
                            }
                            let position = submissions.iter().position(|(input, known)| {
                                if let Some(id) = id {
                                    if known.as_deref() == Some(id) {
                                        return true;
                                    }
                                }
                                known.is_none() && input == &event["steer"]["input"]
                            });
                            let Some(position) = position else { break };
                            submissions.remove(position);
                            if submissions.is_empty() {
                                let mut call = successor.take().expect("已有后继用量尝试");
                                call.outcome("steering_rejected");
                                if !call.settle().await {
                                    break;
                                }
                                steering.finish();
                            }
                        }
                        "response.steer.pending" => {
                            let Some(id) = id else { break };
                            if pending_announced.contains(id) || tool_continued {
                                continue;
                            }
                            if !parent_finished || !submissions.iter().any(|(_, known)| known.as_deref() == Some(id)) ||
                                !admission.as_ref().is_some_and(|admission| steering.wait_for_tools(
                                    &event, &admission.name, data["max_output_tokens"].as_u64())) {
                                break;
                            }
                            waiting_for_tools = true;
                            pending_announced.insert(id.to_owned());
                        }
                        _ => unreachable!(),
                    }
                    yield Ok(sse(&event));
                    if parent_finished && successor.is_none() {
                        break;
                    }
                    continue;
                }
                let id = event["response"]["id"].as_str();
                if kind == "response.created" {
                    let Some(id) = id.filter(|id| crate::gateway::valid_reported_identifier(id)) else {
                        break;
                    };
                    if finished_parents.contains(id) {
                        break;
                    }
                    if parent_finished && !submissions.is_empty()
                        && submissions.iter().all(|(_, id)| id.is_some()) && !waiting_for_tools
                        && response_id.as_deref() != Some(id) && event["response"]["object"] == "response"
                    {
                        let Some(call) = successor.take() else { break };
                        let inputs = submissions.drain(..).map(|(input, _)| input).collect();
                        tool_continued = false;
                        pending_announced.clear();
                        steering.bind(call, inputs);
                        if let Some(parent) = response_id.take() {
                            finished_parents.insert(parent);
                        }
                        parent_finished = false;
                    } else if response_id.as_deref().is_some_and(|previous| previous != id) {
                        break;
                    }
                    response_id = Some(id.to_owned());
                }
                if matches!(kind, "response.completed" | "response.incomplete" | "response.failed" | "response.cancelled") {
                    if id.is_some_and(|id| finished_parents.contains(id)) {
                        continue;
                    }
                    if response_id.as_deref().is_some_and(|expected| id != Some(expected)) {
                        break;
                    }
                }
                let bytes = sse(&event);
                if matches!(kind, "response.completed" | "response.incomplete") {
                    if successor.is_some() {
                        if !parent_finished {
                            parent_finished = true;
                            if kind == "response.completed"
                                && let Some(admission) = &admission
                            {
                                waiting_for_tools = steering.wait_from_parent(
                                    &event["response"], &admission.name, data["max_output_tokens"].as_u64(), &data["tools"]);
                            }
                            yield Ok(bytes);
                        }
                        continue;
                    }
                    if let Some(receiver) = commands.as_mut() {
                        receiver.close();
                        if receiver.try_recv().is_ok() {
                            yield Ok(sse(&json!({"type":"response.steer.failed",
                                "steer":{"previous_response_id":response_id},
                                "error":{"code":"response_not_found","message":"活动响应已结束"}})));
                        }
                    }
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

fn sse(event: &Value) -> axum::body::Bytes {
    format!("data: {event}\n\n").into()
}
