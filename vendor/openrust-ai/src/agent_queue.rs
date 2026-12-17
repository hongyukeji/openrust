use std::{
    any::Any,
    collections::HashMap,
    marker::PhantomData,
    sync::{Arc, RwLock},
};

use openrust::{
    broadcasting::BroadcastChannel,
    contracts::queue::JobHandler,
    queue::{
        Delay, DispatchOptions, DispatchResult, JobContext, JobOptions, Payload, QueueError,
        QueueFuture, QueueManager, QueueResult,
    },
    support::facades::Queue,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    Agent, AgentResponse, Ai, AiError, AnonymousAgent, PromptOptions, RecordedQueuedPrompt,
    agent_broadcast::QueuedBroadcast, attachment_storage, messages::PromptAttachmentArchive,
};

pub type AgentQueueThen<A> =
    for<'a> fn(&'a A, &'a AgentResponse) -> QueueFuture<'a, QueueResult<()>>;
pub type AgentQueueCatch<A> = for<'a> fn(&'a A, &'a QueueError) -> QueueFuture<'a, QueueResult<()>>;

#[derive(Default)]
pub(crate) struct AnonymousQueueCallbacks {
    then: RwLock<HashMap<String, AgentQueueThen<AnonymousAgent>>>,
    catch: RwLock<HashMap<String, AgentQueueCatch<AnonymousAgent>>>,
}

impl AnonymousAgent {
    /// 在派发应用和 Worker 中为成功回调注册同一名称。
    pub fn register_queue_then(
        name: impl Into<String>,
        callback: AgentQueueThen<Self>,
    ) -> QueueResult<()> {
        let ai = Ai::manager().map_err(QueueError::execution)?;
        crate::media_queue::insert_callback(
            &ai.anonymous_queue_callbacks().then,
            name.into(),
            callback,
        )
    }

    /// 在派发应用和 Worker 中为终态失败回调注册同一名称。
    pub fn register_queue_catch(
        name: impl Into<String>,
        callback: AgentQueueCatch<Self>,
    ) -> QueueResult<()> {
        let ai = Ai::manager().map_err(QueueError::execution)?;
        crate::media_queue::insert_callback(
            &ai.anonymous_queue_callbacks().catch,
            name.into(),
            callback,
        )
    }
}

impl QueueableAgent for AnonymousAgent {
    const QUEUE_JOB: &'static str = "ai.agent.invoke";

    fn queued_then(name: &str) -> Option<AgentQueueThen<Self>> {
        Ai::manager()
            .ok()?
            .anonymous_queue_callbacks()
            .then
            .read()
            .unwrap()
            .get(name)
            .copied()
    }

    fn queued_catch(name: &str) -> Option<AgentQueueCatch<Self>> {
        Ai::manager()
            .ok()?
            .anonymous_queue_callbacks()
            .catch
            .read()
            .unwrap()
            .get(name)
            .copied()
    }
}

/// 可由独立 Worker 恢复的 Agent。任务名在应用与 Worker 之间保持稳定。
pub trait QueueableAgent: Agent + Serialize + DeserializeOwned + Sized {
    const QUEUE_JOB: &'static str;

    fn register_queue(queue: &QueueManager) -> QueueResult<()> {
        queue.register(Self::QUEUE_JOB, Arc::new(InvokeAgent::<Self>(PhantomData)))
    }

    fn queued_then(_name: &str) -> Option<AgentQueueThen<Self>> {
        None
    }

    fn queued_catch(_name: &str) -> Option<AgentQueueCatch<Self>> {
        None
    }
}

#[derive(Serialize, Deserialize)]
struct Invocation<A> {
    agent: A,
    text: String,
    provider: Option<String>,
    model: Option<String>,
    timeout: Option<std::time::Duration>,
    then: Vec<String>,
    catch: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    broadcast: Option<QueuedBroadcast>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    output: Option<QueuedOutput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attachments: Option<QueuedAttachments>,
}

#[derive(Serialize, Deserialize)]
struct QueuedAttachments {
    record: String,
    archive: PromptAttachmentArchive,
}

