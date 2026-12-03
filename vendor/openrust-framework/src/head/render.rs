//! 将合并后的页面元数据渲染为 HTML。

use super::element::{Element, Key};
use super::resolve::Resolved;
use super::schema::{SchemaEntry, SchemaProblem};
use crate::support::escape_html;

/// The URLs that links resolve against when a head renders.
#[derive(Clone, Copy)]
pub(crate) struct Urls<'a> {
    /// The origin that [`url::to`](crate::support::facades::Url::to) uses, such as `https://example.com`.
    pub(crate) root: &'a crate::routing::UrlGenerator,
    /// The current page, or `None` outside a request.
    pub(crate) page: Option<Page<'a>>,
}

impl Urls<'_> {
    pub(crate) fn resolve(&self, href: &str) -> String {
        use crate::contracts::routing::UrlGenerator as _;
        if ["//", "mailto:", "tel:", "sms:"]
            .iter()
            .any(|prefix| href.starts_with(prefix))
        {
            return href.to_owned();
        }
        self.root
            .to(href, &[], None)
            .unwrap_or_else(|_| href.to_owned())
    }
}

/// The current page's URL and query.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Page<'a> {
    /// The URL without its query.
    pub(crate) url: &'a str,
    /// The query, percent-encoded and without its `?`.
    pub(crate) query: &'a str,
}

impl Page<'_> {
    /// The URL with only the named query parameters, in the order named.
    pub(crate) fn url_keeping(&self, kept: &[String]) -> String {
        let pairs: Vec<_> = url::form_urlencoded::parse(self.query.as_bytes()).collect();
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        for name in kept {
            for (_, value) in pairs.iter().filter(|(key, _)| key == name) {
                query.append_pair(name, value);
            }
        }
        let query = query.finish();

        if query.is_empty() {
            self.url.to_owned()
        } else {
            format!("{}?{query}", self.url)
        }
    }
}

/// 一个渲染后的页面标签。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tag {
    key: Key,
    markup: Markup,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Markup {
    Title(String),
    Meta {
        attribute: &'static str,
        name: String,
        content: String,
        media: Option<String>,
    },
    Link {
        rel: String,
        href: String,
        attributes: Vec<(String, Option<String>)>,
    },
    JsonLd(String),
}

impl Tag {
    pub(crate) fn meta(
        key: Key,
        attribute: &'static str,
        name: &str,
        content: &str,
        media: Option<String>,
    ) -> Self {
        Self {
            key,
            markup: Markup::Meta {
                attribute,
                name: name.to_owned(),
                content: content.to_owned(),
                media,
            },
        }
    }

    pub(crate) fn link(
        key: Key,
        rel: &str,
        href: &str,
        attributes: &[(String, Option<String>)],
    ) -> Self {
        Self {
            key,
            markup: Markup::Link {
                rel: rel.to_owned(),
                href: href.to_owned(),
                attributes: attributes.to_vec(),
            },
        }
    }

    pub(crate) fn json_ld(key: Key, json: &str) -> Self {
        Self {
            key,
            markup: Markup::JsonLd(json.to_owned()),
        }
    }

    fn write(&self, out: &mut String, keyed: bool) {
        let open = |out: &mut String, element: &str| {
            out.push('<');
            out.push_str(element);
            if keyed {
                attribute(out, "data-inertia", self.key.as_str());
            }
        };

        match &self.markup {
            Markup::Title(title) => {
                open(out, "title");
                out.push('>');
                escape_html(out, title);
                out.push_str("</title>");
            }
            Markup::Meta {
                attribute: kind,
                name,
                content,
                media,
            } => {
                open(out, "meta");
                attribute(out, kind, name);
                attribute(out, "content", content);
                if let Some(media) = media {
                    attribute(out, "media", media);
                }
                out.push('>');
            }
            Markup::Link {
                rel,
                href,
                attributes,
            } => {
                open(out, "link");
                attribute(out, "rel", rel);
                attribute(out, "href", href);
                for (name, value) in attributes {
                    if keyed && name.eq_ignore_ascii_case("data-inertia") {
                        continue;
                    }
                    match value {
                        Some(value) => attribute(out, name, value),
                        None => {
                            out.push(' ');
                            out.push_str(name);
                        }
                    }
                }
                out.push('>');
            }
            Markup::JsonLd(json) => {
                open(out, "script");
                attribute(out, "type", "application/ld+json");
                out.push('>');
                escape_script(json, out);
                out.push_str("</script>");
            }
        }
    }
}

fn attribute(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    escape_html(out, value);
    out.push('"');
}

/// Writes JSON with `<`, `>`, and `&` as Unicode escapes, so that a string such as `</script>`
/// can't end the element. These characters appear only inside JSON strings, where the escapes
/// have the same meaning.
fn escape_script(json: &str, out: &mut String) {
    for character in json.chars() {
        match character {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            character => out.push(character),
        }
    }
}

/// A resolved head's tags, in render order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Document {
    tags: Vec<Tag>,
}

impl Document {
    /// The tags without keys, one per line, for plain views.
    pub(crate) fn html(&self) -> String {
        let mut output = String::new();
        for (index, tag) in self.tags.iter().enumerate() {
            if index != 0 {
                output.push('\n');
            }
            tag.write(&mut output, false);
        }
        output
    }

    #[cfg(feature = "inertia")]
    pub(crate) fn keyed(&self) -> Vec<String> {
        self.tags
            .iter()
            .map(|tag| {
                let mut output = String::new();
                tag.write(&mut output, true);
                output
            })
            .collect()
    }
}

/// Renders a resolved head's tags: the title, then each element in family order, keeping
/// insertion order within a family. Invalid schemas render nothing and are returned as problems.
pub(crate) fn render(resolved: &Resolved, urls: &Urls<'_>) -> (Document, Vec<SchemaProblem>) {
    let mut tags = Vec::new();
    if !resolved.title.is_empty() {
        tags.push(Tag {
            key: Key::title(),
            markup: Markup::Title(resolved.title.clone()),
        });
    }
    let mut problems = Vec::new();

    let mut elements: Vec<_> = resolved.elements.iter().collect();
    elements.sort_by_key(|(_, element)| element.family());
    for (key, element) in elements {
        match element {
            Element::Schema(SchemaEntry::Invalid(problem)) => problems.push(problem.clone()),
            element => element.tags(key, urls, &mut tags),
        }
    }

    (Document { tags }, problems)
}
