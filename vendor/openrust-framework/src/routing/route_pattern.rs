use std::{
    borrow::Cow,
    collections::HashMap,
    fmt::Write as _,
    sync::{Arc, OnceLock},
};

use regex::{Regex, RegexBuilder};

use super::{RoutingError, request_path::RequestPath};

const SEPARATORS: &str = "/,;.:-_~+*=@|";

pub(super) fn split_separator(literal: &str) -> (&str, &str) {
    let start = literal
        .char_indices()
        .next_back()
        .filter(|(_, ch)| SEPARATORS.contains(*ch))
        .map_or(literal.len(), |(index, _)| index);
    literal.split_at(start)
}
const PCRE_LIMITS: &str = "(*LIMIT_MATCH=100000)(*LIMIT_DEPTH=1000)(*LIMIT_HEAP=8192)";
// PCRE2's public compile error codes for unresolved absolute and relative references.
const PCRE_BAD_SUBPATTERN_REFERENCE: i32 = 115;
const PCRE_BAD_RELATIVE_REFERENCE: i32 = 129;

enum Matcher {
    Linear(Regex),
    Pcre {
        regex: Box<pcre2::bytes::Regex>,
        structure: Option<Regex>,
        parameter_constraints: Option<Vec<(String, pcre2::bytes::Regex)>>,
        encoded_path: Option<Box<EncodedPathMatcher>>,
    },
    Literal(Box<str>),
}

struct EncodedPathMatcher {
    expression: String,
    capture_callouts: Vec<usize>,
    compiled: OnceLock<Option<(pcre2::bytes::Regex, Vec<usize>)>>,
}

impl EncodedPathMatcher {
    fn matches(
        &self,
        decoded: &str,
        structure: &regex::Captures<'_>,
        parameters: &[(String, Option<String>)],
    ) -> bool {
        let compiled = self.compiled.get_or_init(|| {
            let regex = compile_pcre(&self.expression, false).ok()?;
            let indices = parameters
                .iter()
                .map(|(name, _)| {
                    regex
                        .capture_names()
                        .iter()
                        .rposition(|group| group.as_ref() == Some(name))
                })
                .collect::<Option<Vec<_>>>()?;
            Some((regex, indices))
        });
        let Some((regex, indices)) = compiled else {
            return false;
        };
        let expected: Vec<_> = parameters
            .iter()
            .zip(indices)
            .zip(&self.capture_callouts)
            .map(
                |(((name, _), &group), &pattern_position)| pcre2::bytes::CaptureRange {
                    group,
                    pattern_position,
                    range: structure
                        .name(name)
                        .map(|value| (value.start(), value.end())),
                },
            )
            .collect();
        regex
            .is_match_with_capture_ranges(decoded.as_bytes(), &expected)
            .unwrap_or(false)
    }
}

fn compile_pcre(expression: &str, host: bool) -> Result<pcre2::bytes::Regex, pcre2::Error> {
    pcre2::bytes::RegexBuilder::new()
        .utf(true)
        .ucp(true)
        .caseless(host)
        .dotall(true)
        .build(&format!("{PCRE_LIMITS}{expression}"))
}

// 双花括号属于静态文本，仅单个左花括号开始参数。
pub(super) fn split_parameter(pattern: &str) -> Option<(&str, &str)> {
    let mut rest = pattern;
    while let Some((_, tail)) = rest.split_once('{') {
        if let Some(after) = tail.strip_prefix('{') {
            rest = after;
        } else {
            return Some((&pattern[..pattern.len() - tail.len() - 1], tail));
        }
    }
    None
}

pub(super) fn placeholders(mut pattern: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        let (_, tail) = split_parameter(pattern)?;
        let (slot, rest) = tail.split_once('}')?;
        pattern = rest;
        Some(slot)
    })
}

pub(super) fn literal_text(text: &str) -> Cow<'_, str> {
    if text.contains(['{', '}']) {
        Cow::Owned(text.replace("{{", "{").replace("}}", "}"))
    } else {
        Cow::Borrowed(text)
    }
}

