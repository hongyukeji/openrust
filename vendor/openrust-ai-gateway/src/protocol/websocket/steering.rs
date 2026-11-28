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
    successor: Mutex<Option<Call>>,
}

pub(super) struct SteerRequest {
    pub(super) parent: String,
    pub(super) input: Value,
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
        if input.as_array().is_some_and(|messages| {
            messages.iter().any(|message| {
                message["content"].as_array().is_some_and(|parts| {
                    parts
                        .iter()
                        .any(|part| part["type"] != "input_text" || !part["text"].is_string())
                })
            })
        }) {
            return Err(("invalid_input", "当前转向支持文本输入"));
        }
        if self.claimed.swap(true, Ordering::Relaxed) {
            return Err(("too_many_pending_steers", "已有转向等待处理"));
        }
        self.requests
            .try_send(SteerRequest { parent, input })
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
        self.pending.store(false, Ordering::Relaxed);
        self.claimed.store(false, Ordering::Relaxed);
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
