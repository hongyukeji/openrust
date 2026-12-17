use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use openrust::support::Str;
use serde_json::{Value, json};

use crate::{
    AgentPrompt, AgentResponse, AiError, AiResult, Attachment, FinishReason, MessageRole,
    ProviderTool, ProviderToolResult, StepEvent, StepEventStream, StepResponse, ToolCall,
    ToolChoice, ToolDefinition, ToolResult, ToolStep, UrlCitation, Usage,
    connection::Connection,
    text::{transport_error, validate},
};

pub(super) const TOOL_REPLAY_SCOPE: &str = "gemini-interactions-tool-replay";

pub(super) async fn generate_text(
    connection: &Connection,
    prompt: &AgentPrompt<'_>,
) -> AiResult<AgentResponse> {
    let model = super::validated_model_id(prompt.text.model)?;
    let body = text_body(connection, prompt, &[], &[], model)?;
    let response = interact(
        connection,
        prompt.text.timeout.unwrap_or(Duration::from_secs(60)),
        body,
    )
    .await?;
    finish_text(connection, &response, model)
}

pub(super) async fn stream_step(
    connection: &Connection,
    prompt: &AgentPrompt<'_>,
    tools: &[ToolDefinition],
    history: &[ToolStep],
) -> AiResult<StepEventStream> {
    let model = super::validated_model_id(prompt.text.model)?.to_owned();
    let mut body = text_body(connection, prompt, tools, history, &model)?;
    body["stream"] = true.into();
    let timeout = prompt.text.timeout.unwrap_or(Duration::from_secs(60));
    let response = validate(
        connection
            .request(Some(timeout))?
            .stream()
            .post("interactions", &body)
            .await,
    )?;
    if !crate::streaming::is_event_stream(&response) {
        return Err(AiError::InvalidResponse);
    }
    let mut source = response
        .into_stream()
        .map_err(transport_error)?
        .eventsource();
    let has_tools = !tools.is_empty();
    Ok(Box::pin(async_stream::try_stream! {
        let mut id: Option<String> = None;
        let mut steps = Vec::new();
        let mut active: Option<StreamStep> = None;
        while let Some(frame) = source.next().await {
            let frame = frame.map_err(|error| match error {
                eventsource_stream::EventStreamError::Transport(error) => transport_error(error),
                _ => AiError::InvalidResponse,
            })?;
            if frame.data == "[DONE]" {
                break;
            }
            let mut event: Value = serde_json::from_str(&frame.data).map_err(|_| AiError::InvalidResponse)?;
            if frame.event == "error" || !event["error"].is_null() {
                Err(super::stream_error(&event["error"]))?;
            }
            match event["event_type"].as_str().unwrap_or(&frame.event) {
                "interaction.created" if id.is_none() => {
                    id = Some(event["interaction"]["id"].as_str().filter(|id| !id.is_empty()).ok_or(AiError::InvalidResponse)?.into());
                }
                "interaction.status_update" if id.as_deref().is_some_and(|id| event["interaction_id"] == id) => {}
                "step.start" if id.is_some() && active.is_none() && event["index"].as_u64() == Some(steps.len() as u64) => {
                    active = Some(StreamStep { value: event["step"].take(), arguments: String::new() });
                }
                "step.delta" if event["index"].as_u64() == Some(steps.len() as u64) => {
                    let step = active.as_mut().ok_or(AiError::InvalidResponse)?;
                    if let Some(text) = step.delta(event["delta"].take())? {
                        yield StepEvent::TextDelta(text);
                    }
                }
                "step.stop" if event["index"].as_u64() == Some(steps.len() as u64) => {
                    steps.push(active.take().ok_or(AiError::InvalidResponse)?.finish()?);
                }
                "interaction.completed" if active.is_none() && id.as_deref().is_some_and(|id| event["interaction"]["id"] == id) => {
                    let mut response = event["interaction"].take();
                    response["steps"] = steps.into();
                    let response = parse_step(&response, &model, has_tools)?;
                    let reason = response.finish_reason.as_str().to_owned();
                    for citation in &response.citations {
                        yield StepEvent::Citation { part: None, citation: citation.clone() };
                    }
                    yield StepEvent::Finished { response: Box::new(response), reason };
                    return;
                }
                "error" => Err(super::stream_error(&event["error"]))?,
                _ => Err(AiError::InvalidResponse)?,
            }
        }
        Err(AiError::InvalidResponse)?;
    }))
}

