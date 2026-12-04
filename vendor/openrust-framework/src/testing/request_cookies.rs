use std::{
    collections::{BTreeMap, HashSet},
    time::SystemTime,
};

use http::{HeaderName, HeaderValue, header};
use percent_encoding::{NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

use crate::http::Body;

use super::TestResponse;

#[derive(Clone)]
pub(super) struct ResponseCookie {
    name: String,
    wire: String,
    expires: Option<SystemTime>,
    removed: bool,
}

impl ResponseCookie {
    fn from_header(response: &TestResponse, value: &HeaderValue) -> Option<Self> {
        let header = value.to_str().ok()?;
        let pair = header.split(';').next()?.trim();
        let (name, _) = pair.split_once('=')?;
        let name = percent_decode_str(name).decode_utf8().ok()?.into_owned();
        let (expires, removed) = response.cookie_expiration_at_receipt(header);
        Some(Self {
            name,
            wire: pair.to_owned(),
            expires,
            removed,
        })
    }
}

/// 仅由测试请求构建器设置，允许在测试中直接提供指定 Cookie 的明文值。
#[derive(Clone)]
pub(crate) struct PlaintextRequestCookies(pub(crate) HashSet<String>);

#[derive(Clone)]
struct RequestCookie {
    wire: String,
    expires: Option<SystemTime>,
    plaintext: bool,
}

#[derive(Clone, Default)]
pub(super) struct RequestCookies(BTreeMap<String, RequestCookie>);

impl RequestCookies {
    pub(super) fn insert(&mut self, name: &str, value: &str) {
        assert!(
            HeaderName::from_bytes(name.as_bytes()).is_ok(),
            "无效的测试 Cookie 名称"
        );
        let value = utf8_percent_encode(value, NON_ALPHANUMERIC);
        self.0.insert(
            name.to_owned(),
            RequestCookie {
                wire: format!("{name}={value}"),
                expires: None,
                plaintext: true,
            },
        );
    }

    pub(super) fn receive(&mut self, response: &TestResponse, came_from_redirect: bool) {
        let previous = (!came_from_redirect)
            .then_some(response.earlier_cookies.iter().cloned())
            .into_iter()
            .flatten();
        let now = response.assertion_time();
        for received in previous.chain(response.outgoing_cookies()) {
            if !came_from_redirect
                && self
                    .0
                    .get(&received.name)
                    .is_some_and(|cookie| cookie.plaintext)
            {
                continue;
            }
            if received.removed || received.expires.is_some_and(|expires| expires <= now) {
                self.0.remove(&received.name);
                continue;
            }
            self.0.insert(
                received.name,
                RequestCookie {
                    wire: received.wire,
                    expires: received.expires,
                    plaintext: false,
                },
            );
        }
    }

    pub(super) fn apply(
        &self,
        request: &mut http::Request<Body>,
        now: SystemTime,
    ) -> Result<(), http::header::InvalidHeaderValue> {
        let mut values = Vec::new();
        let mut plaintext = HashSet::new();
        for (name, cookie) in &self.0 {
            if cookie.expires.is_some_and(|expires| expires <= now) {
                continue;
            }
            values.push(cookie.wire.as_str());
            if cookie.plaintext {
                plaintext.insert(name.replace('.', "_"));
            }
        }
        if values.is_empty() {
            return Ok(());
        }
        let supplied: Vec<_> = request
            .headers()
            .get_all(header::COOKIE)
            .iter()
            .cloned()
            .collect();
        let combined = HeaderValue::from_str(&values.join("; "))?;
        request.headers_mut().insert(header::COOKIE, combined);
        for header in supplied {
            request.headers_mut().append(header::COOKIE, header);
        }
        if !plaintext.is_empty() {
            request
                .extensions_mut()
                .insert(PlaintextRequestCookies(plaintext));
        }
        Ok(())
    }
}

impl TestResponse {
    pub(super) fn outgoing_cookies(&self) -> impl Iterator<Item = ResponseCookie> + '_ {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|header| ResponseCookie::from_header(self, header))
    }

    pub(super) fn inherit_redirect_metadata(&mut self, previous: &mut Self) {
        let mut earlier = std::mem::take(&mut previous.earlier_cookies);
        earlier.extend(previous.outgoing_cookies());
        self.earlier_cookies = earlier;
        self.prepend_reports(previous);
    }
}
