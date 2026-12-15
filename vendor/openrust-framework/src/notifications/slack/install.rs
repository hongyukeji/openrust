use std::fmt;

use serde::Deserialize;
use url::Url;

use crate::{
    Result,
    support::facades::{Config, Http},
};

#[derive(Clone, PartialEq, Eq)]
pub struct Installation {
    pub bot_token: String,
    pub bot_user_id: String,
    pub team_id: String,
    pub team_name: String,
    pub scopes: Vec<String>,
    pub webhook: Option<Webhook>,
}

#[derive(Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Webhook {
    pub channel_id: String,
    pub channel: String,
    pub url: String,
}

impl fmt::Debug for Installation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Installation")
            .field("bot_token", &"[redacted]")
            .field("bot_user_id", &self.bot_user_id)
            .field("team_id", &self.team_id)
            .field("team_name", &self.team_name)
            .field("scopes", &self.scopes)
            .field("webhook", &self.webhook)
            .finish()
    }
}

impl fmt::Debug for Webhook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Webhook")
            .field("channel_id", &self.channel_id)
            .field("channel", &self.channel)
            .field("url", &"[redacted]")
            .finish()
    }
}

fn credential(key: &str, variable: &str) -> Result<String> {
    Config::get(key)?
        .and_then(|value| value.as_str().map(str::to_owned))
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| crate::fail(format!("安装 Slack 应用需要设置 {variable}")))
}

/// 生成工作区安装链接。应用须在会话中保存一次性 state 并在回调时校验。
#[track_caller]
pub fn authorize_url<S: AsRef<str>>(
    state: &str,
    scopes: impl IntoIterator<Item = S>,
) -> Result<String> {
    let id = credential("services.slack.client_id", "SLACK_CLIENT_ID")?;
    let scope = scopes
        .into_iter()
        .map(|s| s.as_ref().to_owned())
        .collect::<Vec<_>>()
        .join(",");
    let mut url = Url::parse("https://slack.com/oauth/v2/authorize").expect("固定 Slack 授权地址");
    url.query_pairs_mut()
        .append_pair("client_id", &id)
        .append_pair("scope", &scope)
        .append_pair("state", state);
    Ok(url.into())
}

#[derive(Deserialize)]
struct Answer {
    ok: bool,
    access_token: Option<String>,
    bot_user_id: Option<String>,
    scope: Option<String>,
    #[serde(default)]
    team: Team,
    incoming_webhook: Option<Webhook>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Team {
    id: String,
    name: String,
}

/// 在应用校验回调 state 后，以授权码换取工作区安装信息。
pub async fn install(code: &str) -> Result<Installation> {
    let client_id = credential("services.slack.client_id", "SLACK_CLIENT_ID")?;
    let client_secret = credential("services.slack.client_secret", "SLACK_CLIENT_SECRET")?;
    let response = Http::pending_request()?
        .as_form()
        .redact_payload()
        .without_redirecting()
        .timeout(super::request_timeout()?)
        .max_response_bytes(1024 * 1024)
        .post(
            "https://slack.com/api/oauth.v2.access",
            &[
                ("code", code),
                ("client_id", client_id.as_str()),
                ("client_secret", client_secret.as_str()),
            ],
        )
        .await
        .map_err(|_| crate::fail("无法连接 Slack 安装接口"))?;
    if !response.successful() {
        return Err(crate::fail(format!(
            "Slack 安装请求失败，HTTP {}",
            response.status().as_u16()
        )));
    }
    let answer: Answer = response
        .json()
        .map_err(|_| crate::fail("无法解析 Slack 安装响应"))?;
    if !answer.ok {
        return Err(crate::fail("Slack 拒绝安装应用"));
    }
    let bot_token = answer
        .access_token
        .filter(|token| !token.is_empty())
        .ok_or_else(|| crate::fail("Slack 安装响应缺少 access_token"))?;
    Ok(Installation {
        bot_token,
        bot_user_id: answer.bot_user_id.unwrap_or_default(),
        team_id: answer.team.id,
        team_name: answer.team.name,
        scopes: answer
            .scope
            .as_deref()
            .unwrap_or_default()
            .split(',')
            .filter(|scope| !scope.is_empty())
            .map(str::to_owned)
            .collect(),
        webhook: answer.incoming_webhook,
    })
}