struct StreamStep {
    value: Value,
    arguments: String,
}

impl StreamStep {
    fn delta(&mut self, mut delta: Value) -> AiResult<Option<String>> {
        match (self.value["type"].as_str(), delta["type"].as_str()) {
            (Some("model_output"), Some("text")) => {
                let text = delta["text"]
                    .as_str()
                    .ok_or(AiError::InvalidResponse)?
                    .to_owned();
                if self.value["content"].is_null() {
                    self.value["content"] = json!([]);
                }
                let content = self.value["content"]
                    .as_array_mut()
                    .ok_or(AiError::InvalidResponse)?;
                if let Some(last) = content.last_mut().filter(|last| last["type"] == "text") {
                    let mut combined = last["text"]
                        .as_str()
                        .ok_or(AiError::InvalidResponse)?
                        .to_owned();
                    combined.push_str(&text);
                    last["text"] = combined.into();
                    append_items(last, "annotations", delta["annotations"].take())?;
                } else {
                    content.push(delta);
                }
                return Ok(Some(text));
            }
            (Some("model_output"), Some("text_annotation_delta")) => {
                let block = self.value["content"]
                    .as_array_mut()
                    .and_then(|blocks| blocks.last_mut())
                    .filter(|block| block["type"] == "text")
                    .ok_or(AiError::InvalidResponse)?;
                append_items(block, "annotations", delta["annotations"].take())?;
            }
            (Some("google_search_call"), Some("google_search_call")) => {
                append_items(
                    &mut self.value["arguments"],
                    "queries",
                    delta["arguments"]["queries"].take(),
                )?;
                copy_search_fields(&mut self.value, &mut delta, &["signature"]);
            }
            (Some("google_search_result"), Some("google_search_result")) => {
                append_items(&mut self.value, "result", delta["result"].take())?;
                copy_search_fields(&mut self.value, &mut delta, &["is_error", "signature"]);
            }
            (Some("function_call"), Some("arguments_delta")) => {
                self.arguments.push_str(
                    delta["arguments"]
                        .as_str()
                        .ok_or(AiError::InvalidToolArguments)?,
                );
            }
            (Some("thought"), Some("thought_signature")) => {
                self.value["signature"] = delta["signature"].take();
            }
            (Some("thought"), Some("thought_summary")) => {
                if self.value["summary"].is_null() {
                    self.value["summary"] = json!([]);
                }
                self.value["summary"]
                    .as_array_mut()
                    .ok_or(AiError::InvalidResponse)?
                    .push(delta["content"].take());
            }
            _ => return Err(AiError::InvalidResponse),
        }
        Ok(None)
    }

    fn finish(mut self) -> AiResult<Value> {
        if !self.arguments.is_empty() {
            self.value["arguments"] =
                serde_json::from_str(&self.arguments).map_err(|_| AiError::InvalidToolArguments)?;
        }
        Ok(self.value)
    }
}

fn append_items(value: &mut Value, key: &str, items: Value) -> AiResult<()> {
    match items {
        Value::Null => Ok(()),
        Value::Array(items) => {
            if value[key].is_null() {
                value[key] = json!([]);
            }
            value[key]
                .as_array_mut()
                .ok_or(AiError::InvalidResponse)?
                .extend(items);
            Ok(())
        }
        _ => Err(AiError::InvalidResponse),
    }
}

fn copy_search_fields(step: &mut Value, delta: &mut Value, keys: &[&str]) {
    for &key in keys {
        if let Some(value) = delta.get_mut(key) {
            step[key] = value.take();
        }
    }
}

fn finish_text(connection: &Connection, response: &Value, model: &str) -> AiResult<AgentResponse> {
    if response["status"] != "completed" {
        return Err(AiError::InvalidResponse);
    }
    let text = output_text(response)?;
    if text.is_empty() {
        return Err(AiError::InvalidResponse);
    }
    let mut result = AgentResponse {
        text,
        reasoning: String::new(),
        usage: usage(response),
        provider: connection.name().into(),
        model: reported_model(response, model).into(),
        citations: citations(response),
        tool_calls: Vec::new(),
        tool_results: Vec::new(),
        steps: Vec::new(),
    }
    .with_step(FinishReason::Stop);
    result.steps[0].provider_tool_results = search_results(response);
    let scope = connection.request_namespace(TOOL_REPLAY_SCOPE).ok();
    let content = json!({"interaction_steps":response["steps"]});
    result.steps[0].provider_replay = crate::provider_replay::ProviderReplay::capture(
        scope.as_deref(),
        model,
        Some(&content),
        false,
    );
    Ok(result)
}

