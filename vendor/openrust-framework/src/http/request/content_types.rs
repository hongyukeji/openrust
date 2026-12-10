use std::collections::BTreeMap;

use ::http::header::{ACCEPT, CONTENT_TYPE};

use super::{HeaderMap, Request};

impl Request {
    /// Returns the Accept entries in descending quality order.
    pub fn get_acceptable_content_types(&self) -> &[String] {
        self.acceptable_content_types
            .get_or_init(|| parse_accept(self.headers()))
    }

    /// 读取所有 Accept 请求头中允许的媒体类型，按质量降序排列。
    pub fn acceptable_types(&self) -> Vec<String> {
        let mut types: Vec<_> = self
            .headers()
            .get_all(ACCEPT)
            .iter()
            .filter_map(|header| header.to_str().ok())
            .flat_map(|header| split_header(header, ','))
            .filter_map(|item| {
                let mut parts = split_header(item, ';');
                let kind = parts.next()?.trim();
                let quality = parts
                    .filter_map(|parameter| parameter.trim().split_once('='))
                    .filter(|(name, _)| name.eq_ignore_ascii_case("q"))
                    .find_map(|(_, value)| value.trim().parse::<f32>().ok())
                    .unwrap_or(1.0);
                (!kind.is_empty() && quality > 0.0).then(|| (kind.to_ascii_lowercase(), quality))
            })
            .collect();
        types.sort_by(|left, right| right.1.total_cmp(&left.1));
        types.into_iter().map(|(kind, _)| kind).collect()
    }

    /// 检查是否接受任一媒体类型或常用扩展名。
    pub fn accepts(&self, content_types: &[&str]) -> bool {
        !self.headers().contains_key(ACCEPT)
            || self.acceptable_types().iter().any(|range| {
                wildcard(range)
                    || content_types
                        .iter()
                        .any(|kind| media_range_matches(range, &full_type(kind)))
            })
    }

    /// 按客户端的质量值与请求头顺序选择服务器提供的类型。
    pub fn prefers<'a>(&self, content_types: &[&'a str]) -> Option<&'a str> {
        self.acceptable_types().iter().find_map(|range| {
            if wildcard(range) {
                return content_types.first().copied();
            }
            content_types.iter().copied().find(|kind| {
                let kind = full_type(kind);
                media_range_matches(range, &kind) || media_range_matches(&kind, range)
            })
        })
    }

    /// 检查请求是否未限制媒体类型，或把通配符设为首选。
    pub fn accepts_any_content_type(&self) -> bool {
        self.headers()
            .get_all(ACCEPT)
            .iter()
            .all(|value| value.as_bytes().iter().all(u8::is_ascii_whitespace))
            || self
                .acceptable_types()
                .first()
                .is_some_and(|range| wildcard(range))
    }

    pub fn accepts_json(&self) -> bool {
        self.accepts(&["application/json"])
    }

    pub fn accepts_html(&self) -> bool {
        self.accepts(&["text/html"])
    }

    pub fn accepts_markdown(&self) -> bool {
        self.accepts(&["text/markdown"])
    }

    /// Tests whether the preferred Accept entry indicates JSON.
    pub fn wants_json(&self) -> bool {
        self.acceptable_types()
            .first()
            .is_some_and(|entry| contains_json(entry))
    }

    /// Tests whether the preferred Accept entry indicates Markdown.
    pub fn wants_markdown(&self) -> bool {
        self.acceptable_types()
            .first()
            .is_some_and(|entry| entry == "text/markdown")
    }

    /// 检查当前 API 路由或请求内容协商是否要求 JSON 响应。
    pub fn expects_json(&self) -> bool {
        if self
            .current_route()
            .is_some_and(|route| route.group() == Some(crate::routing::Group::Api))
        {
            return true;
        }
        let acceptable = self.acceptable_types();
        let preferred = acceptable.first().map(String::as_str);
        preferred.is_some_and(contains_json)
            || (self.ajax() && self.header("x-inertia").is_none() && preferred.is_none_or(wildcard))
    }

    /// Tests whether the request declares a JSON body.
    pub fn is_json(&self) -> bool {
        self.headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(contains_json)
    }

    /// Compares a media type with an exact or structured-suffix type.
    pub fn matches_type(actual: &str, content_type: &str) -> bool {
        matches_type(actual, content_type)
    }

    /// Returns the first recognized response format, or the supplied fallback.
    pub fn format<'a>(&self, default: &'a str) -> &'a str {
        self.get_acceptable_content_types()
            .iter()
            .find_map(|entry| format_for_mime(entry))
            .unwrap_or(default)
    }
}

fn contains_json(value: &str) -> bool {
    value.contains("/json") || value.contains("+json")
}

fn wildcard(range: &str) -> bool {
    matches!(range, "*" | "*/*")
}

fn full_type(kind: &str) -> String {
    if kind.contains('/') {
        kind.to_ascii_lowercase()
    } else {
        mime_guess::from_ext(kind)
            .first_raw()
            .unwrap_or(kind)
            .to_owned()
    }
}

fn media_range_matches(range: &str, kind: &str) -> bool {
    if range == kind {
        return true;
    }
    let (range_type, range_subtype) = range.split_once('/').unwrap_or((range, ""));
    let (kind_type, kind_subtype) = kind.split_once('/').unwrap_or((kind, ""));
    range_type == kind_type
        && (range_subtype == "*"
            || kind_subtype
                .strip_suffix(range_subtype)
                .is_some_and(|prefix| prefix.ends_with('+')))
}

