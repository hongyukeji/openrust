use std::{collections::HashSet, sync::Arc};

use openrust::{
    config::Environment,
    http::{
        HttpFuture,
        client::{Factory, Response},
    },
    support::Str,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AgentPrompt, AgentResponse, AiError, AiResult, Attachment, MessageRole, ModelCatalog,
    ProviderTool, StepEventStream, StepResponse, StepTextGateway, StreamableAgentResponse,
    TextEndpoint, TextModelTier, TextPrompt, TextProvider, ToolCall, ToolChoice, ToolDefinition,
    ToolResult, ToolStep, UrlCitation, Usage,
    connection::{Authorization, Connection},
    files::{ANTHROPIC_FILE_SCOPE, FileProvider, WorkspaceFileProtocol, WorkspaceFileProvider},
    models::ListedModel,
    provider_options::apply_provider_options,
    text::{transport_error, validate},
};

pub(crate) struct AnthropicTextProvider(Arc<Connection>);

impl AnthropicTextProvider {
    pub(crate) fn new(
        config: Value,
        environment: Arc<Environment>,
        http: Arc<Factory>,
    ) -> AiResult<Self> {
        let authorization = if config.get("auth").is_some_and(|auth| auth == "bearer") {
            Authorization::AnthropicBearer
        } else {
            Authorization::Anthropic
        };
        Ok(Self(Arc::new(Connection::new(
            config,
            environment,
            http,
            authorization,
        )?)))
    }

    fn message_content(&self, text: &str, attachments: &[Attachment]) -> AiResult<Value> {
        if attachments.is_empty() {
            return Ok(Value::from(text));
        }
        let mut blocks = Vec::new();
        if !text.trim().is_empty() {
            blocks.push(json!({"type":"text","text":text}));
        }
        for attachment in attachments {
            blocks.push(match attachment {
                Attachment::Image(image) => json!({
                    "type":"image",
                    "source":{"type":"base64","media_type":image.mime(),"data":Str::to_base64(image.content())}
                }),
                Attachment::Document(document) if document.is_pdf() => json!({
                    "type":"document","title":document.filename(),
                    "source":{"type":"base64","media_type":document.mime(),"data":Str::to_base64(document.content())}
                }),
                Attachment::Document(document) => json!({
                    "type":"document","title":document.filename(),
                    "source":{"type":"text","media_type":"text/plain","data":document.text()?}
                }),
                Attachment::ProviderFile(file) => {
                    if self.0.request_namespace(ANTHROPIC_FILE_SCOPE)? != file.scope {
                        return Err(AiError::AttachmentsNotSupported);
                    }
                    let kind = match file.mime.as_deref() {
                        Some("application/pdf" | "text/plain") => "document",
                        Some("image/jpeg" | "image/png" | "image/gif" | "image/webp") => "image",
                        _ => return Err(AiError::AttachmentsNotSupported),
                    };
                    json!({"type":kind,"source":{"type":"file","file_id":file.id}})
                }
            });
        }
        Ok(Value::Array(blocks))
    }

    fn tool_results_content(results: &[ToolResult]) -> Vec<Value> {
        results
            .iter()
            .map(|result| {
                json!({
                    "type":"tool_result","tool_use_id":result.wire_id(),
                    "content":result.text(),"is_error":!result.successful(),
                })
            })
            .collect()
    }

