use openrust_ai::TextEndpoint;
use serde_json::{Map, Value, json};

const UNSUPPORTED: &str = "Gemini 跨协议计数仅支持内联文本消息和系统指令";

pub(super) fn request(
    data: Map<String, Value>,
    inbound: TextEndpoint,
) -> Result<Value, &'static str> {
    let responses = inbound == TextEndpoint::CountResponseTokens;
    let (messages, system) = if responses {
        ("input", "instructions")
    } else {
        ("messages", "system")
    };
    if data.iter().any(|(key, value)| {
        !value.is_null() && !matches!(key.as_str(), "model") && key != messages && key != system
    }) {
        return Err(UNSUPPORTED);
    }
    let content = data.get(messages).ok_or(UNSUPPORTED)?;
    let contents = if responses && content.is_string() {
        vec![json!({"role":"user","parts":[{"text":content}]})]
    } else {
        content
            .as_array()
            .filter(|items| !items.is_empty())
            .ok_or(UNSUPPORTED)?
            .iter()
            .map(|message| {
                if message.as_object().is_none_or(|fields| {
                    fields
                        .keys()
                        .any(|key| !matches!(key.as_str(), "type" | "role" | "content"))
                }) || !matches!(message["type"].as_str(), None | Some("message"))
                {
                    return Err(UNSUPPORTED);
                }
                let role = match message["role"].as_str() {
                    Some("user") => "user",
                    Some("assistant") => "model",
                    _ => return Err(UNSUPPORTED),
                };
                Ok(json!({"role":role,"parts":parts(&message["content"])?}))
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    let mut config = json!({"contents":contents});
    if let Some(instructions) = data.get(system).filter(|value| !value.is_null()) {
        config["systemInstruction"] = json!({"parts":parts(instructions)?});
    }
    Ok(json!({"model":data["model"],"generateContentRequest":config}))
}

fn parts(content: &Value) -> Result<Vec<Value>, &'static str> {
    if content.is_string() {
        return Ok(vec![json!({"text":content})]);
    }
    content
        .as_array()
        .filter(|parts| !parts.is_empty())
        .ok_or(UNSUPPORTED)?
        .iter()
        .map(|part| {
            if !matches!(
                part["type"].as_str(),
                Some("text" | "input_text" | "output_text")
            ) || part.as_object().is_none_or(|fields| fields.len() != 2)
            {
                return Err(UNSUPPORTED);
            }
            let text = part["text"].as_str().ok_or(UNSUPPORTED)?;
            Ok(json!({"text":text}))
        })
        .collect()
}
