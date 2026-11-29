use std::time::Duration;

use openrust::support::Str;
use serde_json::{Value, json};

use crate::{
    AgentPrompt, AgentResponse, AiError, AiResult, Attachment, FinishReason, MessageRole, Usage,
    connection::Connection, text::validate,
};

pub(super) async fn generate_text(
    connection: &Connection,
    prompt: &AgentPrompt<'_>,
) -> AiResult<AgentResponse> {
    if prompt.tool_choice.is_some()
        || prompt
            .provider_options
            .is_some_and(|options| !options.is_empty())
    {
        return Err(AiError::EndpointNotSupported);
    }
    let model = super::validated_model_id(prompt.text.model)?;
    let mut body = json!({"model": model, "input": text_input(prompt)?, "store": false});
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
    if !generation.is_empty() {
        body["generation_config"] = generation.into();
    }
    if let Some(output) = &prompt.structured_output {
        body["response_format"] = json!({
            "type": "text", "mime_type": "application/json", "schema": output.object_schema()
        });
    }
    let response = interact(
        connection,
        prompt.text.timeout.unwrap_or(Duration::from_secs(60)),
        body,
    )
    .await?;
    if response["status"] != "completed" {
        return Err(AiError::InvalidResponse);
    }
    let mut text = String::new();
    for block in output_blocks(&response).filter(|block| block["type"] == "text") {
        text.push_str(block["text"].as_str().ok_or(AiError::InvalidResponse)?);
    }
    if text.is_empty() {
        return Err(AiError::InvalidResponse);
    }
    Ok(AgentResponse {
        text,
        reasoning: String::new(),
        usage: usage(&response),
        provider: connection.name().into(),
        model: reported_model(&response, model).into(),
        citations: Vec::new(),
        tool_calls: Vec::new(),
        tool_results: Vec::new(),
        steps: Vec::new(),
    }
    .with_step(FinishReason::Stop))
}

fn text_input(prompt: &AgentPrompt<'_>) -> AiResult<Value> {
    if prompt.messages.is_empty() && prompt.attachments.is_empty() {
        return Ok(prompt.text.prompt.into());
    }
    let mut steps = Vec::with_capacity(prompt.messages.len() + 1);
    for message in prompt.messages {
        if !message.tool_calls.is_empty()
            || !message.tool_results.is_empty()
            || message.provider_replay.is_some()
        {
            return Err(AiError::EndpointNotSupported);
        }
        let kind = match message.role {
            MessageRole::User => "user_input",
            MessageRole::Assistant if message.attachments.is_empty() => "model_output",
            _ => return Err(AiError::EndpointNotSupported),
        };
        steps.push(text_step(kind, &message.content, &message.attachments)?);
    }
    steps.push(text_step(
        "user_input",
        prompt.text.prompt,
        prompt.attachments,
    )?);
    Ok(steps.into())
}

fn text_step(kind: &str, text: &str, attachments: &[Attachment]) -> AiResult<Value> {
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
    let result: Value = validate(
        connection
            .request(Some(timeout))?
            .post("interactions", &body)
            .await,
    )?
    .json()
    .map_err(|_| AiError::InvalidResponse)?;
    if !result["error"].is_null()
        || result["status"]
            .as_str()
            .is_some_and(|status| status != "completed")
    {
        return Err(AiError::InvalidResponse);
    }
    Ok(result)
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
