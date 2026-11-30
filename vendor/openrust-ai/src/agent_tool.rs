use std::{any::type_name, borrow::Cow, sync::LazyLock};

use futures_util::StreamExt;
use openrust::{
    http::HttpFuture,
    json_schema::{JsonSchemaTypeFactory, types::ObjectType},
};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::{
    Agent, AiError, AiResult, Approval, HasStructuredOutput, StreamableAgentResponse, Tool, ToolRequest,
    localization,
    streaming::{ChildAgentActivity, StreamEventData, StreamResponse},
};

tokio::task_local! {
    pub(crate) static CHILD_EVENTS: mpsc::Sender<StreamEventData>;
}

/// 为子 Agent 声明工具名称和用途。
pub trait CanActAsTool: Agent + Sized {
    fn name(&self) -> &str;

    fn description(&self) -> &str;

    fn into_tool(self) -> AgentTool<Self> {
        let name = self.name().to_owned();
        let description = self.description().to_owned();
        AgentTool {
            agent: self,
            name,
            description: ToolDescription::Custom(description),
            prompt: prompt_text::<Self>,
            stream: stream_text::<Self>,
            structured: false,
            approval: None,
        }
    }
}

type PromptAgent<A> = for<'a> fn(&'a A, &'a str) -> HttpFuture<'a, AiResult<String>>;
type StreamAgent<A> =
    for<'a> fn(&'a A, &'a str) -> HttpFuture<'a, AiResult<StreamableAgentResponse>>;

static TOOL_MESSAGES: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../lang/zh-Hans/tools.json"))
        .expect("内置 AI 工具词条必须为有效 JSON")
});

fn default_message(key: &str) -> &'static str {
    TOOL_MESSAGES["agent"][key]
        .as_str()
        .expect("内置子 Agent 工具词条必须为字符串")
}

enum ToolDescription {
    Default(String),
    Custom(String),
}

/// 将显式委托的任务交给独立 Agent，工具结果为子 Agent 的回答。
pub struct AgentTool<A> {
    agent: A,
    name: String,
    description: ToolDescription,
    prompt: PromptAgent<A>,
    stream: StreamAgent<A>,
    structured: bool,
    approval: Option<Approval>,
}

impl<A: Agent> AgentTool<A> {
    pub fn new(agent: A) -> Self {
        let kind = type_name::<A>().split('<').next().unwrap_or_default();
        let name = kind.rsplit("::").next().unwrap_or("agent").to_owned();
        let fallback = default_message("description").replace(":agent", &name);
        let description = agent_description(&name, &fallback);
        Self {
            agent,
            name,
            description: ToolDescription::Default(description),
            prompt: prompt_text::<A>,
            stream: stream_text::<A>,
            structured: false,
            approval: None,
        }
    }

    pub fn agent(&self) -> &A {
        &self.agent
    }

    pub fn require_approval(mut self, reason: Option<String>) -> Self {
        self.approval = Some(Approval::new(reason));
        self
    }

    pub fn without_approval(mut self) -> Self {
        self.approval = None;
        self
    }
}

impl<A: HasStructuredOutput> AgentTool<A> {
    pub fn with_structured_output(mut self) -> Self {
        self.prompt = prompt_structured::<A>;
        self.stream = stream_structured::<A>;
        self.structured = true;
        self
    }
}

impl<A: Agent> Tool for AgentTool<A> {
    fn should_request_approval(&self, _: &ToolRequest<'_>) -> Option<Approval> {
        self.approval.clone()
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        match &self.description {
            ToolDescription::Default(text) | ToolDescription::Custom(text) => text,
        }
    }

