// 源自 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。
use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::sync::LazyLock;
use std::time::{Duration, UNIX_EPOCH};

use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode};
use futures_util::future::BoxFuture;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Message;
use crate::queue::{__queueable::ModelRows, Attempt, Job, JobOptions, Queueable};
use crate::{
    Result,
    support::facades::{Config, Crypt, Http},
};
use aws_lc_rs::hmac;

pub trait Action: Serialize + DeserializeOwned + Send + 'static {
    const NAME: &'static str;

    #[must_use]
    fn options() -> JobOptions {
        JobOptions::new()
    }

    fn handle(self, interaction: &Interaction) -> impl Future<Output = Result<()>> + Send;
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Interaction {
    user_id: String,
    team_id: Option<String>,
    channel_id: String,
    message_ts: String,
    response_url: Option<String>,
    selected_user: Option<String>,
    selected_conversation: Option<String>,
}

impl Interaction {
    #[must_use]
    pub fn user_id(&self) -> &str {
        &self.user_id
    }

    #[must_use]
    pub fn team_id(&self) -> Option<&str> {
        self.team_id.as_deref()
    }

    #[must_use]
    pub fn channel_id(&self) -> &str {
        &self.channel_id
    }

    #[must_use]
    pub fn message_ts(&self) -> &str {
        &self.message_ts
    }

    #[must_use]
    pub fn selected_user(&self) -> Option<&str> {
        self.selected_user.as_deref()
    }

    #[must_use]
    pub fn selected_conversation(&self) -> Option<&str> {
        self.selected_conversation.as_deref()
    }

    pub async fn reply(&self, message: impl Into<Message>) -> Result<()> {
        let message = message.into();
        message.check()?;
        let mut body = message.to_json();
        body.insert("response_type".into(), "ephemeral".into());
        body.insert("replace_original".into(), false.into());
        self.respond(body.into()).await
    }

    pub async fn update(&self, message: impl Into<Message>) -> Result<()> {
        let message = message.into();
        message.check()?;
        let mut body = message.to_json();
        body.insert("replace_original".into(), true.into());
        self.respond(body.into()).await
    }

    pub async fn delete(&self) -> Result<()> {
        self.respond(json!({"delete_original": true})).await
    }

    async fn respond(&self, body: Value) -> Result<()> {
        let url = self
            .response_url
            .as_deref()
            .filter(|url| crate::notifications::channels::secure_endpoint(url).unwrap_or(false))
            .ok_or_else(|| crate::fail("Slack 交互缺少有效的回复地址"))?;
        let response = Http::pending_request()?
            .as_json()
            .redact_url()
            .redact_payload()
            .without_redirecting()
            .timeout(super::request_timeout()?)
            .max_response_bytes(1024 * 1024)
            .post(url, &body)
            .await
            .map_err(|_| crate::fail("无法发送 Slack 交互回复"))?;
        if !response.successful() {
            return Err(crate::fail(format!(
                "Slack 交互回复失败，HTTP {}",
                response.status().as_u16()
            )));
        }
        Ok(())
    }
}

impl fmt::Debug for Interaction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Interaction")
            .field("user_id", &self.user_id)
            .field("team_id", &self.team_id)
            .field("channel_id", &self.channel_id)
            .field("message_ts", &self.message_ts)
            .field("selected_user", &self.selected_user)
            .field("selected_conversation", &self.selected_conversation)
            .finish_non_exhaustive()
    }
}

pub async fn interactions(headers: HeaderMap, body: Bytes) -> Result<StatusCode> {
    let config = Config::get("services.slack.signing_secret")?;
    let secret = config
        .as_ref()
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| crate::fail("Slack 交互需要配置 SLACK_SIGNING_SECRET"))?;
    verify(secret, &headers, &body)?;

    #[derive(Deserialize)]
    struct Form {
        payload: String,
    }
    let form: Form = serde_urlencoded::from_bytes(&body).map_err(|_| malformed())?;
    let payload: Payload = serde_json::from_str(&form.payload).map_err(|_| malformed())?;
    let dispatch = payload
        .into_action()?
        .and_then(|(registration, value, interaction)| {
            (registration.dispatch)(&value, interaction)
        });
    if let Some(dispatch) = dispatch {
        dispatch.await?;
    }

    Ok(StatusCode::OK)
}

fn malformed() -> crate::Error {
    crate::abort_with(400, "Slack 交互载荷格式无效")
}

fn verify(secret: &str, headers: &HeaderMap, body: &[u8]) -> Result<()> {
    let unsigned = || crate::abort_with(401, "Slack 请求签名无效");
    let header = |name| headers.get(name).and_then(|value| value.to_str().ok());
    let timestamp = header("x-slack-request-timestamp").ok_or_else(unsigned)?;
    let seconds: u64 = timestamp.parse().map_err(|_| unsigned())?;
    let now = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    if now.abs_diff(Duration::from_secs(seconds)) > Duration::from_secs(5 * 60) {
        return Err(crate::abort_with(401, "Slack 请求时间偏差超过五分钟"));
    }
    let signature = header("x-slack-signature")
        .and_then(|signature| signature.strip_prefix("v0="))
        .ok_or_else(unsigned)?;
    let prefix = format!("v0:{timestamp}:");

    if signature.len() != 64 || !signature.is_ascii() {
        return Err(unsigned());
    }
    let mut digest = [0u8; 32];
    for (i, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&signature[i * 2..i * 2 + 2], 16).map_err(|_| unsigned())?;
    }
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    hmac::verify(&key, &[prefix.as_bytes(), body].concat(), &digest).map_err(|_| unsigned())
}

