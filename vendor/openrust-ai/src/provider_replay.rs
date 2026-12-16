use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct ProviderReplay {
    scope: String,
    model: String,
    content: ReplayContent,
}

#[derive(Clone, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ReplayContent {
    ChatReasoning(String),
    ChatSignedTurn {
        token: String,
        reasoning: Option<String>,
    },
    OllamaThinking(String),
    ResponsesItems(Vec<Value>),
    #[cfg(feature = "bedrock")]
    BedrockBlocks(Vec<Value>),
    AnthropicBlocks(Vec<Value>),
    GeminiContent(Value),
    GeminiInteractionSteps(Vec<Value>),
}

impl fmt::Debug for ProviderReplay {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProviderReplay")
            .finish_non_exhaustive()
    }
}

impl ProviderReplay {
    pub(crate) fn capture(
        scope: Option<&str>,
        model: &str,
        content: Option<&Value>,
        has_tool_calls: bool,
    ) -> Option<Self> {
        let scope = scope?;
        if model.is_empty() {
            return None;
        }
        let source = content?;
        let content = if let Some(token) = source[crate::CHAT_REASONING_REPLAY].as_str() {
            ReplayContent::ChatSignedTurn {
                token: token.into(),
                reasoning: source["reasoning_content"].as_str().map(str::to_owned),
            }
        } else if let Some(reasoning) = source.get("reasoning_content").and_then(Value::as_str) {
            if reasoning.is_empty() {
                return None;
            }
            ReplayContent::ChatReasoning(reasoning.to_owned())
        } else if let Some(thinking) = source.get("ollama_thinking").and_then(Value::as_str) {
            ReplayContent::OllamaThinking(thinking.to_owned())
        } else if let Some(items) = source.get("responses_items").and_then(Value::as_array) {
            ReplayContent::ResponsesItems(items.clone())
        } else if let Some(blocks) = source.get("bedrock_blocks").and_then(Value::as_array) {
            #[cfg(feature = "bedrock")]
            {
                ReplayContent::BedrockBlocks(blocks.clone())
            }
            #[cfg(not(feature = "bedrock"))]
            {
                let _ = blocks;
                return None;
            }
        } else if let Some(steps) = source.get("interaction_steps").and_then(Value::as_array) {
            ReplayContent::GeminiInteractionSteps(steps.clone())
        } else if let Some(blocks) = source
            .as_array()
            .filter(|blocks| anthropic_replayable(blocks))
        {
            ReplayContent::AnthropicBlocks(blocks.clone())
        } else {
            let parts = source
                .get("parts")
                .and_then(Value::as_array)
                .filter(|parts| gemini_replayable(parts))?;
            ReplayContent::GeminiContent(serde_json::json!({"role":"model","parts":parts}))
        };
        let replay = Self {
            scope: scope.into(),
            model: model.into(),
            content,
        };
        (has_tool_calls || replay.replays_without_tool_calls()).then_some(replay)
    }

    pub(crate) fn replays_without_tool_calls(&self) -> bool {
        match &self.content {
            ReplayContent::ChatReasoning(_) => true,
            ReplayContent::AnthropicBlocks(blocks) => {
                !blocks.iter().any(|block| block["type"] == "tool_use")
            }
            ReplayContent::ResponsesItems(items) => {
                !items.iter().any(|item| item["type"] == "function_call")
            }
            ReplayContent::GeminiInteractionSteps(steps) => {
                gemini_interaction_text_replayable(steps)
            }
            ReplayContent::GeminiContent(content) => {
                content["parts"].as_array().is_some_and(|parts| {
                    parts.iter().all(|part| part.get("functionCall").is_none())
                        && parts.iter().any(gemini_signed_part)
                })
            }
            _ => false,
        }
    }

    fn for_scope(&self, scope: &str, model: &str) -> Option<&ReplayContent> {
        (self.scope == scope && self.model == model).then_some(&self.content)
    }