    fn localized_description(&self) -> Cow<'_, str> {
        match &self.description {
            ToolDescription::Default(fallback) => {
                Cow::Owned(agent_description(&self.name, fallback))
            }
            ToolDescription::Custom(text) => Cow::Borrowed(text),
        }
    }

    fn schema(&self, schema: JsonSchemaTypeFactory) -> ObjectType {
        schema.object([(
            "task",
            schema
                .string()
                .description(localization::text(
                    "ai::tools.agent.task",
                    &Default::default(),
                    default_message("task"),
                ))
                .required(true)
                .into(),
        )])
    }

    fn handle<'a>(&'a self, request: ToolRequest<'a>) -> HttpFuture<'a, AiResult<String>> {
        Box::pin(async move {
            let task = request
                .get("task")
                .and_then(Value::as_str)
                .filter(|task| !task.trim().is_empty())
                .ok_or(AiError::InvalidToolArguments)?;
            let Ok(sender) = CHILD_EVENTS.try_with(Clone::clone) else {
                return crate::request_context::in_child(
                    request.tool_invocation_id(),
                    (self.prompt)(&self.agent, task),
                )
                .await;
            };
            let id = request.tool_call_id();
            let result = crate::request_context::in_child(
                request.tool_invocation_id(),
                self.consume_child(task, id, &sender),
            )
            .await;
            send_activity(
                &sender,
                id,
                if result.is_ok() {
                    ChildAgentActivity::Finished
                } else {
                    ChildAgentActivity::Failed
                },
            )
            .await?;
            result
        })
    }
}

impl<A: Agent> AgentTool<A> {
    async fn consume_child(
        &self,
        task: &str,
        id: &str,
        sender: &mpsc::Sender<StreamEventData>,
    ) -> AiResult<String> {
        let stream = (self.stream)(&self.agent, task).await?;
        let metadata = stream.step_metadata();
        let mut collector = StreamResponse::with_metadata(metadata.as_ref());
        let mut events = stream.into_stream();
        let mut complete = false;
        while let Some(event) = events.next().await {
            let event = event?;
            complete = matches!(event.data, StreamEventData::StreamEnd { .. });
            collector.record(&event.data);
            send_activity(
                sender,
                id,
                ChildAgentActivity::Event {
                    event: Box::new(event),
                },
            )
            .await?;
        }
        if !complete {
            return Err(AiError::InvalidResponse);
        }
        let response = collector.finish(metadata.as_ref());
        if self.structured {
            crate::StructuredAgentResponse::parse_with_history(response)
                .map(|response| response.response.text)
                .map_err(|_| AiError::InvalidStructuredResponse)
        } else {
            Ok(response.text)
        }
    }
}

async fn send_activity(
    sender: &mpsc::Sender<StreamEventData>,
    id: &str,
    activity: ChildAgentActivity,
) -> AiResult<()> {
    sender
        .send(StreamEventData::ChildAgent {
            tool_call_id: id.into(),
            activity,
        })
        .await
        .map_err(|_| AiError::Unavailable)
}

fn stream_text<'a, A: Agent>(
    agent: &'a A,
    task: &'a str,
) -> HttpFuture<'a, AiResult<StreamableAgentResponse>> {
    agent.stream(task)
}

fn stream_structured<'a, A: HasStructuredOutput>(
    agent: &'a A,
    task: &'a str,
) -> HttpFuture<'a, AiResult<StreamableAgentResponse>> {
    agent.stream_structured(task, Default::default())
}

fn agent_description(name: &str, fallback: &str) -> String {
    localization::text(
        "ai::tools.agent.description",
        &[("agent".into(), name.to_owned())].into(),
        fallback,
    )
}

fn prompt_text<'a, A: Agent>(agent: &'a A, task: &'a str) -> HttpFuture<'a, AiResult<String>> {
    Box::pin(async move { Ok(agent.prompt(task).await?.text) })
}

fn prompt_structured<'a, A: HasStructuredOutput>(
    agent: &'a A,
    task: &'a str,
) -> HttpFuture<'a, AiResult<String>> {
    Box::pin(async move { Ok(agent.prompt_structured(task).await?.response.text) })
}
