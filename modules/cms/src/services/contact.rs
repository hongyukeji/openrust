use openrust::{http::HttpError, support::facades::Lang, validation::valid_email};
use openrust_admin::Block;
use serde_json::{Value, json};

// 只从明确选用联系方式版式的修订读取三个公开值。其余自定义字段不进入模板。
pub(super) fn projection(snapshot: &Value) -> Result<Value, HttpError> {
    if snapshot["page_layout"] != "contact" {
        return Ok(Value::Null);
    }
    // Blade 严格检查数组键，缺省项也必须显式传入。
    let mut result = json!({"email": null, "phone": null, "address": null});
    let attributes = snapshot["attributes"]
        .as_array()
        .ok_or_else(|| openrust::abort(409))?;
    for (index, field) in attributes.iter().enumerate() {
        let Some(handle @ ("email" | "phone" | "address")) = field["handle"].as_str() else {
            continue;
        };
        let value = field["field_value"]
            .as_str()
            .ok_or_else(|| openrust::abort(409))?;
        let valid = match handle {
            // 地址作为单个收件人使用，不允许参数、片段和编码的控制字符。
            "email" => {
                value.len() <= 254
                    && valid_email(value)
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"@._+-".contains(&b))
            }
            "phone" => {
                let digits = value.strip_prefix('+').unwrap_or(value);
                (3..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
            }
            _ => {
                !value.trim().is_empty()
                    && value.chars().count() <= 500
                    && !value.chars().any(char::is_control)
            }
        };
        if !valid {
            return Err(super::invalid(
                "entries",
                &format!("attributes.{index}.field_value"),
                handle,
            ));
        }
        result[handle] = json!(value);
    }
    if result["email"].is_null() && result["phone"].is_null() && result["address"].is_null() {
        return Err(super::invalid("entries", "attributes", "contact"));
    }
    Ok(result)
}

pub(super) fn preview(snapshot: &Value) -> Result<Option<Block>, HttpError> {
    let values = projection(snapshot)?;
    if values.is_null() {
        return Ok(None);
    }
    let label = |key: &str| {
        Lang::get(
            &format!("cms::admin.entries.contact.{key}"),
            &Default::default(),
            None,
        )
    };
    let mut items = Vec::new();
    for (key, scheme) in [("email", "mailto:"), ("phone", "tel:"), ("address", "")] {
        if let Some(value) = values[key].as_str() {
            items.push((label(key)?, format!("{scheme}{value}")));
        }
    }
    Ok(Some(Block::Details {
        title: label("title")?,
        items,
    }))
}