    fn prompt_body(&self, prompt: &AgentPrompt<'_>) -> AiResult<Value> {
        let scope = prompt
            .messages
            .iter()
            .any(|message| message.provider_replay.is_some())
            .then(|| self.approval_replay_scope())
            .transpose()?
            .flatten();
        let mut messages = Vec::with_capacity(prompt.messages.len() + 1);
        for message in prompt.messages {
            if message.role == MessageRole::ToolResult {
                messages.push(json!({"role":"user","content": Self::tool_results_content(&message.tool_results)}));
            } else if let Some(blocks) = scope.as_deref().and_then(|scope| {
                message
                    .provider_replay
                    .as_ref()?
                    .anthropic_blocks(scope, prompt.text.model)
            }) {
                messages.push(json!({"role":"assistant", "content":blocks}));
            } else if !message.tool_calls.is_empty() {
                let mut content = Vec::new();
                if !message.content.is_empty() {
                    content.push(json!({"type":"text","text":message.content}));
                }
                content.extend(message.tool_calls.iter().map(|call| {
                    json!({
                        "type":"tool_use","id":call.wire_id(),"name":call.name,"input":call.arguments,
                    })
                }));
                messages.push(json!({"role":"assistant","content":content}));
            } else {
                let content = self.message_content(&message.content, &message.attachments)?;
                messages.push(json!({"role":message.role.as_str(), "content":content}));
            }
        }
        let content = self.message_content(prompt.text.prompt, prompt.attachments)?;
        messages.push(json!({"role":"user","content":content}));
        let mut body = json!({
            "model": prompt.text.model,
            "max_tokens": prompt.options.max_tokens.unwrap_or(64_000),
            "messages": messages,
        });
        if !prompt.text.instructions.is_empty() {
            body["system"] = prompt.text.instructions.into();
        }
        if supports_sampling(prompt.text.model) {
            if let Some(temperature) = prompt.options.temperature {
                if temperature > 1.0 {
                    return Err(AiError::InvalidGenerationOptions);
                }
                body["temperature"] = temperature.into();
            } else if let Some(top_p) = prompt.options.top_p {
                body["top_p"] = top_p.into();
            }
        }
        if let Some(output) = &prompt.structured_output {
            body["output_config"] =
                json!({"format":{"type":"json_schema","schema":output.object_schema()}});
        }
        if let Some(options) = prompt
            .provider_options
            .filter(|options| options.contains_key("tools"))
        {
            let mut options = options.clone();
            let definitions: Vec<ProviderTool> = serde_json::from_value(
                options
                    .remove("tools")
                    .ok_or(AiError::InvalidProviderOptions)?,
            )
            .map_err(|_| AiError::InvalidProviderOptions)?;
            apply_provider_options(&mut body, Some(&options), false)?;
            if let [tool @ ProviderTool::WebSearch { allowed_domains }] = definitions.as_slice() {
                if !tool.is_valid() {
                    return Err(AiError::InvalidProviderOptions);
                }
                let mut definition = json!({"type":"web_search_20250305","name":"web_search"});
                if !allowed_domains.is_empty() {
                    definition["allowed_domains"] = json!(allowed_domains);
                }
                body["tools"] = json!([definition]);
                if prompt.tool_choice == Some(&ToolChoice::None) {
                    body["tool_choice"] = json!({"type":"none"});
                }
            } else if !definitions.is_empty() {
                return Err(AiError::InvalidProviderOptions);
            }
        } else {
            apply_provider_options(&mut body, prompt.provider_options, false)?;
        }
        Ok(body)
    }

    async fn send(&self, prompt: &AgentPrompt<'_>, stream: bool) -> AiResult<Response> {
        let mut body = self.prompt_body(prompt)?;
        if stream {
            body["stream"] = true.into();
        }
        self.0
            .send_sdk_text(
                TextEndpoint::Messages,
                &body,
                stream,
                prompt.text.timeout,
                None,
            )
            .await
    }

    async fn list_models(&self) -> AiResult<Vec<ListedModel>> {
        #[derive(Deserialize)]
        struct Page {
            data: Vec<ListedModel>,
            has_more: bool,
            last_id: Option<String>,
        }

        let mut models = Vec::new();
        let mut cursor = None::<String>;
        let mut seen = HashSet::new();
        for _ in 0..100 {
            let mut request = self.0.request(None)?;
            if let Some(cursor) = &cursor {
                request = request.with_query_parameters([("after_id".into(), cursor.clone())]);
            }
            let response = validate(request.get("models").await)?;
            let page: Page = response.json().map_err(|_| AiError::InvalidResponse)?;
            models.extend(page.data);
            if !page.has_more {
                return Ok(models);
            }
            cursor = Some(
                page.last_id
                    .filter(|id| !id.is_empty() && seen.insert(id.clone()))
                    .ok_or(AiError::InvalidResponse)?,
            );
        }
        Err(AiError::InvalidResponse)
    }
}

fn supports_sampling(model: &str) -> bool {
    let Some(model) = model.strip_prefix("claude-") else {
        return false;
    };
    if model.starts_with("3-") {
        return true;
    }
    let mut segments = model.split('-');
    if !matches!(segments.next(), Some("opus" | "sonnet" | "haiku")) || segments.next() != Some("4")
    {
        return false;
    }
    let date = |value: &str| value.len() == 8 && value.bytes().all(|digit| digit.is_ascii_digit());
    match (segments.next(), segments.next(), segments.next()) {
        (None, None, None) => true,
        (Some(value), None, None) => {
            date(value) || matches!(value, "0" | "1" | "2" | "3" | "4" | "5" | "6")
        }
        (Some("0" | "1" | "2" | "3" | "4" | "5" | "6"), Some(value), None) => date(value),
        _ => false,
    }
}

