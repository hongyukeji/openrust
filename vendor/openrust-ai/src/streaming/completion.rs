use std::{
    collections::BTreeMap,
    fmt,
    sync::{Arc, Mutex},
};

use futures_util::StreamExt;
use openrust::{
    foundation::Application,
    support::facades::{App, Facade, Lang},
};

use crate::{
    AgentResponse, AiError, FinishReason, PendingToolApprovals, Step, Usage, events::StreamAttempt,
    provider_replay::ProviderReplay,
};

use super::{AgentEventStream, StreamEvent, StreamEventData, UrlCitation};

/// 消费完整流后得到的响应与原始事件。等待审批的流包含其审批批次。
#[derive(Clone, Debug)]
pub struct StreamedAgentResponse {
    pub invocation_id: String,
    pub response: AgentResponse,
    pub events: Vec<StreamEvent>,
    pub conversation_id: Option<String>,
    pub pending_approvals: Option<PendingToolApprovals>,
}

impl fmt::Display for StreamedAgentResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.response, formatter)
    }
}

impl StreamedAgentResponse {
    /// 在已聚合的响应上立即执行回调，并返回同一响应。
    pub fn then(self, callback: impl FnOnce(&Self)) -> Self {
        callback(&self);
        self
    }

    /// 判断终态是否包含需要审批的工具调用。
    pub fn has_pending_approvals(&self) -> bool {
        self.pending_approvals
            .as_ref()
            .is_some_and(|batch| !batch.approvals.is_empty())
    }

    pub fn citations(&self) -> impl Iterator<Item = &UrlCitation> {
        self.events.iter().filter_map(|event| match &event.data {
            StreamEventData::Citation { citation, .. } => Some(citation),
            _ => None,
        })
    }

    pub fn reasoning(&self) -> String {
        collect_reasoning(&self.events)
    }

    pub(super) fn from_events(
        events: Vec<StreamEvent>,
        conversation_id: Option<String>,
        metadata: Option<&StreamMetadata>,
    ) -> Option<Self> {
        let invocation_id = events.first()?.invocation_id.clone();
        let (conversation_id, pending_approvals) = match &events.last()?.data {
            StreamEventData::StreamEnd { .. } => (conversation_id, None),
            StreamEventData::ToolApprovalRequest {
                conversation_id,
                approval_id,
                approvals,
            } => (
                Some(conversation_id.clone()),
                Some(PendingToolApprovals {
                    id: approval_id.clone(),
                    approvals: approvals.clone(),
                }),
            ),
            _ => return None,
        };
        let mut collector = StreamResponse::with_metadata(metadata);
        for event in &events {
            collector.record(&event.data);
        }
        let response = collector.finish(metadata);
        Some(Self {
            invocation_id,
            response,
            events,
            conversation_id,
            pending_approvals,
        })
    }
}

/// 供完成回调读取上游终帧的元数据，流的对外事件仍按原协议交付。
#[derive(Clone, Default)]
pub(crate) struct StreamMetadata(Arc<Mutex<ObservedSteps>>, Option<Arc<AgentResponse>>);

#[derive(Default)]
struct ObservedSteps {
    steps: Vec<StepMetadata>,
    stopped: bool,
}

struct StepMetadata {
    model: Option<String>,
    usage: Usage,
    finish_reason: FinishReason,
    provider_replay: Option<ProviderReplay>,
}

impl StreamMetadata {
    pub(crate) fn with_resume(prefix: AgentResponse) -> Self {
        Self(Arc::default(), Some(Arc::new(prefix)))
    }

    pub(crate) fn resumed(&self) -> Option<&AgentResponse> {
        self.1.as_deref()
    }

    pub(crate) fn record(
        &self,
        model: Option<String>,
        usage: Usage,
        finish_reason: FinishReason,
        provider_replay: Option<ProviderReplay>,
    ) {
        self.0
            .lock()
            .expect("模型步骤元数据锁中毒")
            .steps
            .push(StepMetadata {
                model,
                usage,
                finish_reason,
                provider_replay,
            });
    }

    pub(crate) fn mark_stopped(&self) {
        self.0.lock().expect("模型步骤元数据锁中毒").stopped = true;
    }

    pub(crate) fn stopped(&self) -> bool {
        self.0.lock().expect("模型步骤元数据锁中毒").stopped
    }

    fn discard_stop_placeholder(&self, steps: &mut Vec<Step>) {
        let observed = self.0.lock().expect("模型步骤元数据锁中毒");
        if observed.stopped {
            steps.truncate(observed.steps.len());
        }
    }

    pub(super) fn apply(&self, steps: &mut [Step]) {
        let observed = self.0.lock().expect("模型步骤元数据锁中毒");
        for (step, meta) in steps.iter_mut().zip(&observed.steps) {
            if let Some(model) = &meta.model
                && !model.trim().is_empty()
            {
                step.model.clone_from(model);
            }
            step.usage.clone_from(&meta.usage);
            step.provider_replay.clone_from(&meta.provider_replay);
            if meta.finish_reason != FinishReason::Unknown {
                step.finish_reason = meta.finish_reason;
            }
        }
    }
}