enum Token<'a> {
    Literal(&'a str),
    Parameter {
        name: &'a str,
        separator: &'a str,
        optional: bool,
        wildcard: bool,
    },
}

impl Token<'_> {
    fn static_prefix(&self) -> Option<char> {
        match self {
            Self::Literal(text) => text.chars().next(),
            Self::Parameter { separator, .. } => separator.chars().next(),
        }
    }
}

/// 展开占据完整尾段的可选参数，供应用装配检查不同声明是否占用同一路径。
pub(super) fn expand_trailing_optional_paths(uri: &str) -> Vec<String> {
    if !uri.ends_with("?}") {
        return Vec::new();
    }

    let segments: Vec<_> = uri.trim_start_matches('/').split('/').collect();
    let Some(first) = segments.iter().position(|segment| segment.contains('?')) else {
        return Vec::new();
    };
    let optional_names: Option<Vec<_>> = segments[first..]
        .iter()
        .map(|segment| {
            segment
                .strip_prefix('{')
                .and_then(|segment| segment.strip_suffix("?}"))
                .filter(|name| valid_name(name))
        })
        .collect();
    let Some(optional_names) = optional_names else {
        return Vec::new();
    };

    let mut path = format!("/{}", segments[..first].join("/"));
    let mut expanded = Vec::with_capacity(optional_names.len() + 1);
    expanded.push(path.clone());
    for name in optional_names {
        if path != "/" {
            path.push('/');
        }
        write!(path, "{{{name}}}").expect("写入 String 不会失败");
        expanded.push(path.clone());
    }
    expanded.reverse();
    expanded
}

/// 已解析模板的匹配形状，仅移除名称，保留静态文字和通配符。
pub(super) fn unnamed_path_shape(mut uri: &str) -> Option<String> {
    // 完整尾部可选段以展开后的模板参加检查。中间可选段继续按原生规则处理。
    if !uri.contains('{') || uri.contains('?') {
        return None;
    }

    let mut shape = String::with_capacity(uri.len());
    while let Some((literal, tail)) = split_parameter(uri) {
        let (parameter, rest) = tail.split_once('}').expect("路由模板已经过解析");
        // 参数后缀也是原生扩展，例如 /files/{name}.json。
        if !rest.is_empty() && !rest.starts_with('/') {
            return None;
        }
        shape.push_str(literal);
        shape.push('{');
        if parameter.starts_with('*') {
            shape.push('*');
        }
        shape.push('}');
        uri = rest;
    }
    shape.push_str(uri);
    Some(shape)
}

pub(super) struct RoutePattern {
    matcher: Matcher,
    parameters: Arc<[(String, Option<String>)]>,
    uri_without_binding_fields: Option<String>,
}

pub(super) struct PatternCaptures {
    pub(super) values: Vec<(String, String)>,
    pub(super) declared: usize,
    // 仅在声明的路径参数使用了默认值时单独保存实际捕获。
    pub(super) raw: Option<Arc<[(String, String)]>>,
}

impl RoutePattern {
    pub(super) fn compile(
        uri: &str,
        constraints: &HashMap<String, String>,
    ) -> Result<Self, RoutingError> {
        if uri
            .split('/')
            .any(|segment| segment.starts_with([':', '*']))
        {
            return Err(RoutingError::InvalidUri {
                uri: uri.to_owned(),
            });
        }
        Self::compile_pattern(uri, constraints, false)
    }

    pub(super) fn compile_host(
        host: &str,
        constraints: &HashMap<String, String>,
    ) -> Result<Self, RoutingError> {
        if !host.split('.').all(|label| {
            is_host_label(label)
                || label
                    .strip_prefix('{')
                    .and_then(|name| name.strip_suffix('}'))
                    .is_some_and(valid_name)
        }) {
            return Err(RoutingError::InvalidUri {
                uri: host.to_owned(),
            });
        }
        Self::compile_pattern(host, constraints, true)
    }

