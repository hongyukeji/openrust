// 源自固定 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。
use std::fmt;

use serde::{Deserialize, Serialize};

use super::SlackRoute;
use crate::notifications::NotificationRoute;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route(Destination);

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Destination {
    Channel {
        channel: String,
        token: Option<String>,
    },
    Webhook {
        url: String,
    },
}

impl Route {
    pub fn channel(channel: impl Into<String>) -> Self {
        Self(Destination::Channel {
            channel: channel.into(),
            token: None,
        })
    }

    pub fn webhook(url: impl Into<String>) -> Self {
        Self(Destination::Webhook { url: url.into() })
    }

    #[must_use]
    pub fn token(self, token: impl Into<String>) -> Self {
        match self.0 {
            Destination::Channel { channel, .. } => Self(Destination::Channel {
                channel,
                token: Some(token.into()),
            }),
            webhook @ Destination::Webhook { .. } => Self(webhook),
        }
    }
}

impl From<&str> for Route {
    fn from(route: &str) -> Self {
        route.to_owned().into()
    }
}

impl From<String> for Route {
    fn from(route: String) -> Self {
        if route.starts_with("https://") {
            Self::webhook(route)
        } else {
            Self::channel(route)
        }
    }
}

impl fmt::Debug for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Destination::Channel { channel, token } => f
                .debug_struct("Route")
                .field("channel", channel)
                .field("token", &token.as_ref().map(|_| "[redacted]"))
                .finish(),
            Destination::Webhook { .. } => f
                .debug_struct("Route")
                .field("webhook", &"[redacted]")
                .finish(),
        }
    }
}

impl From<Route> for SlackRoute {
    fn from(route: Route) -> Self {
        match route.0 {
            Destination::Channel { channel, token } => Self::make(Some(channel), token),
            Destination::Webhook { url } => Self::for_webhook(url, None),
        }
    }
}

impl From<Route> for NotificationRoute {
    fn from(route: Route) -> Self {
        Self::Slack(route.into())
    }
}
