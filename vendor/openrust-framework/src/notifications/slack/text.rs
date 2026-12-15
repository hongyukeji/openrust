// 源自固定 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。
use std::fmt;

use serde_json::{Value, json};

use crate::time::Timestamp;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Markdown(String);

impl Markdown {
    pub fn raw(markup: impl Into<String>) -> Self {
        Self(markup.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[doc(hidden)]
    #[must_use]
    pub const fn __formatted(markup: String) -> Self {
        Self(markup)
    }
}

pub trait IntoMarkdown {
    fn into_markdown(self) -> Markdown;

    #[doc(hidden)]
    fn __format(self, format: impl FnOnce(&dyn fmt::Display) -> String) -> Markdown
    where
        Self: Sized,
    {
        let _ = format;

        self.into_markdown()
    }
}

impl IntoMarkdown for Markdown {
    fn into_markdown(self) -> Markdown {
        self
    }

    fn __format(self, format: impl FnOnce(&dyn fmt::Display) -> String) -> Markdown {
        Markdown(format(&self.0))
    }
}

impl IntoMarkdown for &Markdown {
    fn into_markdown(self) -> Markdown {
        self.clone()
    }

    fn __format(self, format: impl FnOnce(&dyn fmt::Display) -> String) -> Markdown {
        Markdown(format(&self.0))
    }
}

impl<T: fmt::Display> IntoMarkdown for T {
    fn into_markdown(self) -> Markdown {
        self.__format(|value| value.to_string())
    }

    fn __format(self, format: impl FnOnce(&dyn fmt::Display) -> String) -> Markdown {
        Markdown(escape(&format(&self)))
    }
}

pub(super) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            character => escaped.push(character),
        }
    }

    escaped
}

#[must_use]
pub fn mention(user_id: &str) -> Markdown {
    Markdown(format!("<@{}>", link_part(user_id)))
}

#[must_use]
pub fn link(url: &str, label: impl IntoMarkdown) -> Markdown {
    Markdown(format!("<{}|{}>", link_part(url), label.into_markdown().0))
}

#[must_use]
pub fn date(timestamp: impl Into<Timestamp>) -> Markdown {
    let timestamp = timestamp.into();
    let fallback = timestamp.strftime("%Y-%m-%d %H:%M UTC");

    Markdown(format!(
        "<!date^{}^{{date_short_pretty}} at {{time}}|{fallback}>",
        timestamp.as_second()
    ))
}

fn link_part(value: &str) -> String {
    value
        .replace('|', "%7C")
        .replace('<', "%3C")
        .replace('>', "%3E")
}

#[derive(Debug, Clone)]
pub(super) enum Text {
    Plain { text: String },
    Markdown { text: String },
}

impl Text {
    pub(super) fn plain(text: impl Into<String>) -> Self {
        Self::Plain { text: text.into() }
    }

    pub(super) fn markdown(text: impl IntoMarkdown) -> Self {
        Self::Markdown {
            text: text.into_markdown().0,
        }
    }

    pub(super) fn as_str(&self) -> &str {
        match self {
            Self::Plain { text } | Self::Markdown { text } => text,
        }
    }

    pub(super) fn to_json(&self) -> Value {
        match self {
            Self::Plain { text } => json!({ "type": "plain_text", "text": text }),
            Self::Markdown { text } => json!({ "type": "mrkdwn", "text": text }),
        }
    }
}