    pub(crate) fn chat_reasoning(&self, scope: &str, model: &str) -> Option<&str> {
        match self.for_scope(scope, model)? {
            ReplayContent::ChatReasoning(reasoning) => Some(reasoning),
            ReplayContent::ChatSignedTurn { reasoning, .. } => reasoning.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn chat_signed_turn(&self, scope: &str, model: &str) -> Option<&str> {
        match self.for_scope(scope, model)? {
            ReplayContent::ChatSignedTurn { token, .. } => Some(token),
            _ => None,
        }
    }

    pub(crate) fn responses_items(&self, scope: &str, model: &str) -> Option<&[Value]> {
        match self.for_scope(scope, model)? {
            ReplayContent::ResponsesItems(items) => Some(items),
            _ => None,
        }
    }

    #[cfg(feature = "bedrock")]
    pub(crate) fn bedrock_blocks(&self, scope: &str, model: &str) -> Option<&[Value]> {
        match self.for_scope(scope, model)? {
            ReplayContent::BedrockBlocks(blocks) => Some(blocks),
            _ => None,
        }
    }

    pub(crate) fn ollama_thinking(&self, scope: &str, model: &str) -> Option<&str> {
        match self.for_scope(scope, model)? {
            ReplayContent::OllamaThinking(thinking) => Some(thinking),
            _ => None,
        }
    }

    pub(crate) fn anthropic_blocks(&self, scope: &str, model: &str) -> Option<&[Value]> {
        match self.for_scope(scope, model)? {
            ReplayContent::AnthropicBlocks(blocks) => Some(blocks),
            _ => None,
        }
    }

    pub(crate) fn gemini_content(&self, scope: &str, model: &str) -> Option<&Value> {
        match self.for_scope(scope, model)? {
            ReplayContent::GeminiContent(content) => Some(content),
            _ => None,
        }
    }

    pub(crate) fn gemini_interaction_steps(&self, scope: &str, model: &str) -> Option<&[Value]> {
        match self.for_scope(scope, model)? {
            ReplayContent::GeminiInteractionSteps(steps) => Some(steps),
            _ => None,
        }
    }
}

fn gemini_interaction_text_replayable(steps: &[Value]) -> bool {
    steps.iter().any(|step| {
        step["type"] == "thought"
            && step["signature"]
                .as_str()
                .is_some_and(|signature| !signature.is_empty())
    }) && steps.iter().all(|step| match step["type"].as_str() {
        Some("thought") => true,
        Some("model_output") => step["content"]
            .as_array()
            .is_some_and(|content| content.iter().all(|part| part["type"] == "text")),
        _ => false,
    })
}

fn anthropic_replayable(blocks: &[Value]) -> bool {
    blocks.iter().any(|block| match block["type"].as_str() {
        Some("thinking") => block["signature"]
            .as_str()
            .is_some_and(|value| !value.is_empty()),
        Some("redacted_thinking") => block["data"]
            .as_str()
            .is_some_and(|value| !value.is_empty()),
        _ => false,
    }) && blocks.iter().all(|block| match block["type"].as_str() {
        Some("text" | "tool_use" | "thinking" | "redacted_thinking" | "web_search_tool_result") => {
            true
        }
        Some("server_tool_use") => block["name"] == "web_search",
        _ => false,
    })
}

fn gemini_signed_part(part: &Value) -> bool {
    part["thoughtSignature"]
        .as_str()
        .is_some_and(|signature| !signature.is_empty())
}

fn gemini_replayable(parts: &[Value]) -> bool {
    parts
        .iter()
        .any(|part| part.get("functionCall").is_some() || gemini_signed_part(part))
        && parts.iter().all(|part| {
            part.as_object().is_some_and(|fields| {
                fields.keys().all(|key| {
                    matches!(
                        key.as_str(),
                        "text" | "functionCall" | "thought" | "thoughtSignature"
                    )
                })
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn provider_replay_omits_native_media_blocks() {
        let anthropic = json!([
            {"type":"thinking","thinking":"example","signature":"fixture"},
            {"type":"tool_use","id":"call","name":"lookup","input":{}},
            {"type":"image","source":{"type":"base64","data":"AA=="}}
        ]);
        let gemini = json!({"parts":[
            {"functionCall":{"name":"lookup","args":{}},"thoughtSignature":"fixture"},
            {"inlineData":{"mimeType":"image/png","data":"AA=="}}
        ]});
        for content in [&anthropic, &gemini] {
            assert!(ProviderReplay::capture(Some("scope"), "model", Some(content), true).is_none());
        }
    }
}
