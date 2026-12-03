use std::borrow::Cow;

use percent_encoding::percent_decode_str;

use crate::http::HttpError;

pub(super) struct RequestPath<'a> {
    decoded: Cow<'a, str>,
    masked: Option<String>,
}

impl<'a> RequestPath<'a> {
    pub(super) fn new(raw: &'a str) -> Result<Self, HttpError> {
        let raw = trim_trailing_slashes(raw);
        let decoded = percent_decode_str(raw)
            .decode_utf8()
            .map_err(|_| HttpError::NotFound)?;
        let masked = if matches!(&decoded, Cow::Owned(_))
            && raw
                .as_bytes()
                .windows(3)
                .any(|token| token.eq_ignore_ascii_case(b"%2f"))
        {
            // 掩码与解码路径等长，仅供结构匹配。路由字面量不能包含控制字符。
            let raw = raw.replace("%2f", "%00").replace("%2F", "%00");
            Some(
                percent_decode_str(&raw)
                    .decode_utf8()
                    .map_err(|_| HttpError::NotFound)?
                    .into_owned(),
            )
        } else {
            None
        };
        Ok(Self { decoded, masked })
    }

    /// 无法解码时，仅借用原始路径供结构及方法选择使用。
    pub(super) fn for_method_lookup(raw: &'a str) -> Self {
        Self {
            decoded: Cow::Borrowed(trim_trailing_slashes(raw)),
            masked: None,
        }
    }

    pub(super) fn decoded(&self) -> &str {
        &self.decoded
    }

    pub(super) fn masked(&self) -> Option<&str> {
        self.masked.as_deref()
    }

    pub(super) fn matching(&self) -> &str {
        self.masked().unwrap_or_else(|| self.decoded())
    }
}

fn trim_trailing_slashes(raw: &str) -> &str {
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() { "/" } else { trimmed }
}
