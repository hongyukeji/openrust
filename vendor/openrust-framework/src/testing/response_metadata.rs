use super::{TestResponse, json_assertions::value_at_path};
use crate::{
    contracts::routing::UrlGenerator as _,
    cookie::{Cookie, CookieError, CookieOptions, CookieValuePrefix, SameSite},
    database::{
        Value as DatabaseValue,
        eloquent::{Collection, Model, model_identity},
    },
    http::{Body, Request, ResponseKind},
    routing::{RouteParameter, SignatureMode, SignatureQueryFilter, UrlResult},
    view::ViewValue,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    borrow::Cow,
    time::{Duration, SystemTime},
};

pub(super) fn resolve_url(base: Option<&str>, target: &str) -> Option<url::Url> {
    match base {
        Some(base) => url::Url::parse(base).and_then(|url| url.join(target)).ok(),
        None => url::Url::parse(target).ok(),
    }
}

/// `assert_view_has_all_with` 批量检查的单项视图预期。
pub enum ViewExpectation<'a> {
    Present(&'a str),
    Equals(&'a str, &'a ViewValue),
    Matches(&'a str, &'a dyn Fn(&ViewValue) -> bool),
}

/// 测试响应的只读顶层值。JSON 字符串的下标按字节读取。
#[derive(Debug, PartialEq)]
pub enum ResponseOffset<'a> {
    Json(&'a Value),
    View(&'a ViewValue),
    Byte(u8),
}

impl TestResponse {
    /// 使用字面键读取视图数据或 JSON 顶层值，区分空值与缺失键。
    #[track_caller]
    pub fn offset_get(&self, key: &str) -> Option<ResponseOffset<'_>> {
        if let Some(view) = &self.original_view {
            return view.data.get(key).map(ResponseOffset::View);
        }

        match self.json_value() {
            Value::Object(values) => values.get(key).map(ResponseOffset::Json),
            Value::Array(values) if crate::support::data_integer_key(key) => values
                .get(key.parse::<usize>().ok()?)
                .map(ResponseOffset::Json),
            Value::String(value) => {
                let offset = key
                    .trim_matches(|ch: char| ch.is_ascii_whitespace() || ch == '\u{000b}')
                    .parse::<isize>()
                    .ok()?;
                let index = if offset < 0 {
                    value.len().checked_sub(offset.unsigned_abs())?
                } else {
                    offset.unsigned_abs()
                };
                value
                    .as_bytes()
                    .get(index)
                    .copied()
                    .map(ResponseOffset::Byte)
            }
            _ => None,
        }
    }

    /// 按 `isset` 语义判断顶层键是否存在且值非空。
    #[track_caller]
    pub fn offset_exists(&self, key: &str) -> bool {
        match self.offset_get(key) {
            Some(ResponseOffset::View(value)) => !value.is_null(),
            Some(ResponseOffset::Json(value)) => !value.is_null(),
            Some(ResponseOffset::Byte(_)) => true,
            None => false,
        }
    }

    pub(super) fn assertion_time(&self) -> SystemTime {
        self.clock.now().unwrap_or_else(jiff::Timestamp::now).into()
    }

    #[track_caller]
    pub(super) fn urls(&self) -> &crate::routing::UrlGenerator {
        self.urls
            .as_ref()
            .unwrap_or_else(|| panic!("响应没有 URL 生成器快照\n{}", self.response_diagnostic()))
    }

    #[track_caller]
    pub(super) fn redirect_url(&self, result: UrlResult<String>, message: &str) -> String {
        result.unwrap_or_else(|error| panic!("{message}，{error}\n{}", self.response_diagnostic()))
    }

    #[track_caller]
    pub fn assert_location(&self, uri: &str) -> &Self {
        let location = self
            .headers
            .get("location")
            .map(|header| {
                std::str::from_utf8(header.as_bytes()).unwrap_or_else(|_| {
                    panic!(
                        "重定向地址无法读作 HTTP 头字段文本\n{}",
                        self.response_diagnostic()
                    )
                })
            })
            .unwrap_or_default();
        assert_eq!(
            self.redirect_url(self.urls().to(uri, &[], None), "预期重定向地址无效"),
            self.redirect_url(self.urls().to(location, &[], None), "实际重定向地址无效"),
            "重定向地址不匹配\n{}",
            self.response_diagnostic()
        );
        self
    }

    /// 按当前请求的来源和路径解析 Location，再检查目标 URL。
    #[track_caller]
    pub fn assert_redirect_to(&self, expected: impl AsRef<str>) -> &Self {
        let expected = expected.as_ref();
        let actual = self.assert_redirect_location();
        let root = self
            .urls
            .as_ref()
            .and_then(|urls| urls.to("/", &[], None).ok());
        let current = self.urls.as_ref().and_then(|urls| urls.current().ok());
        let expected_url = resolve_url(root.as_deref(), expected);
        assert!(
            expected_url.is_some() && resolve_url(current.as_deref(), actual) == expected_url,
            "重定向目标应为 {expected}，实际为 {actual}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 检查可读取的重定向地址是否包含指定文本，区分大小写。
    #[track_caller]
    pub fn assert_redirect_contains(&self, text: &str) -> &Self {
        let location = self.assert_redirect_location();
        assert!(
            location.contains(text),
            "重定向地址 {location} 缺少子串 {text:?}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 检查响应是否跳回请求的 Referer。
    #[track_caller]
    pub fn assert_redirect_back(&self) -> &Self {
        let referer = self.referer.as_deref().unwrap_or_else(|| {
            panic!(
                "请求缺少 Referer，请使用 TestRequest::from 指定来源页{}",
                self.response_diagnostic()
            )
        });
        self.assert_redirect_to(referer)
    }

    /// 检查回访地址及指定字段的默认验证错误。
    #[track_caller]
    pub fn assert_redirect_back_with_errors(&self, fields: &[&str]) -> &Self {
        self.assert_redirect_back().assert_invalid(fields)
    }

    /// 检查回访地址，并断言默认表单和响应 JSON 均无验证错误。
    #[track_caller]
    pub fn assert_redirect_back_without_errors(&self) -> &Self {
        self.assert_redirect_back().assert_valid(&[])
    }

    #[track_caller]
    pub fn assert_redirect_to_action(
        &self,
        action: &str,
        parameters: &[RouteParameter<'_>],
    ) -> &Self {
        let target = self.redirect_url(
            self.urls().action(action, parameters, true),
            "无法生成预期动作地址",
        );
        self.assert_redirect().assert_location(&target)
    }

    /// 核对具名路由的签名与到期时间，可显式选择相对签名或省略目标比较。
    #[track_caller]
    pub fn assert_redirect_to_named_signed_route(
        &self,
        name: Option<&str>,
        parameters: &[RouteParameter<'_>],
        absolute: bool,
    ) -> &Self {
        let mode = if absolute {
            SignatureMode::Absolute
        } else {
            SignatureMode::Relative
        };
        let location = self.assert_redirect_location();
        self.assert_signed_location(location, mode);
        if let Some(name) = name {
            let expected = self
                .urls()
                .route(name, parameters, true)
                .unwrap_or_else(|error| {
                    panic!(
                        "无法生成预期签名路由，{error}\n{}",
                        self.response_diagnostic()
                    )
                });
            self.assert_signed_target(location, &expected);
        }
        self
    }

    #[track_caller]
    pub(super) fn assert_signed_location(&self, location: &str, mode: SignatureMode) {
        let (parts, _) = ::http::Request::get(location)
            .body(())
            .unwrap_or_else(|error| {
                panic!(
                    "签名重定向地址无效，{error}\n{}",
                    self.response_diagnostic()
                )
            })
            .into_parts();
        let request = Request::from_parts(parts, Body::empty());
        assert!(
            self.urls()
                .valid_signature_at(
                    &request,
                    mode,
                    SignatureQueryFilter::Keys(&[]),
                    self.assertion_time()
                )
                .unwrap_or_else(|error| {
                    panic!(
                        "无法验证重定向签名，{error}\n{}",
                        self.response_diagnostic()
                    )
                }),
            "重定向签名无效或已过期\n{}",
            self.response_diagnostic()
        );
    }

    #[track_caller]
    fn assert_signed_target(&self, location: &str, expected: &str) {
        let (base, query) = location.split_once('?').unwrap_or((location, ""));
        let parameters: Vec<_> = url::form_urlencoded::parse(query.as_bytes())
            .filter(|(key, _)| key != "signature" && key != "expires")
            .map(|(key, value)| RouteParameter::named(key.into_owned(), value.into_owned()))
            .collect();
        let actual = self
            .urls()
            .query(base, &parameters, &[], None)
            .unwrap_or_else(|error| {
                panic!(
                    "无法规范化签名重定向地址，{error}\n{}",
                    self.response_diagnostic()
                )
            });
        let expected = self.urls().to(expected, &[], None).unwrap_or_else(|error| {
            panic!(
                "无法规范化预期签名路由，{error}\n{}",
                self.response_diagnostic()
            )
        });
        assert_eq!(
            expected,
            actual,
            "签名重定向路由不匹配\n{}",
            self.response_diagnostic()
        );
    }

    pub(super) fn raw_cookie(&self, name: &str) -> Option<&str> {
        self.headers
            .get_all("set-cookie")
            .iter()
            .filter_map(|header| header.to_str().ok())
            .find(|header| {
                header
                    .split(';')
                    .next()
                    .and_then(|pair| pair.split_once('='))
                    .is_some_and(|(key, _)| {
                        percent_encoding::percent_decode_str(key.trim())
                            .decode_utf8()
                            .is_ok_and(|key| key == name)
                    })
            })
    }

    fn cookie_lifetime(cookie: &str) -> (Option<SystemTime>, Option<i64>) {
        let mut expires = None;
        let mut max_age = None;
        for attribute in cookie.split(';').skip(1) {
            if let Some((key, value)) = attribute.trim().split_once('=') {
                let key = key.trim();
                let value = value.trim().trim_matches('"');
                if key.eq_ignore_ascii_case("max-age") {
                    max_age = value.parse::<i64>().ok();
                } else if key.eq_ignore_ascii_case("expires") {
                    expires = httpdate::parse_http_date(value).ok().or_else(|| {
                        cookie_wire::Cookie::parse(cookie)
                            .ok()?
                            .expires_datetime()
                            .map(SystemTime::from)
                    });
                }
            }
        }
        (expires, max_age)
    }

    fn cookie_expiration(
        &self,
        expires: Option<SystemTime>,
        max_age: Option<i64>,
    ) -> Option<SystemTime> {
        let Some(seconds) = max_age else {
            return expires;
        };
        let base = self.response_time;
        // 已经过期的显式日期保留原值，例如同时发送 Max-Age=0 的删除 Cookie。
        if seconds <= 0 && expires.is_some_and(|time| time <= base) {
            return expires;
        }
        let delta = Duration::from_secs(seconds.unsigned_abs());
        if seconds >= 0 {
            base.checked_add(delta)
        } else {
            base.checked_sub(delta)
        }
    }

    pub(super) fn cookie_expiration_at_receipt(&self, cookie: &str) -> (Option<SystemTime>, bool) {
        let (expires, max_age) = Self::cookie_lifetime(cookie);
        let expires = self.cookie_expiration(expires, max_age);
        let removed = max_age.is_some_and(|age| age <= 0)
            || expires.is_some_and(|time| time < self.response_time);
        (expires, removed)
    }

    pub(super) fn decode_cookie_value(header: &str) -> Result<Cow<'_, str>, CookieError> {
        let (_, raw_value) = header
            .split(';')
            .next()
            .and_then(|pair| pair.split_once('='))
            .ok_or(CookieError)?;
        let raw_value = raw_value.trim();
        let raw_value = raw_value
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .unwrap_or(raw_value);
        percent_encoding::percent_decode_str(raw_value)
            .decode_utf8()
            .map_err(|_| CookieError)
    }

    /// 读取第一个同名响应 Cookie，可解析框架加密的值。
    pub fn get_cookie(&self, name: &str, decrypt: bool) -> Result<Option<Cookie>, CookieError> {
        let Some(header) = self.raw_cookie(name) else {
            return Ok(None);
        };
        let value = Self::decode_cookie_value(header)?;
        let clear;
        let value = if decrypt {
            let encrypter = self.encrypter.as_ref().ok_or(CookieError)?;
            clear = encrypter.decrypt_string(&value).map_err(|_| CookieError)?;
            let value = CookieValuePrefix::validate(name, &clear, encrypter.get_all_keys())
                .ok_or(CookieError)?;
            std::str::from_utf8(value).map_err(|_| CookieError)?
        } else {
            value.as_ref()
        };
        let mut options = CookieOptions {
            secure: Some(false),
            http_only: false,
            ..CookieOptions::default()
        };
        for attribute in header.split(';').skip(1) {
            let attribute = attribute.trim();
            let (key, value) = attribute.split_once('=').unwrap_or((attribute, ""));
            match key.to_ascii_lowercase().as_str() {
                "path" => options.path = Some(value.to_owned()),
                "domain" => options.domain = Some(value.to_owned()),
                "secure" => options.secure = Some(true),
                "httponly" => options.http_only = true,
                "partitioned" => options.partitioned = true,
                "samesite" => {
                    options.same_site = match value.to_ascii_lowercase().as_str() {
                        "lax" => Some(SameSite::Lax),
                        "strict" => Some(SameSite::Strict),
                        "none" => Some(SameSite::None),
                        _ => None,
                    };
                }
                _ => {}
            }
        }
        let (expires, _) = self.cookie_expiration_at_receipt(header);
        Cookie::from_received(name, value, expires, options).map(Some)
    }

    /// 获取第一个同名响应 Cookie 的值。能解密时返回明文。
    pub fn cookie(&self, name: &str) -> Option<String> {
        self.get_cookie(name, true)
            .ok()
            .flatten()
            .or_else(|| self.get_cookie(name, false).ok().flatten())
            .and_then(|cookie| cookie.value().map(str::to_owned))
    }

    /// 检查响应在发出时设置了有效的 Cookie。
    #[track_caller]
    pub fn assert_cookie_present(&self, name: &str) -> &Self {
        let present = self
            .raw_cookie(name)
            .is_some_and(|cookie| !self.cookie_expiration_at_receipt(cookie).1);
        assert!(
            present,
            "响应没有设置有效的 Cookie {name}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 检查响应在接收时发出了删除 Cookie 的指令。
    #[track_caller]
    pub fn assert_cookie_expired(&self, name: &str) -> &Self {
        let cookie = self
            .raw_cookie(name)
            .unwrap_or_else(|| panic!("响应缺少 Cookie {name}{}", self.response_diagnostic()));
        assert!(
            self.cookie_expiration_at_receipt(cookie).1,
            "响应没有删除 Cookie {name}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 检查响应 Cookie 在当前测试时钟下仍可使用。
    #[track_caller]
    pub fn assert_cookie_not_expired(&self, name: &str) -> &Self {
        let cookie = self
            .raw_cookie(name)
            .unwrap_or_else(|| panic!("响应缺少 Cookie {name}{}", self.response_diagnostic()));
        let (expires, removed) = self.cookie_expiration_at_receipt(cookie);
        assert!(
            !removed && expires.is_none_or(|time| time >= self.assertion_time()),
            "Cookie {name} 已过期{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_cookie_missing(&self, name: &str) -> &Self {
        assert!(
            self.raw_cookie(name).is_none(),
            "响应包含 Cookie {name}{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_streamed(&self) -> &Self {
        assert!(
            self.response_kind == Some(ResponseKind::Stream),
            "响应不是流响应\n{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_not_streamed(&self) -> &Self {
        assert!(
            self.response_kind != Some(ResponseKind::Stream),
            "响应不应为流响应\n{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn streamed_content(&self) -> &[u8] {
        assert!(
            self.response_kind.is_some(),
            "响应不是流响应或文件响应\n{}",
            self.response_diagnostic()
        );
        &self.body
    }

    #[track_caller]
    pub fn assert_streamed_content(&self, expected: impl AsRef<[u8]>) -> &Self {
        assert_eq!(
            self.streamed_content(),
            expected.as_ref(),
            "流响应内容不匹配{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_streamed_json_content(&self, expected: &Value) -> &Self {
        let encoded = super::json_assertions::encode(expected);
        let encoded: String = encoded
            .chars()
            .map(|character| {
                if character.is_ascii() {
                    character.to_string()
                } else {
                    character
                        .encode_utf16(&mut [0; 2])
                        .iter()
                        .map(|unit| format!("\\u{unit:04x}"))
                        .collect()
                }
            })
            .collect();
        self.assert_streamed_content(encoded)
    }

    #[track_caller]
    fn view(&self) -> &crate::view::RenderedView {
        self.original_view
            .as_deref()
            .unwrap_or_else(|| panic!("响应不是视图{}", self.response_diagnostic()))
    }

    #[track_caller]
    pub fn assert_view_is(&self, name: &str) -> &Self {
        assert_eq!(
            self.view().name,
            name,
            "响应视图名称不匹配{}",
            self.response_diagnostic()
        );
        self
    }

    /// 借用视图自身绑定中的 JSON 值，支持点路径。视图或路径缺失时返回 `None`。
    pub fn view_data(&self, key: &str) -> Option<&Value> {
        let view = self.original_view.as_deref()?;
        let (key, tail) = key.split_once('.').unwrap_or((key, ""));
        value_at_path(view.local_json().get(key)?, tail)
    }

    /// 复制渲染时的原生视图数据，包含共享数据。`None` 复制整组数据。
    ///
    /// # Panics
    ///
    /// 响应未渲染视图或指定字段不存在时 panic。
    #[track_caller]
    pub fn view_snapshot(&self, key: Option<&str>) -> ViewValue {
        let data = &self.view().data;
        key.map_or_else(
            || ViewValue::Object(data.clone()),
            |key| {
                data.get(key)
                    .unwrap_or_else(|| panic!("视图缺少字段 {key}{}", self.response_diagnostic()))
                    .clone()
            },
        )
    }

    /// 检查视图自身的绑定，包含显式 null。
    #[track_caller]
    pub fn assert_view_present(&self, key: &str) -> &Self {
        assert!(
            self.view_data(key).is_some(),
            "视图缺少字段 {key}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 严格比较视图自身绑定的 JSON 值。显式 null 与缺少键是不同的。
    #[track_caller]
    pub fn assert_view_has(&self, key: &str, expected: impl Serialize) -> &Self {
        let actual = self
            .view_data(key)
            .unwrap_or_else(|| panic!("视图缺少字段 {key}{}", self.response_diagnostic()));
        let expected = self.serialize_expectation(expected);
        assert_eq!(
            actual,
            &expected,
            "视图字段 {key} 不匹配{}",
            self.response_diagnostic()
        );
        self
    }

    /// 严格比较视图自身绑定的 JSON 值。
    #[track_caller]
    pub fn assert_view_equals(&self, key: &str, expected: impl Serialize) -> &Self {
        self.assert_view_has(key, expected)
    }

    /// 将视图自身的绑定反序列化为闭包要求的类型。
    #[track_caller]
    pub fn assert_view_where<T: serde::de::DeserializeOwned>(
        &self,
        key: &str,
        check: impl FnOnce(T) -> bool,
    ) -> &Self {
        let value = self
            .view_data(key)
            .unwrap_or_else(|| panic!("视图缺少字段 {key}{}", self.response_diagnostic()));
        let decoded: T = T::deserialize(value).unwrap_or_else(|error| {
            panic!(
                "视图字段 {key} 无法转换，{error}{}",
                self.response_diagnostic()
            )
        });
        assert!(
            check(decoded),
            "视图字段 {key} 未满足断言条件{}",
            self.response_diagnostic()
        );
        self
    }

    /// 检查实际输出的唯一 Blade 片段。
    #[track_caller]
    pub fn assert_fragment_is(&self, name: &str) -> &Self {
        assert_eq!(
            self.view().fragment.as_deref(),
            Some(name),
            "响应没有单独渲染 Blade 片段 {name}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 按 PHP 风格检查原始视图数据，包括共享数据和模型身份。
    #[track_caller]
    pub fn assert_view_has_php(&self, key: &str, expected: Option<&ViewValue>) -> &Self {
        if let Some(identity) = expected.and_then(view_model_identity) {
            return self.assert_view_model_identity(key, identity);
        }
        if let Some(entries) = expected.and_then(view_model_collection) {
            let actual = self.view_model_collection_at(key, entries.len());
            for (index, value) in entries {
                self.assert_collection_model_identity(
                    key,
                    index,
                    actual,
                    view_model_identity(value),
                );
            }
            return self;
        }
        let actual = view_path(&self.view().data, key);
        if let Some(expected) = expected.filter(|value| !value.is_null()) {
            let actual = actual.unwrap_or(&ViewValue::Null);
            let equal = match (serde_json::to_value(actual), serde_json::to_value(expected)) {
                (Ok(actual), Ok(expected)) => {
                    super::json_assertions::phpunit_equal(&actual, &expected)
                }
                _ => actual == expected,
            };
            assert!(
                equal,
                "视图字段 {key} 不匹配，实际 {actual:?}，预期 {expected:?}{}",
                self.response_diagnostic()
            );
        } else {
            assert!(
                actual.is_some(),
                "视图缺少字段 {key}{}",
                self.response_diagnostic()
            );
        }
        self
    }

    /// 按主键、表和连接断言字段绑定的 Eloquent 模型身份。
    #[track_caller]
    pub fn assert_view_has_model(&self, key: &str, expected: &impl Model) -> &Self {
        self.assert_view_model_identity(key, model_identity(expected))
    }

    /// 核对集合大小，并按原集合键比较每个模型的身份。
    #[track_caller]
    pub fn assert_view_has_model_collection<M: Model>(
        &self,
        key: &str,
        expected: &Collection<M>,
    ) -> &Self {
        let actual = self.view_model_collection_at(key, expected.len());
        for (index, model) in expected.entries() {
            self.assert_collection_model_identity(
                key,
                &index.to_string(),
                actual,
                Some(model_identity(model)),
            );
        }
        self
    }

    #[track_caller]
    fn view_model_collection_at(&self, key: &str, len: usize) -> &crate::view::ViewData {
        let actual = view_path(&self.view().data, key)
            .and_then(view_model_collection)
            .unwrap_or_else(|| {
                panic!(
                    "视图字段 {key} 未绑定模型集合{}",
                    self.response_diagnostic()
                )
            });
        assert_eq!(
            actual.len(),
            len,
            "视图字段 {key} 的模型集合大小不匹配{}",
            self.response_diagnostic()
        );
        actual
    }

    #[track_caller]
    fn assert_collection_model_identity(
        &self,
        key: &str,
        index: &str,
        actual: &crate::view::ViewData,
        expected: Option<(&DatabaseValue, &'static str, Option<&str>)>,
    ) {
        assert!(
            expected.is_some() && actual.get(index).and_then(view_model_identity) == expected,
            "视图字段 {key} 的集合键 {index} 未匹配模型身份{}",
            self.response_diagnostic()
        );
    }

    #[track_caller]
    fn assert_view_model_identity(
        &self,
        key: &str,
        expected: (&DatabaseValue, &'static str, Option<&str>),
    ) -> &Self {
        let actual = view_path(&self.view().data, key).and_then(view_model_identity);
        assert!(
            actual == Some(expected),
            "视图字段 {key} 的模型身份不匹配{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_view_has_where(
        &self,
        key: &str,
        predicate: impl FnOnce(&ViewValue) -> bool,
    ) -> &Self {
        let actual = view_path(&self.view().data, key).unwrap_or(&ViewValue::Null);
        assert!(
            predicate(actual),
            "视图字段 {key} 未满足断言条件{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_view_has_all(&self, bindings: &ViewValue) -> &Self {
        match bindings {
            ViewValue::Array(keys) => {
                for key in keys {
                    self.assert_view_selector(key);
                }
            }
            ViewValue::Object(fields) => {
                for (key, value) in fields {
                    if crate::support::data_integer_key(key) {
                        self.assert_view_selector(value);
                    } else {
                        self.assert_view_has_php(key, Some(value));
                    }
                }
            }
            _ => panic!("视图预期必须为字段列表或对象{}", self.response_diagnostic()),
        }
        self
    }

    #[track_caller]
    fn assert_view_selector(&self, selector: &ViewValue) {
        match selector {
            ViewValue::Array(_) | ViewValue::Object(_) => {
                self.assert_view_has_all(selector);
            }
            _ => {
                self.assert_view_has_php(&self.view_key(selector), None);
            }
        }
    }

    /// 按传入顺序检查字段存在、值比较及谓词。
    #[track_caller]
    pub fn assert_view_has_all_with<'a>(
        &self,
        expectations: impl IntoIterator<Item = ViewExpectation<'a>>,
    ) -> &Self {
        for expectation in expectations {
            match expectation {
                ViewExpectation::Present(key) => self.assert_view_has_php(key, None),
                ViewExpectation::Equals(key, expected) => {
                    self.assert_view_has_php(key, Some(expected))
                }
                ViewExpectation::Matches(key, predicate) => {
                    self.assert_view_has_where(key, predicate)
                }
            };
        }
        self
    }

    #[track_caller]
    fn view_key<'a>(&self, value: &'a ViewValue) -> Cow<'a, str> {
        if let Some(key) = value.as_str() {
            return Cow::Borrowed(key);
        }
        let key = value.as_i64().unwrap_or_else(|| {
            panic!("视图字段名必须为字符串或整数{}", self.response_diagnostic())
        });
        Cow::Owned(key.to_string())
    }

    #[track_caller]
    pub fn assert_view_missing(&self, key: &str) -> &Self {
        assert!(
            self.view_data(key).is_none(),
            "视图包含字段 {key}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 检查原始视图数据中的缺失字段，包括共享数据。
    #[track_caller]
    pub fn assert_view_missing_php(&self, key: &str) -> &Self {
        assert!(
            view_path(&self.view().data, key).is_none(),
            "视图包含字段 {key}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 断言列表中至少一个字段缺失。空列表也通过。
    #[track_caller]
    pub fn assert_view_missing_any(&self, keys: &[&str]) -> &Self {
        let data = &self.view().data;
        assert!(
            keys.is_empty() || keys.iter().any(|key| view_path(data, key).is_none()),
            "视图包含列表中的全部字段 {keys:?}{}",
            self.response_diagnostic()
        );
        self
    }
}

fn view_model_collection(value: &ViewValue) -> Option<&crate::view::ViewData> {
    let ViewValue::Instance(object) = value else {
        return None;
    };
    object.model_collection()
}

fn view_model_identity(value: &ViewValue) -> Option<(&DatabaseValue, &'static str, Option<&str>)> {
    let ViewValue::Instance(object) = value else {
        return None;
    };
    object.model_identity()
}

fn view_path<'a>(data: &'a crate::view::ViewData, path: &str) -> Option<&'a ViewValue> {
    if let Some(value) = data.get(path) {
        return Some(value);
    }
    let mut parts = path.split('.');
    let value = data.get(parts.next()?)?;
    parts.try_fold(value, view_child)
}

fn view_child<'a>(value: &'a ViewValue, key: &str) -> Option<&'a ViewValue> {
    match value {
        ViewValue::Array(items) => key
            .parse::<usize>()
            .ok()
            .filter(|index| index.to_string() == key)
            .and_then(|index| items.get(index)),
        _ => value.get(key),
    }
}