struct QueueAgent<'a, A>(&'a A);

impl<A: QueueableAgent> Serialize for QueueAgent<'_, A> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match (self.0 as &dyn Any).downcast_ref::<AnonymousAgent>() {
            Some(agent) => agent.serialize_queued_state(serializer),
            None => self.0.serialize(serializer),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct QueuedOutput {
    schema: serde_json::Value,
    strict: bool,
}

impl<A> Invocation<A> {
    fn prompt_options(&self) -> PromptOptions<'_> {
        PromptOptions {
            provider: self.provider.as_deref(),
            model: self.model.as_deref(),
            timeout: self.timeout,
        }
    }
}

/// 调用 `dispatch` 前可设置队列、重试与已注册的完成回调。
pub struct QueuedAgentResponse<'a, A> {
    invocation: Invocation<QueueAgent<'a, A>>,
    dispatch: DispatchOptions,
    job: JobOptions,
}

impl<'a, A: QueueableAgent> QueuedAgentResponse<'a, A> {
    pub(crate) fn new(agent: &'a A, prompt: impl Into<String>, options: PromptOptions<'_>) -> Self {
        Self {
            invocation: Invocation {
                agent: QueueAgent(agent),
                text: prompt.into(),
                provider: options.provider.map(str::to_owned),
                model: options.model.map(str::to_owned),
                timeout: options.timeout,
                then: Vec::new(),
                catch: Vec::new(),
                broadcast: None,
                output: None,
                attachments: None,
            },
            dispatch: DispatchOptions::default(),
            job: JobOptions::default(),
        }
    }

    pub(crate) fn structured(mut self, schema: serde_json::Value, strict: bool) -> Self {
        self.invocation.output = Some(QueuedOutput { schema, strict });
        self
    }

    pub(crate) fn broadcasting(mut self, channels: Vec<BroadcastChannel>) -> Self {
        self.invocation.broadcast = Some(QueuedBroadcast::new(channels));
        self.job.max_tries = Some(1);
        self
    }

    /// 可在派发前将订阅者与此 Agent 流调用关联。
    pub fn invocation_id(&self) -> Option<&str> {
        self.invocation
            .broadcast
            .as_ref()
            .map(QueuedBroadcast::invocation_id)
    }

    pub fn on_connection(mut self, name: impl Into<String>) -> Self {
        self.dispatch.connection = Some(name.into());
        self
    }

    pub fn on_queue(mut self, name: impl Into<String>) -> Self {
        self.dispatch.queue = Some(name.into());
        self
    }

    pub fn delay(mut self, delay: impl Into<Delay>) -> Self {
        self.dispatch.delay = Some(delay.into());
        self
    }

    pub fn with_job_options(mut self, options: JobOptions) -> Self {
        self.job = options;
        self
    }

    pub fn then(mut self, name: impl Into<String>) -> Self {
        self.invocation.then.push(name.into());
        self
    }

    pub fn catch(mut self, name: impl Into<String>) -> Self {
        self.invocation.catch.push(name.into());
        self
    }

    pub async fn dispatch(self) -> QueueResult<DispatchResult> {
        if self.invocation.text.trim().is_empty() {
            return Err(QueueError::execution(AiError::InvalidPrompt));
        }
        if let Some(broadcast) = &self.invocation.broadcast {
            broadcast.validate().map_err(QueueError::execution)?;
        }
        validate_callbacks::<A>(&self.invocation.then, &self.invocation.catch)?;
        let agent = self.invocation.agent.0;
        let mut data =
            serde_json::to_value(&self.invocation).map_err(|_| QueueError::InvalidPayload)?;
        if let Some(agent) = (agent as &dyn Any).downcast_ref::<AnonymousAgent>() {
            let record = openrust::support::Str::ulid().to_string();
            if let Some(archive) = PromptAttachmentArchive::store_parts(
                attachment_storage::DEFAULT_DISK,
                &record,
                agent.attachments(),
                agent.messages(),
            )
            .await
            .map_err(QueueError::execution)?
            {
                data["attachments"] = serde_json::to_value(QueuedAttachments { record, archive })
                    .map_err(|_| QueueError::InvalidPayload)?;
            }
        }
        let payload = Payload::new(A::QUEUE_JOB, &data)?.with_options(self.job);
        if let Ok(manager) = Ai::manager()
            && let Some(fake) = manager.text_fake::<A>()
        {
            fake.record_queued(RecordedQueuedPrompt {
                text: self.invocation.text.clone(),
                provider: self.invocation.provider.clone(),
                model: self.invocation.model.clone(),
                timeout: self.invocation.timeout,
                attachments: agent.attachments().to_vec(),
                broadcast: self.invocation.broadcast.is_some(),
            });
        }
        Box::pin(Queue::dispatch(payload, self.dispatch, None)).await
    }
}