impl TextProvider for AnthropicTextProvider {
    fn relay_insufficient_credits(&self, endpoint: TextEndpoint, response: &Response) -> bool {
        endpoint == TextEndpoint::Messages
            && response.status() == http::StatusCode::BAD_REQUEST
            && response.json::<Value>().is_ok_and(|body| {
                body["error"]["type"] == "invalid_request_error"
                    && body["error"]["message"].as_str().is_some_and(|message| {
                        message
                            .to_ascii_lowercase()
                            .contains("credit balance is too low")
                    })
            })
    }

    fn name(&self) -> &str {
        self.0.name()
    }

    fn default_text_model(&self) -> AiResult<&str> {
        self.0.default_text_model()
    }

    fn text_model(&self, tier: TextModelTier) -> AiResult<&str> {
        self.0.text_model(tier)
    }

    fn file_provider(&self) -> Option<Arc<dyn FileProvider>> {
        Some(Arc::new(WorkspaceFileProvider {
            connection: self.0.clone(),
            protocol: WorkspaceFileProtocol::Anthropic,
        }))
    }

    fn generate_text<'a>(
        &'a self,
        prompt: TextPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<AgentResponse>> {
        self.generate(prompt.into())
    }

    fn stream_text<'a>(
        &'a self,
        prompt: TextPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>> {
        self.stream(prompt.into())
    }

    fn generate<'a>(&'a self, prompt: AgentPrompt<'a>) -> HttpFuture<'a, AiResult<AgentResponse>> {
        Box::pin(async move {
            let response: Value = self
                .send(&prompt, false)
                .await?
                .json()
                .map_err(|_| AiError::InvalidResponse)?;
            if response["stop_reason"] == "refusal" {
                return Err(AiError::Refused);
            }
            let blocks = response["content"]
                .as_array()
                .ok_or(AiError::InvalidResponse)?;
            let text: String = blocks
                .iter()
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .collect();
            if text.is_empty() {
                return Err(AiError::InvalidResponse);
            }
            let scope = self.approval_replay_scope().ok().flatten();
            let provider_replay = crate::provider_replay::ProviderReplay::capture(
                scope.as_deref(),
                prompt.text.model,
                Some(&response["content"]),
                false,
            );
            let mut response = AgentResponse {
                text,
                reasoning: String::new(),
                usage: Usage::from_anthropic(&response["usage"]).include_cached_input(),
                provider: self.name().into(),
                model: response["model"]
                    .as_str()
                    .unwrap_or(prompt.text.model)
                    .into(),
                citations: citations(blocks),
                tool_calls: Vec::new(),
                tool_results: Vec::new(),
                steps: Vec::new(),
            }
            .with_step(crate::FinishReason::from_wire(
                response["stop_reason"].as_str(),
            ));
            response.steps[0].provider_tool_results = blocks
                .iter()
                .enumerate()
                .filter_map(|(index, block)| web_search_result(index as u64, block))
                .collect();
            response.steps[0].provider_replay = provider_replay;
            Ok(response)
        })
    }

    fn stream<'a>(
        &'a self,
        prompt: AgentPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>> {
        Box::pin(async move {
            let response = self.send(&prompt, true).await?;
            if !crate::streaming::is_event_stream(&response) {
                return Err(AiError::InvalidResponse);
            }
            Ok(StreamableAgentResponse::from_upstream(
                TextEndpoint::Messages,
                response.into_stream().map_err(transport_error)?,
                self.name().into(),
                prompt.text.model.to_owned(),
                false,
                self.approval_replay_scope().ok().flatten(),
            ))
        })
    }

    fn step_text_gateway(&self) -> Option<&dyn StepTextGateway> {
        Some(self)
    }

