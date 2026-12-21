//! 在宿主明确绑定的范围内核对 Webhook 元数据和申请人工重放。
use crate::{Block, Field};
use openrust::http::{HttpError, Request};
use serde_json::Value;

/// 由宿主为后台工具指定 Webhook 范围和数据库。表单不接受这两个参数。
pub trait WebhookScope: Send + Sync + 'static {
    const SCOPE: &'static str;
    const DATABASE: Option<&'static str> = None;
    const INBOUND_PATH: &'static str = "webhook-receipts";
    const OUTBOUND_PATH: &'static str = "webhook-deliveries";
    const INBOUND_PROFILES: &'static [&'static str] = &[];
    const OUTBOUND_ENDPOINTS: &'static [&'static str] = &[];
    const ENDPOINTS_PATH: &'static str = "webhook-endpoints";
}

const FIELDS: &[Field] = &[
    Field::new("operation", "操作")
        .options(&[("inspect", "查看记录"), ("replay", "申请重放")])
        .writable("required|string|in:inspect,replay"),
    Field::new("record", "记录编号").writable("required|string|max:128"),
    Field::new("reason", "重放原因").writable("nullable|string|max:512"),
];

fn request_fields(input: &Value) -> Result<(&str, &str), HttpError> {
    let operation = input["operation"]
        .as_str()
        .ok_or_else(|| openrust::abort(422))?;
    let id = input["record"]
        .as_str()
        .ok_or_else(|| openrust::abort(422))?;
    Ok((operation, id))
}

async fn replay_identity(
    request: &mut Request,
    input: &Value,
) -> Result<(String, String), HttpError> {
    let reason = input["reason"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
        .ok_or_else(|| openrust::abort(422))?;
    let user = openrust::auth::Auth::user(request)
        .await?
        .ok_or_else(|| openrust::abort(401))?;
    let actor = user.get_auth_identifier().to_string();
    Ok((format!("admin:{actor}"), reason.to_owned()))
}

fn details(title: &str, items: Vec<(String, String)>) -> Block {
    Block::Details {
        title: title.into(),
        items,
    }
}

#[cfg(feature = "webhook-client")]
pub(crate) mod inbound;
#[cfg(feature = "webhook-server")]
pub(crate) mod outbound;
