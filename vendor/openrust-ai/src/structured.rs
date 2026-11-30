use std::{fmt, ops::Deref, sync::Arc};

use openrust::{
    http::HttpFuture,
    json_schema::{JsonSchemaTypeFactory, Type, types::ObjectType},
};
use serde::{Serialize, Serializer, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    Agent, AgentMiddleware, AgentResponse, Ai, AiError, AiResult, AnonymousAgent, Message,
    PromptOptions, ProviderOptions, QueueableAgent, QueuedAgentResponse, StreamableAgentResponse,
    TextGenerationOptions, TextModelTier, Tool, ToolChoice,
};

#[derive(Clone, Copy)]
pub struct StructuredOutput<'a> {
    pub schema: &'a Value,
    pub strict: bool,
}

impl StructuredOutput<'_> {
    pub(crate) fn object_schema(&self) -> Value {
        let mut schema = self.schema.clone();
        close_objects(&mut schema);
        schema
    }
}

fn close_objects(schema: &mut Value) {
    let Some(schema) = schema.as_object_mut() else {
        return;
    };
    let object_type = schema.get("type").is_some_and(|kind| {
        kind == "object"
            || kind
                .as_array()
                .is_some_and(|types| types.iter().any(|kind| kind == "object"))
    });
    if object_type {
        schema.insert("additionalProperties".into(), Value::Bool(false));
        if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
            for property in properties.values_mut() {
                close_objects(property);
            }
        }
    }
    if let Some(items) = schema.get_mut("items") {
        close_objects(items);
    }
    if let Some(branches) = schema.get_mut("anyOf").and_then(Value::as_array_mut) {
        for branch in branches {
            close_objects(branch);
        }
    }
}

/// 声明模型应返回的 JSON 对象结构。
pub trait HasStructuredOutput: Agent {
    fn schema(&self, schema: JsonSchemaTypeFactory) -> ObjectType;

    fn strict_schema(&self) -> bool {
        false
    }

    fn queue_structured(&self, prompt: impl Into<String>) -> AiResult<QueuedAgentResponse<'_, Self>>
    where
        Self: QueueableAgent,
    {
        self.queue_structured_with(prompt, PromptOptions::default())
    }

    fn queue_structured_with(
        &self,
        prompt: impl Into<String>,
        options: PromptOptions<'_>,
    ) -> AiResult<QueuedAgentResponse<'_, Self>>
    where
        Self: QueueableAgent,
    {
        Ok(self
            .queue_with(prompt, options)
            .structured(schema_for(self)?, self.strict_schema()))
    }

    fn prompt_structured<'a>(
        &'a self,
        prompt: &'a str,
    ) -> HttpFuture<'a, AiResult<StructuredAgentResponse>>
    where
        Self: Sized,
    {
        self.prompt_structured_with(prompt, PromptOptions::default())
    }

    fn prompt_structured_with<'a>(
        &'a self,
        prompt: &'a str,
        options: PromptOptions<'a>,
    ) -> HttpFuture<'a, AiResult<StructuredAgentResponse>>
    where
        Self: Sized,
    {
        Box::pin(async move {
            let schema = schema_for(self)?;
            let response = Ai::manager()?
                .prompt_with_schema(
                    self,
                    prompt,
                    options,
                    Some(StructuredOutput {
                        schema: &schema,
                        strict: self.strict_schema(),
                    }),
                )
                .await?;
            StructuredAgentResponse::parse(response)
        })
    }
    fn stream_structured<'a>(
        &'a self,
        prompt: &'a str,
        options: PromptOptions<'a>,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>>
    where
        Self: Sized,
    {
        Box::pin(async move {
            let schema = schema_for(self)?;
            Ai::manager()?
                .stream_with_schema(
                    self,
                    prompt,
                    options,
                    Some(StructuredOutput {
                        schema: &schema,
                        strict: self.strict_schema(),
                    }),
                )
                .await
        })
    }
}

pub(crate) fn schema_for(agent: &impl HasStructuredOutput) -> AiResult<Value> {
    Type::from(agent.schema(JsonSchemaTypeFactory))
        .to_array()
        .map_err(|_| AiError::InvalidSchema)
}

pub struct StructuredAnonymousAgent {
    agent: AnonymousAgent,
    schema: ObjectType,
    strict: bool,
}