    fn models(&self) -> HttpFuture<'_, ModelCatalog> {
        Box::pin(async { self.0.catalog(self.list_models().await) })
    }

    fn supports_endpoint(&self, endpoint: TextEndpoint) -> bool {
        matches!(
            endpoint,
            TextEndpoint::Messages | TextEndpoint::CountMessageTokens
        )
    }

    fn supports_inline_media_count(&self, endpoint: TextEndpoint) -> bool {
        endpoint == TextEndpoint::CountMessageTokens
    }

    fn relay(&self, endpoint: TextEndpoint, body: Value) -> HttpFuture<'_, AiResult<Response>> {
        Box::pin(async move {
            if !self.supports_endpoint(endpoint) {
                return Err(AiError::EndpointNotSupported);
            }
            let stream = endpoint == TextEndpoint::Messages && body["stream"] == true;
            self.0.send(endpoint, &body, stream, None).await
        })
    }
}

impl StepTextGateway for AnthropicTextProvider {
    fn approval_replay_scope(&self) -> AiResult<Option<String>> {
        self.0.request_namespace("messages-tool-replay").map(Some)
    }

    fn generate_text_step<'a>(
        &'a self,
        prompt: &'a AgentPrompt<'a>,
        tools: &'a [ToolDefinition],
        history: &'a [ToolStep],
    ) -> HttpFuture<'a, AiResult<StepResponse>> {
        Box::pin(async move {
            let body = self.tool_payload(prompt, tools, history)?;

            let response: Value = self
                .0
                .send_sdk_text(
                    TextEndpoint::Messages,
                    &body,
                    false,
                    prompt.text.timeout,
                    None,
                )
                .await?
                .json()
                .map_err(|_| AiError::InvalidResponse)?;
            parse_step(response)
        })
    }

    fn stream_text_step<'a>(
        &'a self,
        prompt: &'a AgentPrompt<'a>,
        tools: &'a [ToolDefinition],
        history: &'a [ToolStep],
    ) -> HttpFuture<'a, AiResult<StepEventStream>> {
        Box::pin(async move {
            let mut body = self.tool_payload(prompt, tools, history)?;
            if body["tools"].as_array().is_some_and(Vec::is_empty) {
                body.as_object_mut()
                    .ok_or(AiError::InvalidResponse)?
                    .remove("tools");
            }
            body["stream"] = true.into();
            let response = self
                .0
                .send_sdk_text(
                    TextEndpoint::Messages,
                    &body,
                    true,
                    prompt.text.timeout,
                    None,
                )
                .await?;
            if !crate::streaming::is_event_stream(&response) {
                return Err(AiError::InvalidResponse);
            }
            Ok(crate::native_tool_stream::anthropic(
                response.into_stream().map_err(transport_error)?,
            ))
        })
    }
}

impl AnthropicTextProvider {
    fn tool_payload(
        &self,
        prompt: &AgentPrompt<'_>,
        tools: &[ToolDefinition],
        history: &[ToolStep],
    ) -> AiResult<Value> {
        let mut body = self.prompt_body(prompt)?;
        let messages = body["messages"]
            .as_array_mut()
            .ok_or(AiError::InvalidResponse)?;
        for step in history {
            let content = step
                .provider_content
                .as_ref()
                .ok_or(AiError::InvalidResponse)?;
            messages.push(json!({"role":"assistant","content":content}));
            let results = Self::tool_results_content(&step.results);
            messages.push(json!({"role":"user","content":results}));
        }
        let mut definitions = match body["tools"].take() {
            Value::Array(definitions) => definitions,
            _ => Vec::new(),
        };
        if !definitions.is_empty() && tools.iter().any(|tool| tool.name == "web_search") {
            return Err(AiError::InvalidTools);
        }
        definitions.extend(tools.iter().map(|tool| {
            json!({"name":tool.name,"description":tool.description,"input_schema":tool.schema})
        }));
        body["tools"] = definitions.into();

        if let Some(choice) = prompt.tool_choice.filter(|_| !tools.is_empty()) {
            if !body["thinking"].is_null()
                && matches!(choice, ToolChoice::Required | ToolChoice::Tool(_))
            {
                return Err(AiError::InvalidToolChoice);
            }
            body["tool_choice"] = match choice {
                ToolChoice::Auto => json!({"type":"auto"}),
                ToolChoice::None => json!({"type":"none"}),
                ToolChoice::Required => json!({"type":"any"}),
                ToolChoice::Tool(name) => json!({"type":"tool","name":name}),
            };
        }

        Ok(body)
    }
}
pub(crate) fn parse_step(mut response: Value) -> AiResult<StepResponse> {
    if response["stop_reason"] == "refusal" {
        return Err(AiError::Refused);
    }
    let content = response["content"].take();
    let blocks = content.as_array().ok_or(AiError::InvalidResponse)?;
    let mut tool_calls = Vec::new();
    let mut text = None::<String>;
    for block in blocks {
        match block["type"].as_str() {
            Some("tool_use") => tool_calls.push(ToolCall {
                result_id: None,
                id: block["id"].as_str().ok_or(AiError::InvalidResponse)?.into(),
                name: block["name"]
                    .as_str()
                    .ok_or(AiError::InvalidResponse)?
                    .into(),
                arguments: block["input"]
                    .as_object()
                    .ok_or(AiError::InvalidToolArguments)?
                    .clone(),
            }),
            Some("text") => text
                .get_or_insert_default()
                .push_str(block["text"].as_str().ok_or(AiError::InvalidResponse)?),
            _ => {}
        }
    }
    if (response["stop_reason"] == "tool_use") == tool_calls.is_empty() {
        return Err(AiError::InvalidResponse);
    }
    Ok(StepResponse {
        model: response["model"].as_str().map(str::to_owned),
        text,
        finish_reason: crate::FinishReason::from_wire(response["stop_reason"].as_str()),
        reasoning: String::new(),
        usage: Usage::from_anthropic(&response["usage"]).include_cached_input(),
        citations: citations(blocks),
        tool_calls,
        provider_content: Some(content),
    })
}