fn text_body(
    connection: &Connection,
    prompt: &AgentPrompt<'_>,
    tools: &[ToolDefinition],
    history: &[ToolStep],
    model: &str,
) -> AiResult<Value> {
    let mut declarations = Vec::new();
    if let Some(options) = prompt
        .provider_options
        .filter(|options| !options.is_empty())
    {
        let Some(definitions) = options.get("tools").filter(|_| options.len() == 1) else {
            return Err(AiError::EndpointNotSupported);
        };
        let definitions: Vec<ProviderTool> = serde_json::from_value(definitions.clone())
            .map_err(|_| AiError::InvalidProviderOptions)?;
        match definitions.as_slice() {
            [] => {}
            [ProviderTool::WebSearch { allowed_domains }] if allowed_domains.is_empty() => {
                if prompt.tool_choice != Some(&ToolChoice::None) {
                    declarations.push(json!({"type":"google_search"}));
                }
            }
            _ => return Err(AiError::InvalidProviderOptions),
        }
    }
    let mut body = json!({"model": model, "input": text_input(connection, prompt, history, model)?, "store": false});
    if !prompt.text.instructions.is_empty() {
        body["system_instruction"] = prompt.text.instructions.into();
    }
    let mut generation = serde_json::Map::new();
    let options = prompt.options;
    options.validate()?;
    for (name, value) in [
        ("max_output_tokens", json!(options.max_tokens)),
        ("temperature", json!(options.temperature)),
        ("top_p", json!(options.top_p)),
    ] {
        if !value.is_null() {
            generation.insert(name.into(), value);
        }
    }
    if let Some(choice) = prompt.tool_choice.filter(|_| !tools.is_empty()) {
        let mode = match choice {
            ToolChoice::Auto => "auto",
            ToolChoice::None => "none",
            ToolChoice::Required => "any",
            ToolChoice::Tool(_) => return Err(AiError::EndpointNotSupported),
        };
        generation.insert("tool_choice".into(), mode.into());
    }
    if !generation.is_empty() {
        body["generation_config"] = generation.into();
    }
    if let Some(output) = &prompt.structured_output {
        body["response_format"] = json!({
            "type": "text", "mime_type": "application/json", "schema": output.object_schema()
        });
    }
    declarations.extend(tools.iter().map(|tool| json!({
            "type":"function","name":tool.name,"description":tool.description,"parameters":tool.schema
        })));
    if !declarations.is_empty() {
        body["tools"] = declarations.into();
    }
    Ok(body)
}

pub(super) async fn generate_step(
    connection: &Connection,
    prompt: &AgentPrompt<'_>,
    tools: &[ToolDefinition],
    history: &[ToolStep],
) -> AiResult<StepResponse> {
    let model = super::validated_model_id(prompt.text.model)?;
    let body = text_body(connection, prompt, tools, history, model)?;
    let response = post_interaction(
        connection,
        prompt.text.timeout.unwrap_or(Duration::from_secs(60)),
        body,
    )
    .await?;
    parse_step(&response, model, !tools.is_empty())
}

