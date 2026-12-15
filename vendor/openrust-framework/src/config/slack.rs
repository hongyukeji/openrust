//! Slack 应用凭据和请求时限。

use std::{fmt, time::Duration};

use super::{ConfigError, Environment};
use crate::time::ExactDuration;

#[derive(Clone)]
pub struct Slack {
    pub bot_token: Option<String>,
    pub signing_secret: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub timeout: ExactDuration,
}

impl Slack {
    pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

    pub fn from_env(env: &Environment) -> Self {
        Self::read(|key| env.get(key))
    }

    pub fn try_from_env(env: &Environment) -> Result<Self, ConfigError> {
        for key in [
            "SLACK_BOT_TOKEN",
            "SLACK_BOT_USER_OAUTH_TOKEN",
            "SLACK_SIGNING_SECRET",
            "SLACK_CLIENT_ID",
            "SLACK_CLIENT_SECRET",
        ] {
            env.get_utf8(key)?;
        }
        Ok(Self::from_env(env))
    }

    fn read<'a>(get: impl Fn(&str) -> Option<&'a str>) -> Self {
        let optional = |value: Option<&str>| {
            value
                .filter(|s| !s.eq_ignore_ascii_case("null") && !s.eq_ignore_ascii_case("(null)"))
                .map(str::to_owned)
        };
        Self {
            bot_token: optional(
                get("SLACK_BOT_TOKEN").or_else(|| get("SLACK_BOT_USER_OAUTH_TOKEN")),
            ),
            signing_secret: optional(get("SLACK_SIGNING_SECRET")),
            client_id: optional(get("SLACK_CLIENT_ID")),
            client_secret: optional(get("SLACK_CLIENT_SECRET")),
            timeout: ExactDuration::new(Self::DEFAULT_TIMEOUT),
        }
    }
}

impl fmt::Debug for Slack {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let masked = |value: &Option<String>| value.as_ref().map(|_| "[redacted]");
        f.debug_struct("Slack")
            .field("bot_token", &masked(&self.bot_token))
            .field("signing_secret", &masked(&self.signing_secret))
            .field("client_id", &self.client_id)
            .field("client_secret", &masked(&self.client_secret))
            .field("timeout", &self.timeout)
            .finish()
    }
}
