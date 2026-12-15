//! Slack notification messages, routes and Block Kit builders.

mod blocks;
mod check;
mod message;
mod route;
mod text;
mod typed_blocks;

pub use message::Message;
pub use route::Route;
pub use text::{IntoMarkdown, Markdown, date, link, mention};
pub use typed_blocks::{
    Block, Button, Confirm, ContextElement, ConversationsSelect, Element, Elements, Image,
    Overflow, Section, Select, UsersSelect,
};
mod event_metadata;
mod install;
mod interaction;
mod selects;
mod slack_message;

pub use blocks::{
    ActionsBlock, ButtonElement, ConfirmObject, ContextBlock, DividerBlock, HeaderBlock,
    ImageBlock, ImageElement, PlainText, SectionBlock, TextObject,
};
pub use event_metadata::EventMetadata;
pub use install::{Installation, Webhook, authorize_url, install};
#[doc(hidden)]
pub use interaction::{__Handle, __Registration};
pub use interaction::{Action, Interaction, interactions};
pub use openrust_routing_macros::slack_action as action;
pub use openrust_routing_macros::slack_markdown as markdown;
pub use selects::{StaticSelectElement, UsersSelectElement};
pub use slack_message::SlackMessage;

pub(super) fn request_timeout() -> super::NotificationResult<std::time::Duration> {
    let Some(value) =
        crate::support::facades::Config::get("services.slack.timeout").map_err(super::delivery)?
    else {
        return Ok(crate::config::slack::Slack::DEFAULT_TIMEOUT);
    };
    value
        .as_u64()
        .filter(|seconds| *seconds > 0)
        .map(std::time::Duration::from_secs)
        .ok_or_else(|| super::delivery("services.slack.timeout 必须为正整数秒"))
}

/// A Slack workspace destination or incoming webhook.
#[derive(Clone, PartialEq)]
pub struct SlackRoute {
    pub(crate) channel: Option<String>,
    pub(crate) token: Option<String>,
    pub(crate) webhook: Option<String>,
}

impl SlackRoute {
    pub fn make(channel: Option<String>, token: Option<String>) -> Self {
        Self {
            channel,
            token,
            webhook: None,
        }
    }

    pub fn for_webhook(url: impl Into<String>, channel: Option<String>) -> Self {
        Self {
            channel,
            token: None,
            webhook: Some(url.into()),
        }
    }
}

impl From<&str> for SlackRoute {
    fn from(channel: &str) -> Self {
        String::from(channel).into()
    }
}

impl From<String> for SlackRoute {
    fn from(channel: String) -> Self {
        if channel.starts_with("http://") || channel.starts_with("https://") {
            Self::for_webhook(channel, None)
        } else {
            Self::make(Some(channel), None)
        }
    }
}