pub(crate) struct StreamResponse {
    response: AgentResponse,
    current: Option<StreamStep>,
    usage: Option<Usage>,
    texts: Vec<String>,
    reasoning: ReasoningBlocks,
    step_has_tool_result: bool,
    resumed_results: usize,
}

impl Default for StreamResponse {
    fn default() -> Self {
        Self {
            response: AgentResponse::new("", Usage::default(), "", ""),
            current: None,
            usage: None,
            texts: Vec::new(),
            reasoning: ReasoningBlocks::default(),
            step_has_tool_result: false,
            resumed_results: 0,
        }
    }
}

impl StreamResponse {
    pub(crate) fn with_metadata(metadata: Option<&StreamMetadata>) -> Self {
        Self {
            resumed_results: metadata
                .and_then(StreamMetadata::resumed)
                .and_then(|prefix| prefix.steps.last())
                .map_or(0, |step| step.tool_results.len()),
            ..Self::default()
        }
    }

    pub(crate) fn record(&mut self, data: &StreamEventData) {
        if self.resumed_results > 0 && matches!(data, StreamEventData::ToolResult { .. }) {
            // 对外先发送已审批的结果，汇总时它们仍属于恢复前的原步骤。
            self.resumed_results -= 1;
            return;
        }
        match data {
            StreamEventData::StreamStart { provider, model } => {
                self.response.provider.clone_from(provider);
                self.response.model.clone_from(model);
                self.current = Some(StreamStep::default());
                if self.step_has_tool_result {
                    self.texts.push(std::mem::take(&mut self.response.text));
                    self.step_has_tool_result = false;
                }
            }
            StreamEventData::TextDelta { delta, .. } => self.response.text.push_str(delta),
            StreamEventData::Citation { citation, .. } => {
                self.response.citations.push(citation.clone());
            }
            StreamEventData::ToolCall { call } => self.response.tool_calls.push(call.clone()),
            StreamEventData::ToolResult { result } => {
                self.response.tool_results.push(result.clone());
                self.step_has_tool_result = true;
            }
            StreamEventData::StreamEnd { usage, .. } => {
                self.usage = Some(match self.usage.as_ref() {
                    Some(previous) => usage.clone().combine(previous),
                    None => usage.clone(),
                });
            }
            _ => self.reasoning.record(data),
        }
        if let Some(step) = self.current.as_mut()
            && step.record(data)
            && let Some(step) = self.current.take()
        {
            self.response.steps.push(step.finish());
        }
    }

    pub(crate) fn failed_turn(self, metadata: Option<&StreamMetadata>) -> Option<AgentResponse> {
        if metadata.and_then(StreamMetadata::resumed).is_none()
            && !self
                .response
                .steps
                .iter()
                .any(|step| !step.tool_results.is_empty())
        {
            return None;
        }
        self.finish(metadata).into_completed_steps()
    }

    pub(crate) fn finish(mut self, metadata: Option<&StreamMetadata>) -> AgentResponse {
        let response = &mut self.response;
        self.texts.push(std::mem::take(&mut response.text));
        self.texts.retain(|text| !text.trim().is_empty());
        response.text = self.texts.join("\n\n");
        response.reasoning = self.reasoning.finish();
        response.usage = self.usage.unwrap_or_default();
        if let Some(metadata) = metadata {
            metadata.discard_stop_placeholder(&mut response.steps);
            metadata.apply(&mut response.steps);
            if let Some(prefix) = metadata.resumed() {
                if response.steps.is_empty() {
                    return prefix.clone();
                }
                response.steps.splice(..0, prefix.steps.iter().cloned());
                response
                    .tool_calls
                    .splice(..0, prefix.tool_calls.iter().cloned());
                response
                    .tool_results
                    .splice(..0, prefix.tool_results.iter().cloned());
            }
            if let Some((first, remaining)) = response.steps.split_first() {
                response
                    .model
                    .clone_from(&remaining.last().unwrap_or(first).model);
                response.usage = remaining.iter().fold(first.usage.clone(), |total, step| {
                    step.usage.clone().combine(&total)
                });
            }
        }
        self.response
    }
}

#[derive(Default)]
pub(super) struct StreamStep {
    step: Step,
    reasoning: ReasoningBlocks,
}

impl StreamStep {
    pub(super) fn record(&mut self, data: &StreamEventData) -> bool {
        match data {
            StreamEventData::StreamStart { provider, model } => {
                self.step.provider.clone_from(provider);
                self.step.model.clone_from(model);
            }
            StreamEventData::TextDelta { delta, .. } => self.step.text.push_str(delta),
            StreamEventData::Citation { citation, .. } => {
                self.step.citations.push(citation.clone())
            }
            StreamEventData::ToolCall { call } => self.step.tool_calls.push(call.clone()),
            StreamEventData::ToolResult { result } => self.step.tool_results.push(result.clone()),
            StreamEventData::ProviderToolResult { result } => {
                self.step.provider_tool_results.push(result.clone());
            }
            StreamEventData::StreamEnd { reason, usage } => {
                self.step.usage.clone_from(usage);
                self.step.finish_reason = FinishReason::from_wire(Some(reason));
                return true;
            }
            StreamEventData::ToolApprovalRequest { .. } => {
                self.step.finish_reason = FinishReason::ToolCalls;
                return true;
            }
            _ => self.reasoning.record(data),
        }
        false
    }