    fn compile_pattern(
        uri: &str,
        constraints: &HashMap<String, String>,
        host: bool,
    ) -> Result<Self, RoutingError> {
        let invalid = || RoutingError::InvalidUri {
            uri: uri.to_owned(),
        };
        // 超长模板保留正则编译流程，维持原有资源限制及错误行为。
        const MAX_LITERAL_PATH_BYTES: usize = 1024;
        if !host && uri.len() <= MAX_LITERAL_PATH_BYTES && split_parameter(uri).is_none() {
            if !valid_literal(uri) {
                return Err(invalid());
            }
            return Ok(Self {
                matcher: Matcher::Literal(literal_text(uri).into_owned().into_boxed_str()),
                parameters: Arc::default(),
                uri_without_binding_fields: None,
            });
        }
        let mut parameters = Vec::new();
        let mut tokens = Vec::new();
        let mut remaining = uri;
        while let Some((literal, tail)) = split_parameter(remaining) {
            let (placeholder, rest) = tail.split_once('}').ok_or_else(invalid)?;
            let (placeholder, optional) = placeholder
                .strip_suffix('?')
                .map_or((placeholder, false), |name| (name, true));
            let (placeholder, wildcard) = placeholder
                .strip_prefix('*')
                .map_or((placeholder, false), |name| (name, true));
            let (name, field) = placeholder
                .split_once(':')
                .map_or((placeholder, None), |(name, field)| (name, Some(field)));
            if !valid_literal(literal)
                || !valid_name(name)
                || field.is_some_and(|field| !valid_identifier(field))
                || parameters.iter().any(|(previous, _)| *previous == name)
                || wildcard
                    && (host
                        || optional
                        || field.is_some()
                        || !rest.is_empty()
                        || !literal.ends_with('/')
                        || tokens
                            .iter()
                            .any(|token| matches!(token, Token::Parameter { optional: true, .. })))
            {
                return Err(invalid());
            }

            let (literal, separator) = split_separator(literal);
            if !literal.is_empty() {
                tokens.push(Token::Literal(literal));
            }
            tokens.push(Token::Parameter {
                name,
                separator,
                optional,
                wildcard,
            });
            parameters.push((name, field));
            remaining = rest;
        }
        if !valid_literal(remaining) {
            return Err(invalid());
        }
        if !remaining.is_empty() {
            tokens.push(Token::Literal(remaining));
        }

        let uri_without_binding_fields =
            parameters
                .iter()
                .any(|(_, field)| field.is_some())
                .then(|| {
                    let mut path = String::with_capacity(uri.len());
                    for token in &tokens {
                        match token {
                            Token::Literal(text) => path.push_str(text),
                            Token::Parameter {
                                name,
                                separator,
                                optional,
                                wildcard,
                            } => {
                                path.push_str(separator);
                                path.push('{');
                                if *wildcard {
                                    path.push('*');
                                }
                                path.push_str(name);
                                if *optional {
                                    path.push('?');
                                }
                                path.push('}');
                            }
                        }
                    }
                    path
                });
        let optional_start = tokens
            .iter()
            .rposition(|token| !matches!(token, Token::Parameter { optional: true, .. }))
            .map_or(0, |index| index + 1);
        let mut expression = String::from(r"\A");
        let constrained = tokens.iter().any(|token| {
            matches!(token, Token::Parameter { name, .. } if constraints.contains_key(*name))
        });
        let mut structure = (constrained && !host).then(|| String::from(r"\A"));
        let mut encoded_path = (constrained && !host).then(|| String::from(r"\A"));
        let mut capture_callouts = Vec::new();
        for (index, token) in tokens.iter().enumerate() {
            match token {
                Token::Literal(text) => {
                    let literal = regex::escape(&literal_text(text));
                    expression.push_str(&literal);
                    for pattern in structure.iter_mut().chain(encoded_path.iter_mut()) {
                        pattern.push_str(&literal);
                    }
                }
                Token::Parameter {
                    name,
                    separator,
                    wildcard,
                    ..
                } => {
                    let optional = index >= optional_start;
                    let mut separator = *separator;
                    let keeps_slash = index == 0 && optional && separator == "/";
                    if keeps_slash {
                        separator = "";
                    }
                    let default = if *wildcard {
                        ".+".into()
                    } else {
                        let separator = tokens[index + 1..]
                            .iter()
                            .find_map(Token::static_prefix)
                            .filter(|&ch| ch != '/' && SEPARATORS.contains(ch));
                        let excluded = if host { "/." } else { "/" };
                        separator.map_or_else(
                            || format!("[^{excluded}]+"),
                            |ch| format!("[^{excluded}{}]+", regex::escape(&ch.to_string())),
                        )
                    };
                    let custom_constraint = constraints.get(*name).map(String::as_str);
                    let constraint = custom_constraint.unwrap_or(&default);
                    let structural_constraint = if constraint == ".*" { ".*" } else { &default };
                    let separator = regex::escape(separator);
                    // 编码分隔符在解码的正则输入中可出现在普通参数内。
                    // 回调要求实际捕获与掩码结构的每个参数范围一致。
                    for (pattern, rule) in std::iter::once((&mut expression, constraint))
                        .chain(
                            structure
                                .iter_mut()
                                .map(|structure| (structure, structural_constraint)),
                        )
                        .chain(
                            encoded_path
                                .iter_mut()
                                .map(|pattern| (pattern, custom_constraint.unwrap_or(".+"))),
                        )
                    {
                        if keeps_slash {
                            pattern.push('/');
                        }
                        if optional {
                            pattern.push_str("(?:");
                        }
                        write!(pattern, "{separator}(?P<{name}>{rule})")
                            .expect("writing to String");
                    }
                    if let Some(pattern) = &mut encoded_path {
                        pattern.push_str("(?C255)");
                        capture_callouts.push(PCRE_LIMITS.len() + pattern.len());
                    }
                }
            }
        }
        let optional_end = ")?".repeat(tokens.len() - optional_start);
        for pattern in std::iter::once(&mut expression)
            .chain(structure.iter_mut())
            .chain(encoded_path.iter_mut())
        {
            pattern.push_str(&optional_end);
            pattern.push_str(r"\z");
        }
        let compile_linear = |pattern: &str| {
            RegexBuilder::new(pattern)
                .case_insensitive(host)
                .dot_matches_new_line(true)
                .build()
                .map_err(|source| RoutingError::InvalidRoutePattern {
                    uri: uri.to_owned(),
                    source,
                })
        };
        let matcher = if constrained {
            let regex = compile_pcre(&expression, host).map_err(|source| {
                RoutingError::InvalidPcreRoutePattern {
                    uri: uri.to_owned(),
                    source,
                }
            })?;
            Matcher::Pcre {
                regex: Box::new(regex),
                structure: structure.as_deref().map(compile_linear).transpose()?,
                parameter_constraints: if !host
                    && parameters
                        .iter()
                        .any(|(name, _)| !constraints.contains_key(*name))
                {
                    parameters
                        .iter()
                        .filter_map(|(name, _)| constraints.get(*name).map(|rule| (*name, rule)))
                        .map(|(name, rule)| {
                            parameter_constraint(rule).map(|pattern| (name.to_owned(), pattern))
                        })
                        .collect()
                } else {
                    None
                },
                encoded_path: encoded_path.map(|mut expression| {
                    expression.push_str("(?C255)");
                    Box::new(EncodedPathMatcher {
                        expression,
                        capture_callouts,
                        compiled: OnceLock::new(),
                    })
                }),
            }
        } else {
            Matcher::Linear(compile_linear(&expression)?)
        };
        Ok(Self {
            matcher,
            uri_without_binding_fields,
            parameters: parameters
                .into_iter()
                .map(|(name, field)| (name.to_owned(), field.map(str::to_owned)))
                .collect(),
        })
    }

