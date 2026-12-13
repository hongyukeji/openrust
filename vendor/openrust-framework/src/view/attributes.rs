use std::fmt;

use indexmap::IndexMap;

use super::Html;

/// 有序的 HTML 属性。值在渲染时按属性上下文转义。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attributes(IndexMap<String, AttributeValue>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttributeValue {
    Text(String),
    Html(Html),
    Flag(bool),
}

impl Attributes {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, name: &str, value: impl Into<AttributeValue>) -> crate::Result<()> {
        if name.is_empty()
            || name.chars().any(|c| {
                c.is_whitespace()
                    || c.is_control()
                    || matches!(c, '"' | '\'' | '<' | '>' | '/' | '=')
            })
        {
            return Err(crate::abort_with(
                500,
                format!("无效的 HTML 属性名 {name:?}。"),
            ));
        }
        self.0.insert(name.to_owned(), value.into());
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&AttributeValue> {
        self.0.get(name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &AttributeValue)> {
        self.0.iter().map(|(name, value)| (name.as_str(), value))
    }

    pub fn only(&self, names: &[&str]) -> Self {
        Self(
            self.0
                .iter()
                .filter(|(name, _)| names.contains(&name.as_str()))
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
        )
    }

    pub fn except(&self, names: &[&str]) -> Self {
        Self(
            self.0
                .iter()
                .filter(|(name, _)| !names.contains(&name.as_str()))
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
        )
    }

    pub fn merge(&self, mut defaults: Self) -> Self {
        for (name, given) in self.iter() {
            let value = match (name, defaults.get(name)) {
                ("class" | "style", Some(default)) => append(name, default, given),
                _ => given.clone(),
            };
            defaults.0.insert(name.to_owned(), value);
        }
        defaults
    }
}

impl fmt::Display for Attributes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut separator = "";
        for (name, value) in self.iter() {
            let value = match value {
                AttributeValue::Flag(false) => continue,
                AttributeValue::Flag(true) => None,
                AttributeValue::Text(text) => Some(escaped(text)),
                AttributeValue::Html(html) => Some(html.as_str().replace('"', "&quot;")),
            };
            write!(formatter, "{separator}{name}")?;
            if let Some(value) = value {
                write!(formatter, "=\"{value}\"")?;
            }
            separator = " ";
        }
        Ok(())
    }
}

impl From<Attributes> for Html {
    fn from(attributes: Attributes) -> Self {
        Self::raw(attributes.to_string())
    }
}

impl From<&str> for AttributeValue {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for AttributeValue {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<bool> for AttributeValue {
    fn from(flag: bool) -> Self {
        Self::Flag(flag)
    }
}

impl From<Html> for AttributeValue {
    fn from(html: Html) -> Self {
        Self::Html(html)
    }
}

impl<T: Into<Self>> From<Option<T>> for AttributeValue {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Flag(false), Into::into)
    }
}

fn escaped(text: &str) -> String {
    let mut value = String::new();
    crate::support::escape_html(&mut value, text);
    value
}

fn append(name: &str, default: &AttributeValue, given: &AttributeValue) -> AttributeValue {
    use AttributeValue::{Flag, Html as Markup, Text};
    match (default, given) {
        (_, Flag(false)) => default.clone(),
        (Flag(_), _) | (_, Flag(_)) => given.clone(),
        (Text(default), Text(given)) => Text(join(name, default, given)),
        (Text(default), Markup(given)) => {
            Markup(Html::raw(join(name, &escaped(default), given.as_str())))
        }
        (Markup(default), Text(given)) => {
            Markup(Html::raw(join(name, default.as_str(), &escaped(given))))
        }
        (Markup(default), Markup(given)) => {
            Markup(Html::raw(join(name, default.as_str(), given.as_str())))
        }
    }
}

fn join(name: &str, default: &str, given: &str) -> String {
    if name == "class" {
        let classes: indexmap::IndexSet<_> = default
            .split_whitespace()
            .chain(given.split_whitespace())
            .collect();
        return classes.into_iter().collect::<Vec<_>>().join(" ");
    }
    [default, given]
        .into_iter()
        .map(str::trim)
        .filter(|style| !style.is_empty())
        .map(|style| format!("{};", style.trim_end_matches(';')))
        .collect::<Vec<_>>()
        .join(" ")
}
