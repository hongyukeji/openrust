use std::cell::RefCell;

use html5ever::{
    Attribute,
    buffer_queue::BufferQueue,
    tokenizer::{TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, states::RawKind},
};

/// 检查 HTTP 响应页面头部的标题、元数据、链接和 JSON-LD。
#[derive(Debug)]
pub struct AssertableHead {
    tags: Vec<HeadTag>,
}

#[derive(Debug)]
struct HeadTag {
    name: String,
    attributes: Vec<Attribute>,
    text: String,
}

impl HeadTag {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|attribute| attribute.name.local.as_ref() == name)
            .map(|attribute| attribute.value.as_ref())
    }

    fn meta_name(&self) -> Option<&str> {
        self.attribute("name")
            .or_else(|| self.attribute("property"))
    }

    fn matches(&self, key: &str) -> bool {
        let name = match self.name.as_str() {
            "title" => Some("title"),
            "meta" => self.meta_name(),
            "link" => self.attribute("rel"),
            _ => None,
        };
        name == Some(key) || self.attribute("data-inertia") == Some(key)
    }
}

impl AssertableHead {
    pub(crate) fn from_markup(markup: &str) -> Self {
        let tokenizer = Tokenizer::new(HeadSink::default(), Default::default());
        let input = BufferQueue::default();
        input.push_back(markup.into());
        let _ = tokenizer.feed(&input);
        tokenizer.end();
        Self {
            tags: tokenizer.sink.0.into_inner().tags,
        }
    }

    /// 检查页面头部有且只有一个指定文本的标题。
    #[track_caller]
    pub fn title(self, expected: &str) -> Self {
        let titles: Vec<_> = self
            .tags
            .iter()
            .filter(|tag| tag.name == "title")
            .map(|tag| tag.text.as_str())
            .collect();
        assert_eq!(titles, [expected], "HTML 头部标题不匹配");
        self
    }

    /// 检查匹配指定名称或属性及内容的元数据。
    #[track_caller]
    pub fn meta(self, name: &str, content: &str) -> Self {
        assert!(
            self.tags.iter().any(|tag| {
                tag.name == "meta"
                    && tag.meta_name() == Some(name)
                    && tag.attribute("content") == Some(content)
            }),
            "HTML 头部缺少内容为 {content:?} 的元数据 {name:?}"
        );
        self
    }

    /// 检查匹配指定 rel 和 href 的链接。
    #[track_caller]
    pub fn link(self, rel: &str, href: &str) -> Self {
        assert!(
            self.tags.iter().any(|tag| {
                tag.name == "link"
                    && tag.attribute("rel") == Some(rel)
                    && tag.attribute("href") == Some(href)
            }),
            "HTML 头部缺少指向 {href:?} 的链接 {rel:?}"
        );
        self
    }

    /// 检查包含指定 `@type` 的 JSON-LD 结构化数据。
    #[track_caller]
    pub fn schema(self, schema_type: &str) -> Self {
        assert!(
            self.tags.iter().any(|tag| {
                tag.name == "script"
                    && tag.attribute("type") == Some("application/ld+json")
                    && serde_json::from_str::<serde_json::Value>(&tag.text)
                        .is_ok_and(|value| value["@type"] == schema_type)
            }),
            "HTML 头部缺少类型为 {schema_type:?} 的 JSON-LD"
        );
        self
    }

    /// 检查标题、元数据名称、链接关系或 `data-inertia` 键存在。
    #[track_caller]
    pub fn has(self, key: &str) -> Self {
        assert!(
            self.tags.iter().any(|tag| tag.matches(key)),
            "HTML 头部缺少 {key:?}"
        );
        self
    }

    /// 检查头部没有对应键的标签。
    #[track_caller]
    pub fn missing(self, key: &str) -> Self {
        assert!(
            !self.tags.iter().any(|tag| tag.matches(key)),
            "HTML 头部包含不应出现的 {key:?}"
        );
        self
    }
}

#[derive(Default)]
struct HeadSink(RefCell<HeadTokens>);

#[derive(Default)]
struct HeadTokens {
    tags: Vec<HeadTag>,
    text_tag: Option<usize>,
    templates: usize,
    body_started: bool,
}

impl TokenSink for HeadSink {
    type Handle = ();

    fn process_token(&self, token: Token, _: u64) -> TokenSinkResult<Self::Handle> {
        let mut head = self.0.borrow_mut();
        if head.body_started {
            return TokenSinkResult::Continue;
        }
        match token {
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => {
                let name = tag.name.as_ref();
                let raw = match name {
                    "title" | "textarea" => Some(RawKind::Rcdata),
                    "script" => Some(RawKind::ScriptData),
                    "style" | "noscript" => Some(RawKind::Rawtext),
                    _ => None,
                };
                if name == "template" {
                    head.templates += 1;
                } else if head.templates == 0 {
                    match name {
                        "title" | "meta" | "link" | "script" => {
                            if raw.is_some() {
                                head.text_tag = Some(head.tags.len());
                            }
                            head.tags.push(HeadTag {
                                name: name.to_owned(),
                                attributes: tag.attrs,
                                text: String::new(),
                            });
                        }
                        "html" | "head" | "base" | "style" | "noscript" => {}
                        _ => head.body_started = true,
                    }
                }
                return raw.map_or(TokenSinkResult::Continue, TokenSinkResult::RawData);
            }
            Token::TagToken(tag) => match tag.name.as_ref() {
                "template" => head.templates = head.templates.saturating_sub(1),
                "head" if head.templates == 0 => head.body_started = true,
                "title" | "script" => head.text_tag = None,
                _ => {}
            },
            Token::CharacterTokens(text) => {
                if let Some(index) = head.text_tag {
                    head.tags[index].text.push_str(&text);
                }
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}