    pub(super) fn matches(&self, path: &str) -> bool {
        match &self.matcher {
            Matcher::Literal(literal) => literal.as_ref() == path,
            Matcher::Linear(regex) => regex.is_match(path),
            Matcher::Pcre { regex, .. } => regex.captures(path.as_bytes()).is_ok_and(|captures| {
                captures.is_some_and(|captures| {
                    self.parameters.iter().all(|(name, _)| {
                        captures
                            .name(name)
                            .is_none_or(|value| std::str::from_utf8(value.as_bytes()).is_ok())
                    })
                })
            }),
        }
    }

    pub(super) fn matches_path(&self, path: &RequestPath<'_>) -> bool {
        let Some(masked) = path.masked() else {
            return self.matches(path.decoded());
        };
        match &self.matcher {
            Matcher::Literal(literal) => literal.as_ref() == masked,
            Matcher::Linear(regex) => regex.is_match(masked),
            Matcher::Pcre { .. } => self.constrained_captures(path, masked).is_some(),
        }
    }

    fn constrained_captures<'a>(
        &self,
        path: &RequestPath<'_>,
        masked: &'a str,
    ) -> Option<regex::Captures<'a>> {
        let Matcher::Pcre {
            regex,
            structure,
            parameter_constraints,
            encoded_path,
        } = &self.matcher
        else {
            return None;
        };
        let structural = structure.as_ref()?.captures(masked)?;
        let matches_full_path = regex
            .captures(path.decoded().as_bytes())
            .ok()
            .flatten()
            .is_some_and(|captures| {
                self.parameters.iter().all(|(name, _)| {
                    structural.name(name).map(|value| value.range())
                        == captures.name(name).map(|value| value.start()..value.end())
                })
            });
        let matches_parameters = || {
            parameter_constraints.as_ref().is_some_and(|constraints| {
                constraints.iter().all(|(name, constraint)| {
                    structural.name(name).is_none_or(|parameter| {
                        path.decoded().get(parameter.range()).is_some_and(|value| {
                            constraint.is_match(value.as_bytes()).unwrap_or(false)
                        })
                    })
                })
            })
        };
        (matches_full_path
            || matches_parameters()
            || encoded_path.as_ref().is_some_and(|matcher| {
                matcher.matches(path.decoded(), &structural, &self.parameters)
            }))
        .then_some(structural)
    }

    pub(super) fn uri_without_binding_fields(&self) -> Option<&str> {
        self.uri_without_binding_fields.as_deref()
    }

    pub(super) fn has_custom_constraints(&self) -> bool {
        matches!(self.matcher, Matcher::Pcre { .. })
    }

    pub(super) fn binding_fields(&self) -> &[(String, Option<String>)] {
        &self.parameters
    }

    pub(super) fn shared_binding_fields(&self) -> Arc<[(String, Option<String>)]> {
        self.parameters.clone()
    }

    pub(super) fn parameters(
        &self,
        path: &str,
        defaults: &HashMap<String, String>,
    ) -> PatternCaptures {
        match &self.matcher {
            Matcher::Literal(_) => self.parameter_values(defaults, |_| None),
            Matcher::Linear(regex) => {
                let captures = regex.captures(path);
                self.parameter_values(defaults, |name| {
                    captures
                        .as_ref()
                        .and_then(|captures| captures.name(name))
                        .map(|value| value.as_str())
                })
            }
            Matcher::Pcre { regex, .. } => {
                let captures = regex.captures(path.as_bytes()).ok().flatten();
                self.parameter_values(defaults, |name| {
                    captures
                        .as_ref()
                        .and_then(|captures| captures.name(name))
                        .and_then(|value| std::str::from_utf8(value.as_bytes()).ok())
                })
            }
        }
    }

    pub(super) fn path_parameters(
        &self,
        path: &RequestPath<'_>,
        defaults: &HashMap<String, String>,
    ) -> PatternCaptures {
        if let Some(captures) = path.masked().and_then(|masked| match &self.matcher {
            Matcher::Linear(regex) => regex.captures(masked),
            Matcher::Pcre { .. } => self.constrained_captures(path, masked),
            Matcher::Literal(_) => None,
        }) {
            return self.parameter_values(defaults, |name| {
                captures
                    .name(name)
                    .and_then(|value| path.decoded().get(value.range()))
            });
        }
        self.parameters(path.decoded(), defaults)
    }

    fn parameter_values<'a>(
        &self,
        defaults: &HashMap<String, String>,
        mut capture: impl FnMut(&str) -> Option<&'a str>,
    ) -> PatternCaptures {
        let mut remaining_defaults = defaults.clone();
        let mut values = Vec::new();
        let mut raw: Option<Vec<_>> = None;
        for (name, _) in &*self.parameters {
            let default = remaining_defaults.remove(name);
            if let Some(value) = capture(name).filter(|value| !value.is_empty()) {
                let value = (name.clone(), value.to_owned());
                if let Some(raw) = &mut raw {
                    raw.push(value.clone());
                }
                values.push(value);
            } else if let Some(value) = default {
                raw.get_or_insert_with(|| values.clone());
                values.push((name.clone(), value));
            }
        }
        let declared = values.len();
        values.extend(remaining_defaults);
        PatternCaptures {
            values,
            declared,
            raw: raw.map(Arc::from),
        }
    }
}

