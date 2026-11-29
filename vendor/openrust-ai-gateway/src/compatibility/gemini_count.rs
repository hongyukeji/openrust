use std::collections::HashMap;

use openrust::support::Str;
use openrust_ai::{DocumentAttachment, ImageAttachment, TextEndpoint};
use serde_json::{Map, Value, json};

use super::tools::{ToolHistory, allowed_fields, arguments, tool_definition, tool_id, tool_name};

const UNSUPPORTED: &str = "Gemini 跨协议计数仅支持内联内容及客户端函数";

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
        !value.is_null()
            && !matches!(key.as_str(), "model" | "tools")
            && key != messages
            && key != system
    }) {
        return Err(UNSUPPORTED);
    }
    let content = data.get(messages).ok_or(UNSUPPORTED)?;
    let mut history = Functions::default();
    let mut contents = if responses && content.is_string() {
        vec![json!({"role":"user","parts":[{"text":content}]})]
    } else {
        content
            .as_array()
            .filter(|items| !items.is_empty())
            .ok_or(UNSUPPORTED)?
            .iter()
            .map(|message| {
                if responses {
                    let function = match message["type"].as_str() {
                        Some("function_call") => Some(("model", history.call(message, true)?)),
                        Some("function_call_output") => {
                            Some(("user", history.result(message, true)?))
                        }
                        _ => None,
                    };
                    if let Some((role, part)) = function {
                        return Ok(json!({"role":role,"parts":[part]}));
                    }
                }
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
                let content = &message["content"];
                let media = (role == "user").then_some(inbound);
                let parts = if !responses && let Some(blocks) = content.as_array() {
                    blocks
                        .iter()
                        .map(|block| match (role, block["type"].as_str()) {
                            ("model", Some("tool_use")) => history.call(block, false),
                            ("user", Some("tool_result")) => history.result(block, false),
                            _ => part(block, media),
                        })
                        .collect::<Result<Vec<_>, _>>()?
                } else {
                    parts(content, media)?
                };
                if parts.is_empty() {
                    return Err(UNSUPPORTED);
                }
                Ok(json!({"role":role,"parts":parts}))
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    if responses {
        contents = group_function_parts(contents);
    }
    let mut config = json!({"contents":contents});
    if let Some(tools) = data.get("tools").filter(|tools| !tools.is_null()) {
        let declarations = tools
            .as_array()
            .ok_or(UNSUPPORTED)?
            .iter()
            .map(|tool| {
                let definition = tool_definition(tool, responses)?;
                let schema = if responses {
                    "input_schema"
                } else {
                    "parameters"
                };
                let mut declaration =
                    json!({"name":definition["name"], "parametersJsonSchema":definition[schema]});
                if let Some(description) = definition.get("description") {
                    declaration["description"] = description.clone();
                }
                Ok(declaration)
            })
            .collect::<Result<Vec<_>, &'static str>>()?;
        if !declarations.is_empty() {
            config["tools"] = json!([{"functionDeclarations":declarations}]);
        }
    }
    if let Some(instructions) = data.get(system).filter(|value| !value.is_null()) {
        config["systemInstruction"] = json!({"parts":parts(instructions, None)?});
    }
    Ok(json!({"model":data["model"],"generateContentRequest":config}))
}

fn group_function_parts(contents: Vec<Value>) -> Vec<Value> {
    let mut grouped: Vec<Value> = Vec::with_capacity(contents.len());
    for mut content in contents {
        let role = content["role"].as_str();
        let function = match role {
            Some("model") => "functionCall",
            Some("user") => "functionResponse",
            _ => unreachable!("只转换 user 与 model 消息"),
        };
        if content["parts"][0].get(function).is_some()
            && let Some(previous) = grouped.last_mut()
            && previous["role"].as_str() == role
            && previous["parts"][0].get(function).is_some()
        {
            previous["parts"]
                .as_array_mut()
                .expect("已转换的条目数组")
                .push(content["parts"][0].take());
        } else {
            grouped.push(content);
        }
    }
    grouped
}

fn parts(content: &Value, media: Option<TextEndpoint>) -> Result<Vec<Value>, &'static str> {
    if content.is_string() {
        return Ok(vec![json!({"text":content})]);
    }
    content
        .as_array()
        .filter(|parts| !parts.is_empty())
        .ok_or(UNSUPPORTED)?
        .iter()
        .map(|value| part(value, media))
        .collect()
}

fn part(part: &Value, media: Option<TextEndpoint>) -> Result<Value, &'static str> {
    if let Some(inbound) = media
        && let Some(media) = inline_media(part, inbound)?
    {
        return Ok(media);
    }
    if !matches!(
        part["type"].as_str(),
        Some("text" | "input_text" | "output_text")
    ) || !allowed_fields(part, &["type", "text"])
    {
        return Err(UNSUPPORTED);
    }
    Ok(json!({"text":part["text"].as_str().ok_or(UNSUPPORTED)?}))
}

#[derive(Default)]
struct Functions<'a> {
    history: ToolHistory<'a>,
    names: HashMap<&'a str, &'a str>,
}