pub(crate) fn web_search_result(index: u64, block: &Value) -> Option<crate::ProviderToolResult> {
    if block["type"] != "web_search_tool_result" {
        return None;
    }
    let content = &block["content"];
    let results = content.as_array().map(|results| {
        results
            .iter()
            .filter(|item| item["type"] == "web_search_result")
            .filter_map(|item| {
                Some(json!({"url":item["url"].as_str()?,"title":item["title"].as_str()?}))
            })
            .collect()
    });
    Some(crate::ProviderToolResult {
        index,
        kind: "web_search_tool_result".into(),
        id: Some(block["tool_use_id"].as_str()?.into()),
        status: content["error_code"].as_str().map(str::to_owned),
        output: None,
        browser_results: results,
        code_results: None,
        search_results: None,
    })
}

fn citations(blocks: &[Value]) -> Vec<UrlCitation> {
    let mut sources = Vec::new();
    for block in blocks {
        match block["type"].as_str() {
            Some("text") => {
                sources.extend(
                    block["citations"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|citation| citation["type"] == "web_search_result_location")
                        .map(|citation| (&citation["url"], &citation["title"])),
                );
            }
            Some("web_fetch_tool_result") if block["content"]["type"] == "web_fetch_result" => {
                let content = &block["content"];
                sources.push((&content["url"], &content["content"]["title"]));
            }
            _ => {}
        }
    }
    UrlCitation::unique_sources(sources)
}

pub(crate) fn stream_error(error: &Value) -> AiError {
    match error["type"].as_str() {
        Some("overloaded_error") => AiError::ProviderOverloaded(529),
        Some("rate_limit_error")
            if error["details"]["error_code"] == "enforced_spend_limit_reached" =>
        {
            AiError::ProviderInsufficientCredits(429)
        }
        Some("rate_limit_error") => AiError::ProviderRateLimited,
        Some("authentication_error") => AiError::ProviderAuthenticationFailed,
        Some("billing_error") => AiError::ProviderInsufficientCredits(402),
        Some("permission_error") => AiError::ProviderStatus(403),
        Some("not_found_error") => AiError::ProviderStatus(404),
        Some("api_error") => AiError::ProviderStatus(500),
        Some("timeout_error") => AiError::ProviderOverloaded(504),
        Some("invalid_request_error") => AiError::ProviderStatus(400),
        _ => AiError::InvalidResponse,
    }
}

pub(crate) fn stream_citations(frame: &Value) -> Vec<UrlCitation> {
    match frame["type"].as_str() {
        Some("content_block_start") => citations(std::slice::from_ref(&frame["content_block"])),
        Some("content_block_delta") if frame["delta"]["type"] == "citations_delta" => {
            let citation = &frame["delta"]["citation"];
            if citation["type"] == "web_search_result_location" {
                return UrlCitation::unique_sources([(&citation["url"], &citation["title"])]);
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}
