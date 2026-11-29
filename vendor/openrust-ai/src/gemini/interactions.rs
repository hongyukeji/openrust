use std::time::Duration;

use serde_json::{Value, json};

use crate::{
    AgentPrompt, AgentResponse, AiError, AiResult, FinishReason, Usage, connection::Connection,
    text::validate,
};

pub(super) async fn generate_text(
    connection: &Connection,
    prompt: &AgentPrompt<'_>,
) -> AiResult<AgentResponse> {
    if !prompt.messages.is_empty()
        || !prompt.attachments.is_empty()
        || prompt.tool_choice.is_some()
        || prompt
            .provider_options
            .is_some_and(|options| !options.is_empty())
    {
        return Err(AiError::EndpointNotSupported);
    }
    let model = super::validated_model_id(prompt.text.model)?;
    let mut body = json!({"model": model, "input": prompt.text.prompt, "store": false});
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