fn validate_callbacks<A: QueueableAgent>(then: &[String], catch: &[String]) -> QueueResult<()> {
    if then.iter().any(|name| A::queued_then(name).is_none())
        || catch.iter().any(|name| A::queued_catch(name).is_none())
    {
        return Err(QueueError::InvalidConfiguration);
    }
    Ok(())
}

struct InvokeAgent<A>(PhantomData<A>);

impl<A: QueueableAgent> JobHandler for InvokeAgent<A> {
    fn queue_subject_type(&self) -> &'static str {
        std::any::type_name::<A>()
    }

    fn handle<'a>(
        &'a self,
        _: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let mut work: Invocation<A> = serde_json::from_value(payload.data().clone())
                .map_err(|_| QueueError::InvalidPayload)?;
            validate_callbacks::<A>(&work.then, &work.catch)?;
            if let Some(attachments) = &work.attachments {
                let agent = (&mut work.agent as &mut dyn Any)
                    .downcast_mut::<AnonymousAgent>()
                    .ok_or(QueueError::InvalidPayload)?;
                agent
                    .restore_queued_attachments(&attachments.record, &attachments.archive)
                    .await
                    .map_err(QueueError::execution)?;
            }
            let response = match (&work.broadcast, &work.output) {
                (Some(broadcast), None) => {
                    broadcast
                        .run(&work.agent, &work.text, work.prompt_options())
                        .await
                }
                (None, Some(output)) => {
                    async {
                        let outcome = Ai::manager()?
                            .prompt_with_schema(
                                &work.agent,
                                &work.text,
                                work.prompt_options(),
                                Some(crate::StructuredOutput {
                                    schema: &output.schema,
                                    strict: output.strict,
                                }),
                            )
                            .await?;
                        Ok(crate::StructuredAgentResponse::parse(outcome)?.response)
                    }
                    .await
                }
                (None, None) => {
                    work.agent
                        .prompt_with(&work.text, work.prompt_options())
                        .await
                }
                (Some(_), Some(_)) => return Err(QueueError::InvalidPayload),
            }
            .map_err(QueueError::execution)?;
            for name in &work.then {
                let then = A::queued_then(name).ok_or(QueueError::InvalidConfiguration)?;
                then(&work.agent, &response).await?;
            }
            Ok(())
        })
    }

    fn failed<'a>(
        &'a self,
        _: &'a mut JobContext<'_>,
        payload: &'a Payload,
        error: &'a QueueError,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let work: Invocation<A> = serde_json::from_value(payload.data().clone())
                .map_err(|_| QueueError::InvalidPayload)?;
            if let Some(broadcast) = &work.broadcast {
                broadcast.failed().await;
            }
            // 终态即便其他回调失败，也执行其余已明确注册的失败回调。
            let mut failure = None;
            for name in &work.catch {
                let result = match A::queued_catch(name) {
                    Some(catch) => catch(&work.agent, error).await,
                    None => Err(QueueError::InvalidConfiguration),
                };
                if let Err(error) = result {
                    failure.get_or_insert(error);
                }
            }
            failure.map_or(Ok(()), Err)
        })
    }
}