fn parameter_constraint(rule: &str) -> Option<pcre2::bytes::Regex> {
    // 路径级锚点、断言和反向引用依赖完整匹配上下文。
    if rule.contains(['^', '$'])
        || [r"\A", r"\z", r"\b", r"\B"]
            .iter()
            .any(|anchor| rule.contains(anchor))
        || Regex::new(rule).is_err()
    {
        return None;
    }
    compile_pcre(&format!(r"\A(?:{rule})\z"), false).ok()
}

pub(super) fn constraint(name: &str, expression: &str) -> Result<String, RoutingError> {
    let expression = expression
        .strip_prefix('^')
        .or_else(|| expression.strip_prefix(r"\A"))
        .unwrap_or(expression);
    let expression = expression
        .strip_suffix('$')
        .or_else(|| expression.strip_suffix(r"\z"))
        .filter(|prefix| trailing_backslashes(prefix).is_multiple_of(2))
        .unwrap_or(expression);
    let normalized = noncapturing_groups(expression);
    // Route variables contribute captures only when the full path or host is compiled.
    let invalid_syntax = compile_pcre(&normalized, false).is_err_and(|error| {
        !matches!(
            error.code(),
            PCRE_BAD_SUBPATTERN_REFERENCE | PCRE_BAD_RELATIVE_REFERENCE
        )
    });
    if expression.is_empty() || invalid_syntax {
        return Err(RoutingError::InvalidConstraint {
            parameter: name.to_owned(),
            expression: expression.to_owned(),
        });
    }
    Ok(normalized)
}