impl<'a> Functions<'a> {
    fn call(&mut self, item: &'a Value, responses: bool) -> Result<Value, &'static str> {
        let (id, args) = if responses {
            if !allowed_fields(
                item,
                &["type", "call_id", "name", "arguments", "id", "status"],
            ) || !matches!(item["status"].as_str(), None | Some("completed"))
            {
                return Err(UNSUPPORTED);
            }
            (
                &item["call_id"],
                arguments(&item["arguments"]).ok_or(UNSUPPORTED)?,
            )
        } else {
            if !allowed_fields(item, &["type", "id", "name", "input"]) || !item["input"].is_object()
            {
                return Err(UNSUPPORTED);
            }
            (&item["id"], item["input"].clone())
        };
        let id = tool_id(id).ok_or(UNSUPPORTED)?;
        let name = tool_name(&item["name"]).ok_or(UNSUPPORTED)?;
        self.history.call(id)?;
        self.names.insert(id, name);
        Ok(json!({"functionCall":{"name":name,"id":id,"args":args}}))
    }

    fn result(&mut self, item: &Value, responses: bool) -> Result<Value, &'static str> {
        let (id, output, key) = if responses {
            if !allowed_fields(item, &["type", "call_id", "output", "id", "status"])
                || !matches!(item["status"].as_str(), None | Some("completed"))
            {
                return Err(UNSUPPORTED);
            }
            (
                &item["call_id"],
                item["output"].as_str().ok_or(UNSUPPORTED)?.to_owned(),
                "output",
            )
        } else {
            if !allowed_fields(item, &["type", "tool_use_id", "content", "is_error"])
                || !(item["is_error"].is_null() || item["is_error"].is_boolean())
            {
                return Err(UNSUPPORTED);
            }
            let output = match &item["content"] {
                Value::Null => String::new(),
                Value::String(output) => output.clone(),
                content => parts(content, None)?
                    .iter()
                    .map(|part| part["text"].as_str().expect("仅转换文本"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            };
            (
                &item["tool_use_id"],
                output,
                if item["is_error"] == true {
                    "error"
                } else {
                    "output"
                },
            )
        };
        let id = tool_id(id).ok_or(UNSUPPORTED)?;
        self.history.result(id)?;
        let name = self.names.remove(id).ok_or(UNSUPPORTED)?;
        Ok(json!({"functionResponse":{"name":name,"id":id,"response":{(key):output}}}))
    }
}

pub(crate) fn valid_responses_inline_media(part: &Value) -> bool {
    inline_media(part, TextEndpoint::CountResponseTokens).is_ok_and(|media| media.is_some())
}

fn inline_media(part: &Value, inbound: TextEndpoint) -> Result<Option<Value>, &'static str> {
    Ok(validated_inline_media(part, inbound)?
        .map(|(mime, data)| json!({"inlineData":{"mimeType":mime,"data":data}})))
}

pub(super) fn validated_inline_media(
    part: &Value,
    inbound: TextEndpoint,
) -> Result<Option<(&str, &str)>, &'static str> {
    let (mime, encoded, image, fields): (_, _, _, &[&str]) = match (inbound, part["type"].as_str())
    {
        (TextEndpoint::CountResponseTokens, Some("input_image")) => {
            let (mime, data) = data_uri(&part["image_url"])?;
            (mime, data, true, &["type", "image_url"])
        }
        (TextEndpoint::CountResponseTokens, Some("input_file")) => {
            let (mime, data) = data_uri(&part["file_data"])?;
            (mime, data, false, &["type", "file_data", "filename"])
        }
        (TextEndpoint::CountMessageTokens | TextEndpoint::Messages, Some("image" | "document")) => {
            let source = &part["source"];
            if source["type"] != "base64"
                || source.as_object().is_none_or(|fields| fields.len() != 3)
            {
                return Err(UNSUPPORTED);
            }
            (
                source["media_type"].as_str().ok_or(UNSUPPORTED)?,
                source["data"].as_str().ok_or(UNSUPPORTED)?,
                part["type"] == "image",
                if inbound == TextEndpoint::Messages && part["type"] == "document" {
                    &["type", "source", "title"]
                } else {
                    &["type", "source"]
                },
            )
        }
        _ => return Ok(None),
    };
    if part.as_object().is_none_or(|object| {
        object
            .iter()
            .any(|(name, value)| !value.is_null() && !fields.contains(&name.as_str()))
    }) {
        return Err(UNSUPPORTED);
    }
    let bytes = Str::from_base64(encoded).map_err(|_| UNSUPPORTED)?;
    if image {
        let attachment = ImageAttachment::from_bytes(bytes).map_err(|_| UNSUPPORTED)?;
        if attachment.mime() != mime {
            return Err(UNSUPPORTED);
        }
    } else {
        if mime != "application/pdf" {
            return Err(UNSUPPORTED);
        }
        let filename = part["filename"].as_str().unwrap_or("attachment.pdf");
        let attachment =
            DocumentAttachment::from_bytes(filename, bytes).map_err(|_| UNSUPPORTED)?;
        if attachment.mime() != mime {
            return Err(UNSUPPORTED);
        }
    }
    Ok(Some((mime, encoded)))
}

fn data_uri(value: &Value) -> Result<(&str, &str), &'static str> {
    value
        .as_str()
        .and_then(|data| data.strip_prefix("data:"))
        .and_then(|data| data.split_once(";base64,"))
        .ok_or(UNSUPPORTED)
}