#[derive(Deserialize)]
struct Payload {
    #[serde(rename = "type")]
    kind: String,
    user: Id,
    team: Option<Id>,
    container: Option<Container>,
    response_url: Option<String>,
    #[serde(default)]
    actions: Vec<Used>,
}

#[derive(Deserialize)]
struct Id {
    id: String,
    team_id: Option<String>,
}

#[derive(Deserialize)]
struct Container {
    channel_id: Option<String>,
    message_ts: Option<String>,
}

#[derive(Deserialize)]
struct Used {
    #[serde(rename = "type")]
    kind: String,
    action_id: String,
    value: Option<String>,
    selected_option: Option<Picked>,
    selected_user: Option<String>,
    selected_conversation: Option<String>,
}

#[derive(Deserialize)]
struct Picked {
    value: String,
}

impl Payload {
    fn into_action(self) -> Result<Option<(&'static __Registration, String, Interaction)>> {
        if self.kind != "block_actions" {
            return Ok(None);
        }
        let Some(used) = self.actions.into_iter().next() else {
            return Ok(None);
        };
        let Some((name, rest)) = used.action_id.split_once('#') else {
            return Ok(None);
        };
        let Some(registration) = registry().get(name) else {
            tracing::warn!(
                action = name,
                "a Slack interaction names an action that isn't registered"
            );
            return Ok(None);
        };
        let value = match used.kind.as_str() {
            "users_select" | "conversations_select" => Some(rest.to_owned()),
            "static_select" | "overflow" => used.selected_option.map(|option| option.value),
            _ => used.value,
        };
        let Some(value) = value else {
            return Ok(None);
        };
        let container = self.container.ok_or_else(malformed)?;
        let interaction = Interaction {
            team_id: self.team.map(|team| team.id).or(self.user.team_id),
            user_id: self.user.id,
            channel_id: container.channel_id.ok_or_else(malformed)?,
            message_ts: container.message_ts.ok_or_else(malformed)?,
            response_url: self.response_url,
            selected_user: used.selected_user,
            selected_conversation: used.selected_conversation,
        };

        Ok(Some((registration, value, interaction)))
    }
}

#[derive(Debug, Clone)]
pub(super) struct Encoded {
    pub(super) name: &'static str,
    json: std::result::Result<String, String>,
}

impl Encoded {
    #[expect(
        clippy::needless_pass_by_value,
        reason = "buttons and menus take their actions by value, as they're written inline"
    )]
    pub(super) fn new<A: Action>(action: A) -> Self {
        Self {
            name: A::NAME,
            json: serde_json::to_string(&action).map_err(|error| error.to_string()),
        }
    }

    pub(super) fn json(&self) -> &str {
        self.json.as_deref().unwrap_or_default()
    }

    pub(super) fn error(&self) -> Option<&str> {
        self.json.as_ref().err().map(String::as_str)
    }

    pub(super) fn id(name: &str, kind: &str, carried: &str) -> String {
        let hash = kind
            .bytes()
            .chain([0])
            .chain(carried.bytes())
            .fold(0x811c_9dc5_u32, |hash, byte| {
                (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
            });

        format!("{name}#{hash:08x}")
    }
}

#[doc(hidden)]
#[derive(Debug, Serialize, Deserialize)]
#[serde(bound = "")]
pub struct __Handle<A> {
    payload: String,
    #[serde(skip)]
    action: PhantomData<fn() -> A>,
}

impl<A: Action> Queueable for __Handle<A> {
    fn __store(&self, _: &mut ModelRows) -> Result<Value> {
        Ok(serde_json::to_value(self)?)
    }
    fn __assemble(value: Value, _: &ModelRows) -> Result<Self> {
        Ok(serde_json::from_value(value)?)
    }
    async fn __restore(value: Value) -> Result<Self> {
        Ok(serde_json::from_value(value)?)
    }
}

impl<A: Action> Job for __Handle<A> {
    const NAME: &'static str = A::NAME;

    fn options() -> JobOptions {
        A::options()
    }

    async fn handle(self, _: &Attempt) -> Result<()> {
        let (action, interaction): (A, Interaction) =
            serde_json::from_slice(&Crypt::decrypt_string(&self.payload)?)?;

        action.handle(&interaction).await
    }
}

#[doc(hidden)]
#[derive(Debug)]
pub struct __Registration {
    name: &'static str,
    dispatch: fn(&str, Interaction) -> Option<BoxFuture<'static, Result<()>>>,
}

impl __Registration {
    #[must_use]
    pub const fn new<A: Action>() -> Self {
        Self {
            name: A::NAME,
            dispatch: dispatch::<A>,
        }
    }
}

inventory::collect!(__Registration);

fn dispatch<A: Action>(
    value: &str,
    interaction: Interaction,
) -> Option<BoxFuture<'static, Result<()>>> {
    let action: A = match serde_json::from_str(value) {
        Ok(action) => action,
        Err(_) => return None,
    };

    Some(Box::pin(async move {
        let job = __Handle::<A> {
            payload: Crypt::encrypt_string(serde_json::to_vec(&(&action, &interaction))?)?,
            action: PhantomData,
        };

        crate::queue::dispatch(job).await.map(drop)
    }))
}

fn registry() -> &'static HashMap<&'static str, &'static __Registration> {
    static REGISTRY: LazyLock<HashMap<&'static str, &'static __Registration>> =
        LazyLock::new(|| {
            inventory::iter::<__Registration>
                .into_iter()
                .map(|registration| (registration.name, registration))
                .collect()
        });

    &REGISTRY
}