// Symfony removes unnamed captures before inserting the route parameter's own capture.
fn noncapturing_groups(expression: &str) -> String {
    let bytes = expression.as_bytes();
    let mut normalized = String::new();
    let mut copied = 0;
    let mut cursor = 0;
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'\\' => cursor += 1,
            b'(' if cursor + 2 < bytes.len() => {
                cursor += 1;
                if matches!(bytes[cursor], b'?' | b'*') {
                    cursor += 1;
                } else {
                    normalized.push_str(&expression[copied..cursor]);
                    normalized.push_str("?:");
                    copied = cursor;
                }
            }
            _ => {}
        }
        cursor += 1;
    }
    normalized.push_str(&expression[copied..]);
    normalized
}

fn trailing_backslashes(prefix: &str) -> usize {
    prefix
        .bytes()
        .rev()
        .take_while(|byte| *byte == b'\\')
        .count()
}

pub(super) fn is_host_label(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn valid_name(name: &str) -> bool {
    name != "_fragment" && name.len() <= 32 && valid_identifier(name)
}

fn valid_identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == b'_')
        && bytes.all(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
}

fn valid_literal(text: &str) -> bool {
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '{' | '}' if chars.next() != Some(ch) => return false,
            '?' | '#' => return false,
            _ if ch.is_control() => return false,
            _ => {}
        }
    }
    true
}
