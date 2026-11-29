use std::collections::HashSet;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use http::StatusCode;
use openrust::support::Str;
use openrust_ai::TextEndpoint;
use serde_json::Value;
use tokio::sync::mpsc;

use crate::{
    gateway::{AttemptAdmission, Call, Gateway, Key, Target, UsageAdmission},
    invocation::CallIdentity,
};

pub(in crate::protocol) struct Steering {
    requests: mpsc::Sender<SteerRequest>,
    receiver: Mutex<Option<mpsc::Receiver<SteerRequest>>>,
    enabled: AtomicBool,
    claimed: AtomicBool,
    pending: AtomicBool,
    input: Mutex<Option<Value>>,
    tool_wait: Mutex<Option<ToolWait>>,
    successor: Mutex<Option<Call>>,
}

pub(super) struct SteerRequest {
    pub(super) parent: String,
    pub(super) input: Value,
    pub(super) continuation: Option<ToolSettings>,
}

pub(super) struct ToolSettings {
    pub(super) instructions: Option<Value>,
    pub(super) max_output_tokens: Option<u64>,
}

struct ToolWait {
    model: String,
    calls: HashSet<(RequiredInput, String)>,
    submitted: bool,
    max_output_tokens: Option<u64>,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum RequiredInput {
    Function,
    McpApproval,
}

impl RequiredInput {
    fn from_result(item: &Value) -> Option<(Self, &str)> {
        match item["type"].as_str()? {
            "function_call_output" => Some((Self::Function, item["call_id"].as_str()?)),
            "mcp_approval_response" => {
                Some((Self::McpApproval, item["approval_request_id"].as_str()?))
            }
            _ => None,
        }
    }
}

impl Steering {
    pub(super) fn new() -> Self {
        let (requests, receiver) = mpsc::channel(1);
        Self {
            requests,
            receiver: Mutex::new(Some(receiver)),
            enabled: AtomicBool::new(false),
            claimed: AtomicBool::new(false),
            pending: AtomicBool::new(false),
            input: Mutex::new(None),
            tool_wait: Mutex::new(None),
            successor: Mutex::new(None),
        }
    }

    pub(super) fn submit(
        &self,
        parent: String,
        input: Value,
    ) -> Result<(), (&'static str, &'static str)> {
        if !self.enabled.load(Ordering::Relaxed) {
            return Err(("unsupported_event", "当前响应未启用实时转向"));
        }
        if input
            .as_array()
            .is_some_and(|messages| messages.iter().any(|message| !user_message(message, true)))
        {
            return Err(("invalid_input", "转向输入需要文本或有效的内联图片和 PDF"));
        }
        if self.claimed.swap(true, Ordering::Relaxed) {
            return Err(("too_many_pending_steers", "已有转向等待处理"));
        }
        self.requests
            .try_send(SteerRequest {
                parent,
                input,
                continuation: None,
            })
            .map_err(|error| {
                self.claimed.store(false, Ordering::Relaxed);
                match error {
                    mpsc::error::TrySendError::Full(_) => {
                        ("too_many_pending_steers", "已有转向等待处理")
                    }
                    mpsc::error::TrySendError::Closed(_) => {
                        ("response_not_found", "活动响应已结束")
                    }
                }
            })
    }

    pub(super) fn receive(&self) -> Option<mpsc::Receiver<SteerRequest>> {
        let receiver = self.receiver.lock().ok()?.take()?;
        self.enabled.store(true, Ordering::Relaxed);
        Some(receiver)
    }

    pub(super) fn finish(&self) {
        self.tool_wait.lock().expect("工具结果锁可用").take();
        self.pending.store(false, Ordering::Relaxed);
        self.claimed.store(false, Ordering::Relaxed);
    }

    pub(super) fn wait_for_tools(
        &self,
        event: &Value,
        model: &str,
        max_output_tokens: Option<u64>,
    ) -> bool {
        let Some(items) = event["required_input"].as_array() else {
            return false;
        };
        if event["reason"] != "waiting_for_required_input" {
            return false;
        }
        let Some(calls) = items
            .iter()
            .map(RequiredInput::from_result)
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        self.record_required_calls(calls, model, max_output_tokens, false)
    }

