use std::{cell::Cell, sync::Arc};

use super::{Rule, Value, rule::Kind};
use url::{SyntaxViolation, Url};

impl Rule {
    /// 验证有主机的绝对 URL，方案必须在给定列表中。
    pub fn url_schemes(schemes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::new(Kind::Format(FormatRule::Url(
            schemes.into_iter().map(Into::into).collect(),
        )))
    }

    /// 验证带连字符的 UUID，可限制版本。0 表示 nil UUID。
    pub fn uuid_version(version: impl Into<Option<u8>>) -> Self {
        Self::new(Kind::Format(FormatRule::Uuid(version.into())))
    }

    pub fn ipv4() -> Self {
        Self::parse("ipv4").expect("固定 IPv4 规则")
    }

    pub fn ipv6() -> Self {
        Self::parse("ipv6").expect("固定 IPv6 规则")
    }

    /// 编译 Rust 正则表达式。输入声明中的非法模式会在编译期报错。
    ///
    /// ```compile_fail
    /// #[openrust::input]
    /// struct Record {
    ///     #[validate(regex("(?=admin)"))]
    ///     name: String,
    /// }
    /// ```
    pub fn rust_regex(pattern: impl AsRef<str>) -> Result<Self, regex::Error> {
        rust_pattern(pattern.as_ref(), false)
    }

    /// 编译 Rust 正则表达式，并拒绝匹配的输入。
    pub fn rust_not_regex(pattern: impl AsRef<str>) -> Result<Self, regex::Error> {
        rust_pattern(pattern.as_ref(), true)
    }
}

fn rust_pattern(pattern: &str, negated: bool) -> Result<Rule, regex::Error> {
    let expression = Arc::new(regex::Regex::new(pattern)?);
    Ok(Rule::new(Kind::Format(FormatRule::Regex {
        expression,
        negated,
    })))
}

#[derive(Clone)]
pub(super) enum FormatRule {
    Url(Vec<String>),
    Uuid(Option<u8>),
    Regex {
        expression: Arc<regex::Regex>,
        negated: bool,
    },
}

impl FormatRule {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Url(_) => "url",
            Self::Uuid(_) => "uuid",
            Self::Regex { negated: false, .. } => "regex",
            Self::Regex { negated: true, .. } => "not_regex",
        }
    }

    pub(super) fn uses_submitted_text(&self) -> bool {
        matches!(self, Self::Url(_) | Self::Uuid(_))
    }

    pub(super) fn passes(&self, value: &Value) -> bool {
        match self {
            Self::Url(schemes) => value
                .as_str()
                .is_some_and(|value| absolute_url(value, schemes)),
            Self::Uuid(version) => value.as_str().is_some_and(|value| {
                value.len() == 36 && crate::support::Str::is_uuid(value, *version)
            }),
            Self::Regex {
                expression,
                negated,
            } => match value {
                Value::String(text) => expression.is_match(text) != *negated,
                Value::Number(number) => expression.is_match(&number.to_string()) != *negated,
                _ => false,
            },
        }
    }
}

fn absolute_url(value: &str, schemes: &[String]) -> bool {
    let Some((scheme, location)) = value.split_once("://") else {
        return false;
    };
    let authority = location.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty()
        || !schemes
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(scheme))
        || value.chars().any(|character| {
            character.is_control() || character.is_whitespace() || character == '\\'
        })
    {
        return false;
    }

    let Some(value) = crate::support::normalize_url_query_brackets(value, location) else {
        return false;
    };
    let rejected = Cell::new(false);
    let on_repair = |violation| {
        if violation != SyntaxViolation::EmbeddedCredentials {
            rejected.set(true);
        }
    };
    let parsed = Url::options()
        .syntax_violation_callback(Some(&on_repair))
        .parse(&value);
    parsed.is_ok_and(|url| crate::support::has_valid_url_host(&url)) && !rejected.get()
}