pub(super) fn parse_accept(headers: &HeaderMap) -> Vec<String> {
    let Some(raw) = headers.get(ACCEPT).and_then(|value| value.to_str().ok()) else {
        return Vec::new();
    };
    let items = split_header(raw, ',');
    let mut deduplicated = BTreeMap::new();
    for (index, item) in items.enumerate() {
        let mut segments = split_header(item, ';').map(str::trim);
        let value = segments.next().unwrap_or_default();
        if value.is_empty() {
            continue;
        }
        let mut params = BTreeMap::new();
        let mut quality = 1.0_f64;
        for segment in segments {
            let (name, value) = segment
                .split_once('=')
                .map_or((segment, None), |(name, value)| (name, Some(value)));
            let name = name.trim().to_ascii_lowercase();
            let value = value.map_or_else(|| "1".to_owned(), |value| unquote(value.trim()));
            if name == "q" {
                quality = php_float(&value);
            } else if !name.is_empty() {
                params.insert(name, value);
            }
        }
        let mut key = unquote(value);
        for (name, value) in params {
            key.push(';');
            key.push_str(&name);
            key.push('=');
            if value
                .chars()
                .any(|character| character.is_whitespace() || ";,=".contains(character))
            {
                key.push('"');
                for character in value.chars() {
                    if character == '"' || character == '\\' {
                        key.push('\\');
                    }
                    key.push(character);
                }
                key.push('"');
            } else {
                key.push_str(&value);
            }
        }
        deduplicated.insert(key, (quality, index));
    }
    let mut items: Vec<_> = deduplicated.into_iter().collect();
    items.sort_by(
        |(_, (left_quality, left_index)), (_, (right_quality, right_index))| {
            // Equal quality keeps the original position, including signed zero.
            right_quality
                .partial_cmp(left_quality)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(left_index.cmp(right_index))
        },
    );
    items.into_iter().map(|(key, _)| key).collect()
}

fn unquote(value: &str) -> String {
    let Some(value) = value.strip_prefix('"') else {
        return value.to_owned();
    };
    let value = value.strip_suffix('"').unwrap_or(value);
    let mut result = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character == '\\' {
            result.push(characters.next().unwrap_or('\\'));
        } else {
            result.push(character);
        }
    }
    result
}

// PHP casts the numeric prefix and treats textual NaN and INF as zero.
fn php_float(value: &str) -> f64 {
    let value = value.trim_start();
    let bytes = value.as_bytes();
    let mut end = usize::from(
        bytes
            .first()
            .is_some_and(|byte| matches!(byte, b'+' | b'-')),
    );
    let mut digits = 0;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
        digits += 1;
    }
    if bytes.get(end) == Some(&b'.') {
        end += 1;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return 0.0;
    }
    if bytes
        .get(end)
        .is_some_and(|byte| matches!(byte, b'e' | b'E'))
    {
        let exponent = end;
        end += 1;
        if bytes
            .get(end)
            .is_some_and(|byte| matches!(byte, b'+' | b'-'))
        {
            end += 1;
        }
        let first_digit = end;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        if end == first_digit {
            end = exponent;
        }
    }
    value[..end].parse().unwrap_or(0.0)
}

fn split_header(value: &str, separator: char) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    let mut escaped = false;
    value.split(move |character| {
        if escaped {
            escaped = false;
        } else if character == '\\' && quoted {
            escaped = true;
        } else if character == '"' {
            quoted = !quoted;
        } else {
            return character == separator && !quoted;
        }
        false
    })
}

fn strip_params(value: &str) -> &str {
    value
        .split_once(';')
        .map_or(value, |(value, _)| value.trim())
}

fn matches_type(actual: &str, requested: &str) -> bool {
    actual == requested
        || actual.split_once('/').is_some_and(|(main, suffix)| {
            requested
                .split_once(&format!("{main}/"))
                .is_some_and(|(_, rest)| {
                    rest.rfind(&format!("+{suffix}"))
                        .is_some_and(|index| index > 0)
                })
        })
}

pub(super) const FORMATS: &[(&str, &[&str])] = &[
    ("html", &["text/html", "application/xhtml+xml"]),
    ("txt", &["text/plain"]),
    (
        "js",
        &[
            "application/javascript",
            "application/x-javascript",
            "text/javascript",
        ],
    ),
    ("css", &["text/css"]),
    ("json", &["application/json", "application/x-json"]),
    ("jsonld", &["application/ld+json"]),
    ("xml", &["text/xml", "application/xml", "application/x-xml"]),
    ("rdf", &["application/rdf+xml"]),
    ("atom", &["application/atom+xml"]),
    ("rss", &["application/rss+xml"]),
    (
        "form",
        &["application/x-www-form-urlencoded", "multipart/form-data"],
    ),
    ("soap", &["application/soap+xml"]),
    ("problem", &["application/problem+json"]),
    ("hal", &["application/hal+json", "application/hal+xml"]),
    ("jsonapi", &["application/vnd.api+json"]),
    ("yaml", &["text/yaml", "application/x-yaml"]),
    ("wbxml", &["application/vnd.wap.wbxml"]),
    ("pdf", &["application/pdf"]),
    ("csv", &["text/csv"]),
];

pub(super) fn format_for_mime(mime: &str) -> Option<&'static str> {
    let canonical = strip_params(mime);
    if let Some((format, _)) = FORMATS.iter().find(|(_, types)| types.contains(&canonical)) {
        return Some(format);
    }
    format_for_suffix(canonical)
}

pub(super) fn format_for_suffix(canonical: &str) -> Option<&'static str> {
    let suffix = canonical.strip_prefix("application/")?.rsplit_once('+')?.1;
    Some(match suffix {
        "json" => "json",
        "xml" | "wbxml" => "xml",
        "xhtml" => "html",
        "cbor" => "cbor",
        "zip" => "zip",
        "ber" | "der" => "asn1",
        "tlv" => "tlv",
        "yaml" => "yaml",
        _ => return None,
    })
}
