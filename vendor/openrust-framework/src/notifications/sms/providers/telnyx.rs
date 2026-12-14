use serde_json::{Value, json};
use url::Url;

use crate::notifications::{NotificationFuture, NotificationResult, delivery};

use super::{SmsDriver, SmsFailure, SmsMessage, endpoint, rejected, request, setting, unknown};

pub(super) struct Telnyx {
    endpoint: Url,
    key: Option<String>,
    from: Option<String>,
    messaging_profile_id: Option<String>,
}

impl Telnyx {
    pub(super) fn new(profile: &Value) -> NotificationResult<Self> {
        let mut endpoint = endpoint(profile, "https://api.telnyx.com")?;
        endpoint
            .path_segments_mut()
            .map_err(|_| delivery("Telnyx 端点无效。"))?
            .pop_if_empty()
            .extend(["v2", "messages"]);
        Ok(Self {
            endpoint,
            key: setting(profile, "key"),
            from: setting(profile, "from"),
            messaging_profile_id: setting(profile, "messaging_profile_id"),
        })
    }
}

impl SmsDriver for Telnyx {
    fn send(&self, mut message: SmsMessage) -> NotificationFuture<'_, NotificationResult<Value>> {
        Box::pin(async move {
            message.validate()?;
            if message.approved_template().is_some() {
                return Err(rejected("Telnyx 需要文本短信。", None));
            }
            let key = self
                .key
                .as_deref()
                .ok_or_else(|| rejected("Telnyx 未配置 API 密钥。", None))?;
            let from = message.from().or(self.from.as_deref());
            if from.is_none() && self.messaging_profile_id.is_none() {
                return Err(rejected("Telnyx 需要发送号码或消息配置 ID。", None));
            }
            if from.is_some_and(|value| value.is_empty() || value.chars().any(char::is_control)) {
                return Err(rejected("Telnyx 发送号码无效。", None));
            }
            let number = super::super::international_number(message.to())?;
            let mut body = json!({"to": format!("+{number}"), "text": message.content()});
            if let Some(from) = from {
                body["from"] = json!(from);
            }
            if let Some(profile) = &self.messaging_profile_id {
                body["messaging_profile_id"] = json!(profile);
            }
            message.ensure_id();
            let id = http::HeaderValue::from_str(message.id().expect("短信 ID 已生成"))
                .map_err(|_| rejected("短信消息 ID 无效。", None))?;
            let response = request()?
                .with_token(key)
                .with_header(http::HeaderName::from_static("idempotency-key"), id)
                .as_json()
                .post(self.endpoint.as_str(), &body)
                .await;
            if let Ok(response) = &response {
                let status = response.status().as_u16();
                #[cfg(feature = "opentelemetry")]
                if !response.status().is_success() {
                    crate::foundation::observability::notification_rejected("Telnyx", status);
                }
                let pending = status == 409
                    && response.json::<Value>().is_ok_and(|body| {
                        body["errors"].as_array().is_some_and(|errors| {
                            errors.iter().any(|error| error["code"] == "10036")
                        })
                    });
                if pending || status == 429 {
                    return Err(delivery(SmsFailure::not_accepted_retryable(
                        Some(if pending { "10036" } else { "429" }),
                        "Telnyx 请求可用同一消息 ID 重试。",
                    )));
                }
            }
            let payload = super::response(response)?;
            if payload
                .pointer("/data/id")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
            {
                return Err(unknown("Telnyx 未确认短信提交。"));
            }
            Ok(payload)
        })
    }
}