    pub(super) fn finish(mut self) -> Step {
        self.step.reasoning = self.reasoning.finish();
        self.step
    }
}

fn collect_reasoning(events: &[StreamEvent]) -> String {
    let mut reasoning = ReasoningBlocks::default();
    for event in events {
        reasoning.record(&event.data);
    }
    reasoning.finish()
}

#[derive(Default)]
struct ReasoningBlocks {
    indices: BTreeMap<String, usize>,
    blocks: Vec<String>,
}

impl ReasoningBlocks {
    fn record(&mut self, data: &StreamEventData) {
        if let StreamEventData::ReasoningDelta {
            reasoning_id,
            delta,
        } = data
        {
            let index = match self.indices.get(reasoning_id) {
                Some(index) => *index,
                None => {
                    let index = self.blocks.len();
                    self.blocks.push(String::new());
                    self.indices.insert(reasoning_id.clone(), index);
                    index
                }
            };
            self.blocks[index].push_str(delta);
        }
    }

    fn finish(mut self) -> String {
        self.blocks.retain(|block| !block.trim().is_empty());
        self.blocks.join("\n\n")
    }
}

type Callback = Box<dyn FnOnce(&StreamedAgentResponse) + Send>;

#[derive(Default)]
pub(super) struct CompletionCallbacks {
    app: Option<Arc<Application>>,
    callbacks: Vec<(Option<String>, Callback)>,
    completed: Option<StreamAttempt>,
    failed: Option<StreamAttempt>,
}

impl CompletionCallbacks {
    pub(super) fn push(&mut self, callback: impl FnOnce(&StreamedAgentResponse) + Send + 'static) {
        if self.app.is_none() {
            self.app = App::get_facade_root().ok();
        }
        self.callbacks
            .push((Lang::get_locale().ok(), Box::new(callback)));
    }

    pub(super) fn observe(
        &mut self,
        attempt: StreamAttempt,
        app: Arc<Application>,
        completed: bool,
        failed: bool,
    ) {
        self.app = Some(app);
        self.completed = completed.then(|| attempt.clone());
        self.failed = failed.then_some(attempt);
    }

    fn retains_events(&self) -> bool {
        !self.callbacks.is_empty() || self.completed.is_some()
    }

    pub(super) fn is_empty(&self) -> bool {
        !self.retains_events() && self.failed.is_none()
    }

    pub(super) async fn notify(
        self,
        events: Vec<StreamEvent>,
        conversation_id: Option<String>,
        metadata: Option<&StreamMetadata>,
    ) {
        if !self.retains_events() {
            return;
        }
        let Some(response) = StreamedAgentResponse::from_events(events, conversation_id, metadata)
        else {
            return;
        };
        let notify = async move {
            let response = Arc::new(response);
            if let Some(attempt) = self.completed {
                attempt.complete(response.clone()).await;
            }
            for (locale, callback) in self.callbacks {
                let mut callback = Some(callback);
                if let Some(locale) = locale {
                    let _ = Lang::with_locale(&locale, async {
                        if let Some(callback) = callback.take() {
                            callback(&response);
                        }
                    })
                    .await;
                }
                if let Some(callback) = callback {
                    callback(&response);
                }
            }
        };
        if let Some(app) = self.app {
            app.scope(notify).await;
        } else {
            notify.await;
        }
    }

    pub(super) async fn fail(self, error: &AiError) {
        if let (Some(attempt), Some(app)) = (self.failed, self.app) {
            app.scope(attempt.fail(error)).await;
        }
    }

    pub(super) fn stream(
        self,
        mut source: AgentEventStream,
        conversation_id: Option<String>,
        metadata: Option<StreamMetadata>,
    ) -> AgentEventStream {
        Box::pin(async_stream::stream! {
            let mut completion = Some(self);
            let mut events = Vec::new();
            while let Some(result) = source.next().await {
                match &result {
                    Ok(event) if completion.as_ref().is_some_and(Self::retains_events) => {
                        events.push(event.clone());
                        // UI 适配器将审批请求当成终帧，发送后结束正文。
                        if matches!(event.data, StreamEventData::ToolApprovalRequest { .. })
                            && let Some(callbacks) = completion.take()
                        {
                            callbacks.notify(std::mem::take(&mut events), conversation_id.clone(), metadata.as_ref()).await;
                        }
                    },
                    Err(error) => {
                        if let Some(callbacks) = completion.take() {
                            events.clear();
                            callbacks.fail(error).await;
                        }
                    },
                    _ => {}
                }
                yield result;
            }
            if let Some(callbacks) = completion {
                callbacks.notify(events, conversation_id, metadata.as_ref()).await;
            }
        })
    }
}
