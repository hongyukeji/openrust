use std::borrow::Cow;

use percent_encoding::percent_decode_str;

use crate::http::HttpError;

pub(super) struct RequestPath<'a> {
    decoded: Cow<'a, str>,
    masked: Option<String>,
}

impl<'a> RequestPath<'a> {
    pub(super) fn new(raw: &'a str) -> Result<Self, HttpError> {
        let raw = raw.trim_end_matches('/');
        let raw = if raw.is_empty() { "/" } else { raw };
        let decoded = percent_decode_str(raw)
            .decode_utf8()
            .map_err(|_| HttpError::InvalidRequest)?;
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
                    .map_err(|_| HttpError::InvalidRequest)?
                    .into_owned(),
            )
        } else {
            None
        };
        Ok(Self { decoded, masked })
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
