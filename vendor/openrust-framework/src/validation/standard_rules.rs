use super::{ValidationError, ValidationResult, Value};
use bigdecimal::BigDecimal;

fn numeric_text(value: &Value) -> Option<String> {
    let raw = match value {
        Value::Number(value) if value.is_f64() => {
            crate::support::php_float_string(value.as_f64().unwrap())
        }
        Value::Number(value) => value.to_string(),
        Value::String(value) => value
            .trim_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c'])
            .to_owned(),
        _ => return None,
    };
    static SYNTAX: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let syntax = SYNTAX.get_or_init(|| {
        regex::Regex::new(r"\A[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?\z")
            .expect("固定数值语法有效")
    });
    syntax.is_match(&raw).then_some(raw)
}

pub(super) fn numeric(value: &Value) -> bool {
    numeric_text(value).is_some()
}

pub(super) fn number(value: &Value) -> Option<BigDecimal> {
    // 复用十进制定点数，不能把超出 f64 精度的阈值舍入后比较。
    numeric_text(value)?.parse().ok()
}

pub(super) fn check_exponent(value: &Value) -> ValidationResult<()> {
    numeric_text(value).map_or(Ok(()), |raw| check_numeric_exponent(&raw))
}

pub(super) fn check_numeric_exponent(raw: &str) -> ValidationResult<()> {
    if let Some((_, exponent)) = raw.split_once(['e', 'E'])
        && !exponent
            .parse::<i32>()
            .is_ok_and(|exponent| (-1000..=1000).contains(&exponent))
    {
        return Err(ValidationError::Execution {
            source: std::io::Error::other("科学计数法的指数超出允许范围 -1000 至 1000").into(),
        });
    }
    Ok(())
}

pub(crate) fn regex(pattern: &str) -> ValidationResult<pcre2::bytes::Regex> {
    let pattern = pattern.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let delimiter = pattern.chars().next().ok_or(ValidationError::InvalidRule)?;
    if !delimiter.is_ascii()
        || delimiter.is_ascii_alphanumeric()
        || matches!(delimiter, '\\' | '\0')
        || delimiter.is_whitespace()
    {
        return Err(ValidationError::InvalidRule);
    }
    let closing = match delimiter {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '<' => '>',
        other => other,
    };
    let mut chars = pattern.char_indices();
    chars.next();
    let mut depth = 1;
    let end = loop {
        let (index, ch) = chars.next().ok_or(ValidationError::InvalidRule)?;
        if ch == '\\' {
            chars.next();
        } else if ch == closing {
            depth -= 1;
            if depth == 0 {
                break index;
            }
        } else if ch == delimiter {
            depth += 1;
        }
    };
    let modifiers = &pattern[end + closing.len_utf8()..];
    if modifiers
        .chars()
        .any(|ch| !"imsxuAUJnDSXr \n\r".contains(ch))
    {
        return Err(ValidationError::InvalidRule);
    }
    let body = &pattern[delimiter.len_utf8()..end];
    let unicode = modifiers.contains('u');
    pcre2::bytes::RegexBuilder::new()
        .caseless(modifiers.contains('i'))
        .multi_line(modifiers.contains('m'))
        .no_auto_capture(modifiers.contains('n'))
        .dotall(modifiers.contains('s'))
        .extended(modifiers.contains('x'))
        .anchored(modifiers.contains('A'))
        .dollar_endonly(modifiers.contains('D'))
        .caseless_restrict(modifiers.contains('r'))
        .ungreedy(modifiers.contains('U'))
        .utf(unicode)
        .ucp(unicode)
        .never_backslash_c(unicode)
        .duplicate_names(modifiers.contains('J'))
        .build(body)
        .map_err(|_| ValidationError::InvalidRule)
}

pub(super) fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(value) => Some(value.clone()),
        Value::Number(value) if value.is_f64() => Some(crate::support::php_float_string(
            value.as_f64().expect("浮点数值"),
        )),
        Value::Number(value) => Some(value.to_string()),
        Value::Bool(value) => Some(if *value { "1" } else { "" }.into()),
        Value::Null => Some(String::new()),
        _ => None,
    }
}

pub(super) fn json_syntax(text: &str) -> bool {
    if serde_json::from_str::<Value>(text).is_ok() {
        return true;
    }
    // 忽略值的解析器会核对数字语法，但不检查数字能否表示或字符串的代理对。
    if serde_json::from_str::<serde::de::IgnoredAny>(text).is_err() {
        return false;
    }
    static TOKENS: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let tokens = TOKENS.get_or_init(|| {
        regex::Regex::new(
            r#""(?:[^"\\]|\\(?s:.))*"|-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?"#,
        )
        .expect("固定 JSON 字符串和数字格式")
    });
    let masked = tokens.replace_all(text, |captures: &regex::Captures<'_>| {
        let token = &captures[0];
        if token.starts_with('"') {
            token.to_owned()
        } else {
            "0".to_owned()
        }
    });
    // 完整解析仍检查字符串和现有的容器深度限制。
    serde_json::from_str::<Value>(&masked).is_ok()
}

pub(super) fn date(value: &str) -> bool {
    crate::support::calendar::valid_date(value)
}