impl StructuredAnonymousAgent {
    pub fn queue(
        &self,
        prompt: impl Into<String>,
    ) -> AiResult<QueuedAgentResponse<'_, AnonymousAgent>> {
        self.queue_with(prompt, PromptOptions::default())
    }

    pub fn queue_with(
        &self,
        prompt: impl Into<String>,
        options: PromptOptions<'_>,
    ) -> AiResult<QueuedAgentResponse<'_, AnonymousAgent>> {
        Ok(self
            .agent
            .queue_with(prompt, options)
            .structured(schema_for(self)?, self.strict))
    }

    pub(crate) fn new(agent: AnonymousAgent, schema: ObjectType) -> Self {
        Self {
            agent,
            schema,
            strict: false,
        }
    }

    pub fn strict(mut self) -> Self {
        self.strict = true;
        self
    }

    pub fn stream<'a>(
        &'a self,
        prompt: &'a str,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>> {
        self.stream_structured(prompt, PromptOptions::default())
    }

    pub fn stream_with<'a>(
        &'a self,
        prompt: &'a str,
        options: PromptOptions<'a>,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>> {
        self.stream_structured(prompt, options)
    }

    pub fn prompt<'a>(
        &'a self,
        prompt: &'a str,
    ) -> HttpFuture<'a, AiResult<StructuredAgentResponse>> {
        self.prompt_structured(prompt)
    }

    pub fn prompt_with<'a>(
        &'a self,
        prompt: &'a str,
        options: PromptOptions<'a>,
    ) -> HttpFuture<'a, AiResult<StructuredAgentResponse>> {
        self.prompt_structured_with(prompt, options)
    }
}

impl Agent for StructuredAnonymousAgent {
    fn instructions(&self) -> &str {
        self.agent.instructions()
    }

    fn providers(&self) -> &[crate::ProviderTarget] {
        self.agent.providers()
    }

    fn model_tier(&self) -> TextModelTier {
        self.agent.model_tier()
    }

    fn generation_options(&self) -> TextGenerationOptions {
        self.agent.generation_options()
    }

    fn provider_options(&self, provider: &str) -> ProviderOptions {
        self.agent.provider_options(provider)
    }

    fn messages(&self) -> &[Message] {
        self.agent.messages()
    }
    fn attachments(&self) -> &[crate::Attachment] {
        self.agent.attachments()
    }

    fn tool_choice(&self) -> Option<ToolChoice> {
        self.agent.tool_choice()
    }

    fn tools(&self) -> Vec<Arc<dyn Tool>> {
        self.agent.tools()
    }

    fn resolve_tools(&self, declared: Vec<Arc<dyn Tool>>) -> Vec<Arc<dyn Tool>> {
        self.agent.resolve_tools(declared)
    }

    fn skills(&self) -> Vec<crate::SkillSource> {
        self.agent.skills()
    }

    fn middleware(&self) -> Vec<Arc<dyn AgentMiddleware>> {
        self.agent.middleware()
    }

    fn max_steps(&self) -> Option<usize> {
        self.agent.max_steps()
    }
}

impl HasStructuredOutput for StructuredAnonymousAgent {
    fn schema(&self, _: JsonSchemaTypeFactory) -> ObjectType {
        self.schema.clone()
    }

    fn strict_schema(&self) -> bool {
        self.strict
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructuredAgentResponse {
    pub structured: Map<String, Value>,
    pub response: AgentResponse,
}

impl StructuredAgentResponse {
    pub(crate) fn from_outcome(
        outcome: crate::tools::BufferedOutcome,
    ) -> Result<Self, Box<AgentResponse>> {
        if outcome.stopped {
            return Ok(Self {
                structured: Map::new(),
                response: outcome.response,
            });
        }
        Self::parse_with_history(outcome.response)
    }

    pub(crate) fn parse(outcome: crate::tools::BufferedOutcome) -> AiResult<Self> {
        Self::from_outcome(outcome).map_err(|_| AiError::InvalidStructuredResponse)
    }

    pub(crate) fn parse_with_history(response: AgentResponse) -> Result<Self, Box<AgentResponse>> {
        let Ok(structured) = serde_json::from_str(&response.text) else {
            return Err(Box::new(response));
        };
        Ok(Self {
            structured,
            response,
        })
    }

    pub fn decode<T: DeserializeOwned>(&self) -> AiResult<T> {
        serde_json::from_value(Value::Object(self.structured.clone()))
            .map_err(|_| AiError::InvalidStructuredResponse)
    }

    /// 立即对当前结构化响应执行一次回调，并返回该响应。
    pub fn then(self, callback: impl FnOnce(&Self)) -> Self {
        callback(&self);
        self
    }
}

impl Deref for StructuredAgentResponse {
    type Target = AgentResponse;

    fn deref(&self) -> &Self::Target {
        &self.response
    }
}

impl Serialize for StructuredAgentResponse {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.structured.serialize(serializer)
    }
}

impl fmt::Display for StructuredAgentResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let json = serde_json::to_string(self).map_err(|_| fmt::Error)?;
        formatter.write_str(&json)
    }
}