    pub(super) fn wait_from_parent(
        &self,
        response: &Value,
        model: &str,
        max_output_tokens: Option<u64>,
        tools: &Value,
    ) -> bool {
        let Some(output) = response["output"].as_array() else {
            return false;
        };
        let mut calls = Vec::new();
        for item in output {
            let (kind, id) = match item["type"].as_str() {
                Some("function_call") => (RequiredInput::Function, &item["call_id"]),
                Some("mcp_approval_request")
                    if item["server_label"].is_string()
                        && tools.as_array().is_some_and(|tools| {
                            tools.iter().any(|tool| {
                                tool["type"] == "mcp"
                                    && tool["server_label"] == item["server_label"]
                            })
                        }) =>
                {
                    (RequiredInput::McpApproval, &item["id"])
                }
                Some("mcp_approval_request") => return false,
                _ => continue,
            };
            let Some(id) = id.as_str() else { return false };
            calls.push((kind, id));
        }
        self.record_required_calls(calls, model, max_output_tokens, true)
    }

    fn record_required_calls<'a>(
        &self,
        items: Vec<(RequiredInput, &'a str)>,
        model: &str,
        max_output_tokens: Option<u64>,
        from_parent: bool,
    ) -> bool {
        let mut calls = HashSet::new();
        for (kind, id) in items {
            if !crate::gateway::valid_reported_identifier(id)
                || !calls.insert((kind, id.to_owned()))
                || calls.len() > 256
            {
                return false;
            }
        }
        if calls.is_empty() {
            return false;
        }
        let mut waiting = self.tool_wait.lock().expect("工具结果锁可用");
        if let Some(required) = waiting.as_ref() {
            return required.calls == calls;
        }
        if !from_parent
            && calls
                .iter()
                .any(|(kind, _)| *kind == RequiredInput::McpApproval)
        {
            return false;
        }
        *waiting = Some(ToolWait {
            model: model.to_owned(),
            calls,
            submitted: false,
            max_output_tokens,
        });
        true
    }

    pub(super) fn submit_tools(&self, turn: &super::Turn) -> Option<Result<(), &'static str>> {
        let mut waiting = self.tool_wait.lock().expect("工具结果锁可用");
        let required = waiting.as_mut()?;
        let parent = turn.previous.clone()?;
        if required.submitted {
            return Some(Err("response_in_progress"));
        }
        let validate = || {
            if turn.warmup
                || turn.body.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "model"
                            | "input"
                            | "store"
                            | "stream"
                            | "instructions"
                            | "max_output_tokens"
                    )
                })
                || turn
                    .body
                    .get("model")
                    .is_some_and(|model| model != required.model.as_str())
                || turn.body.get("store").is_some_and(|store| store != false)
            {
                return Err("unsupported_parameter");
            }
            let instructions = turn.body.get("instructions").cloned();
            if instructions
                .as_ref()
                .is_some_and(|value| !value.is_null() && !value.is_string())
            {
                return Err("unsupported_parameter");
            }
            let limit = match turn.body.get("max_output_tokens") {
                None | Some(Value::Null) => None,
                Some(value) => Some(
                    value
                        .as_u64()
                        .filter(|limit| {
                            *limit > 0
                                && required
                                    .max_output_tokens
                                    .is_none_or(|parent| *limit <= parent)
                        })
                        .ok_or("unsupported_parameter")?,
                ),
            };
            let input = turn
                .body
                .get("input")
                .and_then(Value::as_array)
                .ok_or("invalid_input")?;
            let mut submitted = HashSet::new();
            for item in input {
                if user_message(item, false) {
                    continue;
                }
                let (kind, id) = RequiredInput::from_result(item).ok_or("invalid_input")?;
                let valid = match kind {
                    RequiredInput::Function => {
                        item["output"].is_string()
                            && item.as_object().is_some_and(|fields| fields.len() == 3)
                    }
                    RequiredInput::McpApproval => {
                        item["approve"].is_boolean()
                            && item.as_object().is_some_and(|fields| {
                                fields.keys().all(|key| {
                                    matches!(
                                        key.as_str(),
                                        "type" | "approval_request_id" | "approve" | "reason"
                                    )
                                })
                            })
                            && item.get("reason").is_none_or(Value::is_string)
                    }
                };
                let result = (kind, id.to_owned());
                if !valid || !required.calls.contains(&result) || !submitted.insert(result) {
                    return Err("invalid_input");
                }
            }
            if submitted.len() != required.calls.len() {
                return Err("invalid_input");
            }
            self.requests
                .try_send(SteerRequest {
                    parent,
                    input: Value::Array(input.clone()),
                    continuation: Some(ToolSettings {
                        instructions,
                        max_output_tokens: limit,
                    }),
                })
                .map_err(|_| "response_not_found")
        };
        let result = validate();
        if result.is_ok() {
            required.submitted = true;
        }
        Some(result)
    }

    pub(super) fn save_tool_input(&self, input: Value) {
        *self.input.lock().expect("转向输入锁可用") = Some(input);
    }

    pub(super) fn begin(&self, input: Value) {
        *self.input.lock().expect("转向输入锁可用") = Some(input);
        self.pending.store(true, Ordering::Relaxed);
    }

    pub(super) fn take_input(&self) -> Option<Value> {
        self.input.lock().ok()?.take()
    }

    pub(super) fn pending(&self) -> bool {
        self.pending.load(Ordering::Relaxed)
    }

    pub(super) fn bind(&self, call: Call) {
        *self.successor.lock().expect("后继响应锁可用") = Some(call);
        self.finish();
    }

    pub(in crate::protocol) fn take_successor(&self) -> Option<Call> {
        self.successor.lock().ok()?.take()
    }
}

