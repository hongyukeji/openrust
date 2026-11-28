use openrust::support::Str;
use openrust_ai::{DocumentAttachment, ImageAttachment, TextEndpoint};
use serde_json::{Map, Value, json};

const UNSUPPORTED: &str = "Gemini 跨协议计数仅支持内联文本、图片、PDF 和系统指令";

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
                Ok(json!({"role":role,"parts":parts(&message["content"], (role == "user").then_some(inbound))?}))
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    let mut config = json!({"contents":contents});
    if let Some(instructions) = data.get(system).filter(|value| !value.is_null()) {
        config["systemInstruction"] = json!({"parts":parts(instructions, None)?});
    }
    Ok(json!({"model":data["model"],"generateContentRequest":config}))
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
        .map(|part| {
            if let Some(inbound) = media
                && let Some(media) = inline_media(part, inbound)?
            {
                return Ok(media);
            }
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

fn inline_media(part: &Value, inbound: TextEndpoint) -> Result<Option<Value>, &'static str> {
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
        (TextEndpoint::CountMessageTokens, Some("image" | "document")) => {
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
                &["type", "source"],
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
    Ok(Some(json!({"inlineData":{"mimeType":mime,"data":encoded}})))
}

fn data_uri(value: &Value) -> Result<(&str, &str), &'static str> {
    value
        .as_str()
        .and_then(|data| data.strip_prefix("data:"))
        .and_then(|data| data.split_once(";base64,"))
        .ok_or(UNSUPPORTED)
}