fn parse_step(response: &Value, model: &str, has_tools: bool) -> AiResult<StepResponse> {
    if !response["error"].is_null() {
        return Err(AiError::InvalidResponse);
    }
    let steps = response["steps"]
        .as_array()
        .ok_or(AiError::InvalidResponse)?;
    let mut ids = HashSet::new();
    let tool_calls = steps
        .iter()
        .filter(|step| step["type"] == "function_call")
        .map(|step| {
            let id = step["id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or(AiError::InvalidResponse)?;
            let name = step["name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .ok_or(AiError::InvalidResponse)?;
            if !ids.insert(id) {
                return Err(AiError::InvalidResponse);
            }
            Ok(ToolCall {
                id: id.into(),
                name: name.into(),
                arguments: step["arguments"]
                    .as_object()
                    .ok_or(AiError::InvalidToolArguments)?
                    .clone(),
                result_id: None,
            })
        })
        .collect::<AiResult<Vec<_>>>()?;
    let text = output_text(response)?;
    let finish_reason = match response["status"].as_str() {
        Some("requires_action") if !tool_calls.is_empty() && has_tools => FinishReason::ToolCalls,
        Some("completed") if tool_calls.is_empty() && !text.is_empty() => FinishReason::Stop,
        _ => return Err(AiError::InvalidResponse),
    };
    Ok(StepResponse {
        text: (!text.is_empty()).then_some(text),
        reasoning: String::new(),
        usage: usage(response),
        model: Some(reported_model(response, model).into()),
        citations: citations(response),
        tool_calls,
        finish_reason,
        provider_content: Some(
            json!({"interaction_steps":steps,"executed_tools":search_results(response)}),
        ),
    })
}

fn search_results(response: &Value) -> Vec<ProviderToolResult> {
    let mut calls = HashMap::new();
    let mut results = Vec::new();
    for (index, step) in response["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        match step["type"].as_str() {
            Some("google_search_call") => {
                if let Some(id) = step["id"].as_str().filter(|id| !id.is_empty()) {
                    calls.insert(id, step["arguments"]["queries"].as_array());
                }
            }
            Some("google_search_result") => {
                let id = step["call_id"].as_str().filter(|id| !id.is_empty());
                let queries = id.and_then(|id| calls.get(id)).copied().flatten();
                let suggestions: Vec<_> = step["result"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|result| result["search_suggestions"].as_str())
                    .collect();
                results.push(ProviderToolResult {
                    index: index as u64,
                    kind: "google_search".into(),
                    id: id.map(str::to_owned),
                    status: step["is_error"].as_bool().map(|error| {
                        if error {
                            "failed".into()
                        } else {
                            "completed".into()
                        }
                    }),
                    output: None,
                    browser_results: None,
                    code_results: None,
                    search_results: Some(
                        json!({"queries":queries,"search_suggestions":suggestions}),
                    ),
                });
            }
            _ => {}
        }
    }
    results
}

fn citations(response: &Value) -> Vec<UrlCitation> {
    output_blocks(response)
        .filter(|block| block["type"] == "text")
        .flat_map(|block| UrlCitation::from_annotations(&block["annotations"]))
        .collect()
}

fn output_text(response: &Value) -> AiResult<String> {
    let mut text = String::new();
    for block in output_blocks(response).filter(|block| block["type"] == "text") {
        text.push_str(block["text"].as_str().ok_or(AiError::InvalidResponse)?);
    }
    Ok(text)
}

fn text_input(
    connection: &Connection,
    prompt: &AgentPrompt<'_>,
    history: &[ToolStep],
    model: &str,
) -> AiResult<Value> {
    if prompt.messages.is_empty() && prompt.attachments.is_empty() && history.is_empty() {
        return Ok(prompt.text.prompt.into());
    }
    let mut steps = Vec::with_capacity(prompt.messages.len() + 1);
    let mut messages = prompt.messages.iter();
    while let Some(message) = messages.next() {
        if let Some(replay) = &message.provider_replay
            && !message.tool_calls.is_empty()
        {
            let scope = connection.request_namespace(TOOL_REPLAY_SCOPE)?;
            let native = replay
                .gemini_interaction_steps(&scope, model)
                .ok_or(AiError::EndpointNotSupported)?;
            let result = messages.next().ok_or(AiError::EndpointNotSupported)?;
            if message.role != MessageRole::Assistant
                || !message.tool_results.is_empty()
                || !message.attachments.is_empty()
                || result.role != MessageRole::ToolResult
                || !result.content.is_empty()
                || !result.tool_calls.is_empty()
                || !result.attachments.is_empty()
                || result.provider_replay.is_some()
                || !matching_results(&message.tool_calls, &result.tool_results)
            {
                return Err(AiError::EndpointNotSupported);
            }
            steps.extend(native.iter().cloned());
            steps.extend(result.tool_results.iter().map(function_result));
            continue;
        }
        if !message.tool_calls.is_empty() || !message.tool_results.is_empty() {
            return Err(AiError::EndpointNotSupported);
        }
        if message.role == MessageRole::Assistant
            && message.attachments.is_empty()
            && let Some(replay) = &message.provider_replay
            && replay.replays_without_tool_calls()
            && let Some(native) = replay
                .gemini_interaction_steps(&connection.request_namespace(TOOL_REPLAY_SCOPE)?, model)
        {
            steps.extend(native.iter().cloned());
            continue;
        }
        let kind = match message.role {
            MessageRole::User => "user_input",
            MessageRole::Assistant if message.attachments.is_empty() => "model_output",
            _ => return Err(AiError::EndpointNotSupported),
        };
        steps.push(text_step(
            connection,
            kind,
            &message.content,
            &message.attachments,
        )?);
    }
    steps.push(text_step(
        connection,
        "user_input",
        prompt.text.prompt,
        prompt.attachments,
    )?);
    for round in history {
        let native = round
            .provider_content
            .as_ref()
            .and_then(|content| content["interaction_steps"].as_array())
            .ok_or(AiError::InvalidResponse)?;
        steps.extend(native.iter().cloned());
        steps.extend(round.results.iter().map(function_result));
    }
    Ok(steps.into())
}

fn matching_results(calls: &[ToolCall], results: &[ToolResult]) -> bool {
    calls.len() == results.len()
        && calls
            .iter()
            .zip(results)
            .all(|(call, result)| call.id == result.id && call.name == result.name)
}

fn function_result(result: &ToolResult) -> Value {
    json!({
        "type":"function_result","name":result.name,"call_id":result.id,
        "result":[{"type":"text","text":result.text()}],
    })
}

fn text_step(
    connection: &Connection,
    kind: &str,
    text: &str,
    attachments: &[Attachment],
) -> AiResult<Value> {
    let mut content = Vec::with_capacity(attachments.len() + 1);
    if !text.trim().is_empty() || attachments.is_empty() {
        content.push(json!({"type":"text","text":text}));
    }
    for attachment in attachments {
        let (kind, mime, bytes) = match attachment {
            Attachment::Image(image) => ("image", image.mime(), image.content()),
            Attachment::Document(document) if document.mime() == "application/pdf" => {
                ("document", document.mime(), document.content())
            }
            Attachment::Document(_) => return Err(AiError::EndpointNotSupported),
            Attachment::ProviderFile(file) => {
                let (mime, uri) = super::file_reference(connection, file)?;
                let kind = match mime {
                    "application/pdf" => "document",
                    "image/png" | "image/jpeg" | "image/webp" | "image/heic" | "image/heif" => {
                        "image"
                    }
                    _ => return Err(AiError::EndpointNotSupported),
                };
                content.push(json!({"type":kind,"mime_type":mime,"uri":uri.as_str()}));
                continue;
            }
        };
        content.push(json!({"type":kind,"mime_type":mime,"data":Str::to_base64(bytes)}));
    }
    Ok(json!({"type":kind,"content":content}))
}

pub(super) async fn interact(
    connection: &Connection,
    timeout: Duration,
    body: Value,
) -> AiResult<Value> {
    let result = post_interaction(connection, timeout, body).await?;
    if !result["error"].is_null()
        || result["status"]
            .as_str()
            .is_some_and(|status| status != "completed")
    {
        return Err(AiError::InvalidResponse);
    }
    Ok(result)
}

async fn post_interaction(
    connection: &Connection,
    timeout: Duration,
    body: Value,
) -> AiResult<Value> {
    validate(
        connection
            .request(Some(timeout))?
            .post("interactions", &body)
            .await,
    )?
    .json()
    .map_err(|_| AiError::InvalidResponse)
}

pub(super) fn output_blocks(data: &Value) -> impl Iterator<Item = &Value> {
    data["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|step| step["type"] == "model_output")
        .filter_map(|step| step["content"].as_array())
        .flatten()
}

pub(super) fn reported_model<'a>(data: &'a Value, requested: &'a str) -> &'a str {
    data["model"].as_str().unwrap_or(requested)
}

pub(super) fn usage(data: &Value) -> Usage {
    let usage = &data["usage"];
    Usage {
        prompt_tokens: usage["total_input_tokens"].as_u64(),
        completion_tokens: usage["total_output_tokens"].as_u64(),
        cache_read_input_tokens: usage["total_cached_tokens"].as_u64(),
        reasoning_tokens: usage["total_thought_tokens"].as_u64(),
        ..Usage::default()
    }
    .include_reasoning_output()
}
