// 源自固定 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use super::text::IntoMarkdown;
use super::typed_blocks::{Block, ContextElement, Element, Elements, Image, Kind, Section};

#[derive(Debug, Clone, Default)]
pub struct Message {
    pub(super) text: String,
    pub(super) blocks: Vec<Block>,
    options: Map<String, Value>,
}

impl Message {
    pub fn new(text: impl IntoMarkdown) -> Self {
        Self {
            text: text.into_markdown().as_str().to_owned(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn block(mut self, block: impl Into<Block>) -> Self {
        self.blocks.push(block.into());
        self
    }

    #[must_use]
    pub fn header(self, text: impl Into<String>) -> Self {
        self.block(Block(Kind::Header(text.into())))
    }

    #[must_use]
    pub fn section(self, section: impl Into<Section>) -> Self {
        self.block(section.into())
    }

    #[must_use]
    pub fn divider(self) -> Self {
        self.block(Block(Kind::Divider))
    }

    #[must_use]
    pub fn image(self, url: impl Into<String>, alt_text: impl Into<String>) -> Self {
        self.block(Image::new(url, alt_text))
    }

    #[must_use]
    pub fn context(self, elements: impl Elements<ContextElement>) -> Self {
        self.block(Block(Kind::Context(elements.into_elements())))
    }

    #[must_use]
    pub fn actions(self, elements: impl Elements<Element>) -> Self {
        self.block(Block(Kind::Actions(elements.into_elements())))
    }

    #[must_use]
    pub fn thread(self, ts: impl Into<String>) -> Self {
        self.option("thread_ts", ts.into())
    }

    #[must_use]
    pub fn reply_broadcast(self) -> Self {
        self.option("reply_broadcast", true)
    }

    #[must_use]
    pub fn username(self, username: impl Into<String>) -> Self {
        self.option("username", username.into())
    }

    #[must_use]
    pub fn icon_emoji(self, emoji: impl Into<String>) -> Self {
        self.option("icon_emoji", emoji.into())
    }

    #[must_use]
    pub fn icon_url(self, url: impl Into<String>) -> Self {
        self.option("icon_url", url.into())
    }

    #[must_use]
    pub fn unfurl_links(self, unfurl: bool) -> Self {
        self.option("unfurl_links", unfurl)
    }

    #[must_use]
    pub fn unfurl_media(self, unfurl: bool) -> Self {
        self.option("unfurl_media", unfurl)
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn builder_url(&self) -> String {
        let blocks: Vec<Value> = self.blocks.iter().map(Block::to_json).collect();
        let preview = serde_json::json!({ "blocks": blocks }).to_string();
        let encoded =
            percent_encoding::utf8_percent_encode(&preview, percent_encoding::NON_ALPHANUMERIC);

        format!("https://app.slack.com/block-kit-builder#{encoded}")
    }

    pub(crate) fn to_json(&self) -> Map<String, Value> {
        let mut message = Map::from_iter([("text".into(), self.text.as_str().into())]);
        if !self.blocks.is_empty() {
            message.insert(
                "blocks".into(),
                self.blocks.iter().map(Block::to_json).collect(),
            );
        }
        message.extend(self.options.clone());

        message
    }

    fn option(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.options.insert(name.into(), value.into());
        self
    }
}

impl Serialize for Message {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_json().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Message {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut message = Map::deserialize(deserializer)?;
        let text = match message.remove("text") {
            Some(Value::String(text)) => text,
            _ => return Err(D::Error::missing_field("text")),
        };
        let blocks = match message.remove("blocks") {
            Some(Value::Array(blocks)) => blocks.into_iter().map(Block::from).collect(),
            _ => Vec::new(),
        };

        Ok(Self {
            text,
            blocks,
            options: message,
        })
    }
}

impl<T: IntoMarkdown> From<T> for Message {
    fn from(text: T) -> Self {
        Self::new(text)
    }
}