fn user_message(message: &Value, allow_media: bool) -> bool {
    message["role"] == "user"
        && message.get("type").is_none_or(|kind| kind == "message")
        && message.as_object().is_some_and(|fields| {
            fields
                .keys()
                .all(|field| matches!(field.as_str(), "type" | "role" | "content"))
        })
        && match &message["content"] {
            Value::String(_) => true,
            Value::Array(parts) => parts.iter().all(|part| {
                (part["type"] == "input_text"
                    && part["text"].is_string()
                    && part.as_object().is_some_and(|fields| fields.len() == 2))
                    || (allow_media && crate::compatibility::valid_responses_inline_media(part))
            }),
            _ => false,
        }
}

pub(in crate::protocol) struct SteeringAdmission {
    pub(in crate::protocol) gateway: Arc<Gateway>,
    pub(in crate::protocol) key: Arc<Key>,
    pub(in crate::protocol) name: String,
    pub(in crate::protocol) target: Target,
    pub(in crate::protocol) limiter: Option<Arc<openrust::cache::RateLimiter>>,
}

impl SteeringAdmission {
    pub(super) async fn register(&self, mut payload: Value) -> Result<Call, &'static str> {
        if let Some((limiter, limit)) = self.limiter.as_ref().zip(self.key.requests_per_minute) {
            match limiter.reserve(&self.key.limiter_key(), limit, 60).await {
                Ok(None) => {}
                Ok(Some(_)) => return Err("rate_limit_exceeded"),
                Err(_) => return Err("rate_limit_unavailable"),
            }
        }
        let endpoint = TextEndpoint::Responses;
        let charges =
            self.gateway
                .charge_plan(&self.key, &self.name, &self.target, endpoint, &payload);
        let budget = self
            .gateway
            .budget_reservations(
                &self.key,
                &self.target,
                endpoint,
                &mut payload,
                charges.as_ref(),
            )
            .map_err(|_| "budget_exceeded")?;
        let quota = self
            .key
            .output_reservation(endpoint, &self.target, &mut payload)
            .map_err(|_| "output_quota_exceeded")?;
        let id = Str::ulid().to_string();
        let mut calls = self
            .gateway
            .usage(
                &self.key,
                &self.name,
                &self.target,
                (endpoint, endpoint),
                CallIdentity {
                    request_id: &id,
                    invocation: None,
                },
                AttemptAdmission {
                    input_characters: None,
                    lease: None,
                    quota,
                    budget,
                    count: 1,
                    charges,
                    operation: self.target.provider.relay_operation(endpoint, &payload),
                    resource_id: None,
                    hide_chat_usage: false,
                },
            )
            .await
            .map_err(|error| match error {
                UsageAdmission::Limited(_) => "output_quota_exceeded",
                UsageAdmission::BudgetLimited(_) | UsageAdmission::AccountBudgetLimited(_) => {
                    "budget_exceeded"
                }
                UsageAdmission::Unavailable => "usage_unavailable",
            })?;
        let mut call = calls.pop().expect("已登记后继响应");
        if !call.begin_dispatch().await {
            call.outcome("usage_storage_error");
            call.settle().await;
            return Err("usage_unavailable");
        }
        call.status(StatusCode::OK);
        Ok(call)
    }
}
