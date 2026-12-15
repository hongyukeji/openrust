use std::{
    convert::Infallible,
    error::Error,
    io::{self, Write},
    sync::{Arc, OnceLock},
};

use axum::body::Bytes;

use crate::{
    contracts::debug::Exception,
    http::{Body, HeaderMap, HttpError, IntoStatusCode, Response, StatusCode},
};

use super::{ResponseCaptureOptions, body_capture::BodyFailure};

/// 测试请求的状态、响应头、正文及会话快照。
pub struct TestResponse {
    pub(super) status: StatusCode,
    pub(super) headers: HeaderMap,
    pub(super) body: Bytes,
    pub(super) body_failure: Option<BodyFailure>,
    decoded_json: OnceLock<Arc<serde_json::Value>>,
    exceptions: Vec<crate::contracts::debug::SharedException>,
    handled: Option<std::sync::Arc<HttpError>>,
    pub(super) session: serde_json::Value,
    pub(super) session_login_key: Option<String>,
    pub(super) response_kind: Option<crate::http::ResponseKind>,
    pub(super) original_view: Option<std::sync::Arc<crate::view::RenderedView>>,
    pub(super) urls: Option<crate::routing::UrlGenerator>,
    pub(super) response_time: std::time::SystemTime,
    pub(super) test_request_uri: Option<http::Uri>,
    pub(super) referer: Option<String>,
    #[cfg(feature = "inertia")]
    pub(super) inertia_client: Option<Box<super::TestRequest>>,
    #[cfg(feature = "inertia")]
    pub(super) inertia_head_prop: Option<String>,
    pub(super) earlier_cookies: Vec<super::request_cookies::ResponseCookie>,
    pub(super) clock: std::sync::Arc<crate::support::TestClock>,
    pub(super) encrypter: Option<std::sync::Arc<dyn crate::contracts::encryption::Encrypter>>,
}

impl TestResponse {
    /// 捕获已有响应的正文和元数据。
    pub async fn from_base_response(
        response: Response,
        options: ResponseCaptureOptions,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let (parts, body) = response.into_parts();
        let response_time = std::time::SystemTime::now();
        let body = Self::capture_body(body, options).await?;
        Ok(Self::from_parts(parts, body, response_time))
    }

    pub(super) async fn capture_body(
        body: Body,
        options: ResponseCaptureOptions,
    ) -> Result<Bytes, Box<dyn std::error::Error + Send + Sync>> {
        Ok(tokio::time::timeout(
            options.timeout,
            axum::body::to_bytes(body, options.max_bytes),
        )
        .await??)
    }

    pub(super) fn from_parts(
        parts: ::http::response::Parts,
        body: Bytes,
        response_time: std::time::SystemTime,
    ) -> Self {
        let kind = parts.extensions.get::<crate::http::ResponseKind>().copied();
        let view = parts
            .extensions
            .get::<std::sync::Arc<crate::view::RenderedView>>()
            .cloned();
        let handled = parts
            .extensions
            .get::<super::exception_handler_fake::HandledResponseError>()
            .map(|handled| handled.0.clone());
        Self {
            status: parts.status,
            headers: parts.headers,
            body,
            body_failure: None,
            decoded_json: OnceLock::new(),
            exceptions: Vec::new(),
            handled,
            session: serde_json::Value::Null,
            session_login_key: None,
            response_kind: kind,
            original_view: view,
            urls: None,
            response_time,
            test_request_uri: None,
            referer: None,
            #[cfg(feature = "inertia")]
            inertia_client: None,
            #[cfg(feature = "inertia")]
            inertia_head_prop: None,
            earlier_cookies: Vec::new(),
            clock: std::sync::Arc::new(crate::support::TestClock::default()),
            encrypter: None,
        }
    }

    pub(super) fn with_request_context(
        mut self,
        urls: crate::routing::UrlGenerator,
        clock: std::sync::Arc<crate::support::TestClock>,
        referer: Option<String>,
    ) -> Self {
        self.urls = Some(urls);
        self.clock = clock;
        self.referer = referer;
        self
    }

    pub(super) fn with_session(
        mut self,
        session: serde_json::Value,
        session_login_key: Option<String>,
    ) -> Self {
        self.session = session;
        self.session_login_key = session_login_key;
        self
    }

    pub(super) fn with_body_failure(mut self, failure: Option<BodyFailure>) -> Self {
        self.body_failure = failure;
        self
    }

    pub(super) fn with_encrypter(
        mut self,
        encrypter: Option<std::sync::Arc<dyn crate::contracts::encryption::Encrypter>>,
    ) -> Self {
        self.encrypter = encrypter;
        self
    }

    /// 严格比较具体点路径上的 JSON 值，缺失路径与显式 null 不同。
    #[track_caller]
    pub fn assert_json_path(&self, path: &str, expected: impl serde::Serialize) -> &Self {
        let actual = self.assertion_value_at_path(path);
        let expected = self.serialize_expectation(expected);
        assert_eq!(
            actual,
            &expected,
            "JSON 路径 {path:?} 不匹配{}",
            self.response_diagnostic()
        );
        self
    }

    /// 按 PHP 点路径规则比较，缺失路径按 null 处理。
    #[track_caller]
    pub fn assert_json_path_php(&self, path: &str, expected: &serde_json::Value) -> &Self {
        let actual = crate::support::data_get(self.json_value(), Some(path))
            .unwrap_or(serde_json::Value::Null);
        self.check_json_path(path, &actual, expected)
    }

    /// 严格比较显式路径段对应的值，段内的点号按字段名处理。
    #[track_caller]
    pub fn assert_json_path_at_segments(
        &self,
        segments: &[&str],
        expected: &serde_json::Value,
    ) -> &Self {
        let actual = self.assertion_json_at_segments(segments);
        self.check_json_path(format_args!("{segments:?}"), &actual, expected)
    }

    #[track_caller]
    fn check_json_path(
        &self,
        path: impl std::fmt::Display,
        actual: &serde_json::Value,
        expected: &serde_json::Value,
    ) -> &Self {
        assert!(
            super::json_assertions::strict_equal(actual, expected),
            "JSON 路径 {path} 不匹配，实际 {actual}，预期 {expected}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 将路径上的值反序列化为指定类型，再执行谓词。
    #[track_caller]
    pub fn assert_json_path_where<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        predicate: impl FnOnce(T) -> bool,
    ) -> &Self {
        let actual = self.assertion_value_at_path(path);
        let value = serde_json::from_value(actual.clone()).unwrap_or_else(|error| {
            panic!(
                "JSON 路径 {path:?} 无法反序列化，{error}{}",
                self.response_diagnostic()
            )
        });
        assert!(
            predicate(value),
            "JSON 路径 {path:?} 未满足断言条件{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    fn assertion_value_at_path(&self, path: &str) -> &serde_json::Value {
        super::json_assertions::value_at_path(self.assertion_json_document(), path)
            .unwrap_or_else(|| panic!("JSON 缺少路径 {path:?}{}", self.response_diagnostic()))
    }

    /// 按 PHP 点路径规则读取值，再把 JSON 引用传给谓词。
    #[track_caller]
    pub fn assert_json_path_where_php(
        &self,
        path: &str,
        predicate: impl FnOnce(&serde_json::Value) -> bool,
    ) -> &Self {
        let actual = crate::support::data_get(self.json_value(), Some(path))
            .unwrap_or(serde_json::Value::Null);
        self.check_json_path_where(path, &actual, predicate)
    }

    /// 用谓词检查显式路径段对应的值。
    #[track_caller]
    pub fn assert_json_path_at_segments_where(
        &self,
        segments: &[&str],
        predicate: impl FnOnce(&serde_json::Value) -> bool,
    ) -> &Self {
        let actual = self.assertion_json_at_segments(segments);
        self.check_json_path_where(format_args!("{segments:?}"), &actual, predicate)
    }

    #[track_caller]
    fn check_json_path_where(
        &self,
        path: impl std::fmt::Display,
        actual: &serde_json::Value,
        predicate: impl FnOnce(&serde_json::Value) -> bool,
    ) -> &Self {
        assert!(
            predicate(actual),
            "JSON 路径 {path} 未满足断言条件{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_json_validation_errors(&self, keys: &[&str]) -> &Self {
        self.assert_json_validation_errors_at(&serde_json::json!(keys), "errors")
    }
    /// 断言响应状态为 3xx 且带有可读取的 Location 头。
    #[track_caller]
    pub fn assert_redirect(&self) -> &Self {
        self.assert_redirect_location();
        self
    }

    #[track_caller]
    pub(super) fn assert_redirect_location(&self) -> &str {
        self.header("location")
            .filter(|_| self.status.is_redirection())
            .unwrap_or_else(|| {
                panic!(
                    "响应缺少有效的重定向地址，状态为 {}\n{}",
                    self.status,
                    self.response_diagnostic()
                )
            })
    }

    #[track_caller]
    pub fn assert_session_has_php(&self, key: &str, expected: Option<&serde_json::Value>) -> &Self {
        let actual =
            crate::support::Arr::get(&self.session, key).unwrap_or(&serde_json::Value::Null);
        if let Some(expected) = expected.filter(|value| !value.is_null()) {
            assert!(
                super::json_assertions::phpunit_equal(actual, expected),
                "Session 字段 {key} 不匹配，实际 {actual}，预期 {expected}{}",
                self.response_diagnostic()
            );
        } else {
            assert!(
                !actual.is_null(),
                "Session 缺少 {key}{}",
                self.response_diagnostic()
            );
        }
        self
    }
    #[track_caller]
    pub fn assert_session_has_where(
        &self,
        key: &str,
        predicate: impl FnOnce(&serde_json::Value) -> bool,
    ) -> &Self {
        let actual =
            crate::support::Arr::get(&self.session, key).unwrap_or(&serde_json::Value::Null);
        assert!(
            predicate(actual),
            "Session 字段 {key} 未满足断言条件{}",
            self.response_diagnostic()
        );
        self
    }

    fn cookie_value(&self, name: &str) -> String {
        let raw = self
            .raw_cookie(name)
            .unwrap_or_else(|| panic!("响应缺少 Cookie {name}{}", self.response_diagnostic()));
        Self::decode_cookie_value(raw)
            .unwrap_or_else(|_| panic!("Cookie {name} 编码无效{}", self.response_diagnostic()))
            .into_owned()
    }
    #[track_caller]
    pub fn assert_cookie(&self, name: &str, expected: &str) -> &Self {
        self.assert_cookie_present(name);
        assert!(
            self.cookie(name).as_deref() == Some(expected),
            "Cookie {name} 不匹配{}",
            self.response_diagnostic()
        );
        self
    }

    /// 检查 Cookie 标头。提供预期值时，必须成功解密并校验名称前缀。
    #[track_caller]
    pub fn assert_encrypted_cookie(&self, name: &str, expected: Option<&str>) -> &Self {
        let cookie = self.cookie_value(name);
        if let Some(expected) = expected {
            let encrypter = self.encrypter.as_ref().unwrap_or_else(|| {
                panic!("应用没有绑定 Cookie 解密器{}", self.response_diagnostic())
            });
            let clear = encrypter
                .decrypt_string(&cookie)
                .unwrap_or_else(|_| panic!("Cookie {name} 解密失败{}", self.response_diagnostic()));
            let clear =
                crate::cookie::CookieValuePrefix::validate(name, &clear, encrypter.get_all_keys())
                    .unwrap_or_else(|| {
                        panic!("Cookie {name} 名称前缀无效{}", self.response_diagnostic())
                    });
            assert_eq!(
                std::str::from_utf8(clear).unwrap_or_else(|_| {
                    panic!("Cookie {name} 不是 UTF-8{}", self.response_diagnostic())
                }),
                expected,
                "Cookie {name} 不匹配{}",
                self.response_diagnostic()
            );
        }
        self
    }
    #[track_caller]
    pub fn assert_plain_cookie(&self, name: &str, expected: Option<&str>) -> &Self {
        let cookie = self.cookie_value(name);
        if let Some(expected) = expected {
            assert_eq!(
                cookie,
                expected,
                "Cookie {name} 不匹配{}",
                self.response_diagnostic()
            );
        }
        self
    }
    #[track_caller]
    pub fn assert_download(&self, filename: &str) -> &Self {
        let disposition = self.headers.get("content-disposition");
        let actual = disposition
            .and_then(|value| std::str::from_utf8(value.as_bytes()).ok())
            .and_then(attachment_filename);
        if actual.as_deref() != Some(filename) {
            let reason = match (disposition, actual) {
                (None, _) => "缺少 Content-Disposition 响应头".to_owned(),
                (Some(header), None) => {
                    format!("无法从 Content-Disposition 解析附件名：{header:?}")
                }
                (_, Some(name)) => format!("实际附件名为 {name:?}"),
            };
            panic!(
                "附件下载名称不匹配，预期 {filename:?}，{reason}{}",
                self.response_diagnostic()
            );
        }
        self
    }

    /// 按 PHP 规则检查下载。提供文件名时，比较附件标头中的第一个参数。
    #[track_caller]
    pub fn assert_download_php(&self, filename: Option<&str>) -> &Self {
        let disposition = self
            .headers
            .get("content-disposition")
            .map_or(&[][..], |value| value.as_bytes());
        let trim_token = |token| {
            std::str::from_utf8(token)
                .ok()
                .map(|token| token.trim_matches([' ', '\t', '\n', '\r', '\0', '\u{000b}']))
        };
        let mut parts = disposition.split(|&byte| byte == b';');
        assert_eq!(
            parts.next().and_then(trim_token),
            Some("attachment"),
            "响应不是附件下载{}",
            self.response_diagnostic()
        );
        if let Some(filename) = filename {
            let mut parameter = parts
                .next()
                .unwrap_or_else(|| panic!("响应缺少下载文件名{}", self.response_diagnostic()))
                .split(|&byte| byte == b'=');
            assert_eq!(
                parameter.next().and_then(trim_token),
                Some("filename"),
                "不支持的下载文件名参数{}",
                self.response_diagnostic()
            );
            let actual = std::str::from_utf8(parameter.next().unwrap_or_default())
                .ok()
                .map(|value| value.trim_matches([' ', '"', '\'']));
            assert_eq!(
                actual,
                Some(filename),
                "下载文件名不匹配{}",
                self.response_diagnostic()
            );
        }
        self
    }

    pub const fn status(&self) -> StatusCode {
        self.status
    }

    pub const fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    /// 读取可见 ASCII 响应头。
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// 以文本读取正文，无效 UTF-8 使用替代字符。
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// 检查头字段是否存在，值可以为空或包含非文本字节。
    #[track_caller]
    pub fn assert_header_present(&self, name: &str) -> &Self {
        assert!(
            self.headers.contains_key(name),
            "响应缺少头 {name}{}",
            self.response_diagnostic()
        );
        self
    }

    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// 检查 HTML 或 Inertia 页面响应的页面头部。
    #[track_caller]
    pub fn assert_head(&self) -> crate::head::AssertableHead {
        assert!(
            self.body_failure.is_none(),
            "页面头部断言需要完整的响应正文{}",
            self.response_diagnostic()
        );
        #[cfg(feature = "inertia")]
        if self.header("x-inertia") == Some("true") {
            let name = self.inertia_head_prop.as_deref().unwrap_or("head");
            let markup = self
                .assert_inertia()
                .prop(name)
                .and_then(serde_json::Value::as_array)
                .and_then(|items| {
                    items
                        .iter()
                        .map(serde_json::Value::as_str)
                        .collect::<Option<Vec<_>>>()
                })
                .unwrap_or_else(|| {
                    panic!(
                        "Inertia 页面缺少头部属性 {name}{}",
                        self.response_diagnostic()
                    )
                })
                .join("\n");
            return crate::head::AssertableHead::from_markup(&markup);
        }
        assert!(
            self.header("content-type")
                .and_then(|value| value.split(';').next())
                .is_some_and(|media| media.trim().eq_ignore_ascii_case("text/html")),
            "页面头部断言需要 HTML 响应{}",
            self.response_diagnostic()
        );
        crate::head::AssertableHead::from_markup(&self.text())
    }

    #[cfg(feature = "inertia")]
    fn inertia_payload(&self) -> Option<&str> {
        let body = std::str::from_utf8(&self.body).ok()?;
        if self.header("x-inertia") == Some("true") {
            return Some(body);
        }
        let media_type = self.header("content-type")?.split(';').next()?;
        if !media_type.trim().eq_ignore_ascii_case("text/html") {
            return None;
        }
        // 仅提取协议生成的页面数据脚本，避开根视图中其他 JSON 脚本。
        for (start, _) in body.match_indices("<script data-page=\"") {
            let (tag, inner) = body[start..].split_once('>')?;
            if tag.ends_with(" type=\"application/json\"") {
                return inner.split_once("</script>").map(|(payload, _)| payload);
            }
        }
        None
    }

    #[cfg(feature = "inertia")]
    pub(super) fn has_inertia_payload(&self) -> bool {
        self.body_failure.is_none() && self.inertia_payload().is_some()
    }

    /// 读取初次 HTML 响应或后续 Inertia JSON 响应的页面数据。
    #[cfg(feature = "inertia")]
    #[track_caller]
    pub fn assert_inertia(&self) -> crate::inertia::AssertablePage {
        assert!(
            self.body_failure.is_none(),
            "Inertia 断言需要完整的响应正文{}",
            self.response_diagnostic()
        );
        let payload = self
            .inertia_payload()
            .unwrap_or_else(|| panic!("需要 Inertia 页面响应{}", self.response_diagnostic()));
        let mut page = crate::inertia::AssertablePage::from_body(payload);
        if let (Some(client), Some(uri)) = (&self.inertia_client, &self.test_request_uri) {
            let pages = client.inertia_pages();
            if pages.is_dir() {
                page = page.pages_in(pages);
            }
            let client = client.as_ref().clone();
            let uri = uri.clone();
            page = page.reloads_with(move |reload| {
                let request = client.clone().inertia_reload(&uri, &reload);
                async move {
                    let response = request.await;
                    assert!(
                        response.has_inertia_payload(),
                        "Inertia 页面重载未返回页面{}，调用位置 {}",
                        response.response_diagnostic(),
                        reload.location()
                    );
                    response.assert_inertia()
                }
            });
        }
        page
    }

    /// 为响应附加已捕获的异常，保留异常对象及顺序。
    #[must_use]
    pub fn with_exceptions(
        mut self,
        exceptions: impl IntoIterator<Item = crate::contracts::debug::SharedException>,
    ) -> Self {
        self.exceptions = exceptions.into_iter().collect();
        self
    }

    pub(super) fn prepend_reports(&mut self, previous: &mut Self) {
        self.exceptions
            .splice(0..0, std::mem::take(&mut previous.exceptions));
    }

    /// 返回与此测试响应关联的异常。
    pub fn exceptions(&self) -> &[crate::contracts::debug::SharedException] {
        &self.exceptions
    }

    /// 返回内核渲染此响应时处理的异常。
    pub fn error(&self) -> Option<&HttpError> {
        self.handled.as_deref()
    }

    #[track_caller]
    pub fn assert_error<E: Error + Send + Sync + 'static>(&self) -> &Self {
        self.assert_error_where(|_: &E| true)
    }

    #[track_caller]
    pub fn assert_error_where<E: Error + Send + Sync + 'static>(
        &self,
        check: impl FnOnce(&E) -> bool,
    ) -> &Self {
        let kind = std::any::type_name::<E>();
        let exception = self.error().map(Exception::Http);
        let error = exception
            .as_ref()
            .and_then(Exception::downcast_chain_ref::<E>)
            .unwrap_or_else(|| panic!("响应没有处理 {kind} 异常{}", self.response_diagnostic()));
        assert!(
            check(error),
            "响应的 {kind} 异常未满足条件{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_reported<E: Error + Send + Sync + 'static>(&self) -> &Self {
        assert!(
            self.reported::<E>().is_some(),
            "没有报告 {} 异常{}",
            std::any::type_name::<E>(),
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_not_reported<E: Error + Send + Sync + 'static>(&self) -> &Self {
        if let Some(error) = self.reported::<E>() {
            panic!(
                "报告了 {} 异常，{error}{}",
                std::any::type_name::<E>(),
                self.response_diagnostic()
            );
        }
        self
    }

    #[track_caller]
    pub fn assert_nothing_reported(&self) -> &Self {
        assert!(
            self.exceptions.is_empty(),
            "响应期间报告了异常{}",
            self.response_diagnostic()
        );
        self
    }

    fn reported<E: Error + Send + Sync + 'static>(&self) -> Option<&E> {
        self.exceptions
            .iter()
            .find_map(|error| Exception::Error(error).downcast_chain_ref::<E>())
    }

    /// 读取响应的完整 JSON 值。正文无法解析时显示响应诊断并 panic。
    #[track_caller]
    pub fn json(&self) -> serde_json::Value {
        self.assertion_json_document().clone()
    }

    /// 按目标类型反序列化响应正文，并将解析错误返回给调用者。
    pub fn try_json<T: serde::de::DeserializeOwned>(&self) -> Result<T, serde_json::Error> {
        serde_json::from_slice(&self.body)
    }

    /// 解码普通或流式响应的 JSON，后续调用复用已解码的文档。
    pub fn decode_response_json(&self) -> Result<&serde_json::Value, serde_json::Error> {
        let document = self.decoded_json_value()?;
        if matches!(
            document,
            serde_json::Value::Null | serde_json::Value::Bool(false)
        ) {
            return Err(serde::de::Error::custom(
                "响应 JSON 的根值不能是 null 或 false",
            ));
        }
        Ok(document)
    }

    pub(super) fn decoded_json_value(&self) -> Result<&serde_json::Value, serde_json::Error> {
        self.decoded_json_shared().map(Arc::as_ref)
    }

    pub(super) fn decoded_json_shared(&self) -> Result<&Arc<serde_json::Value>, serde_json::Error> {
        if let Some(document) = self.decoded_json.get() {
            return Ok(document);
        }
        let document = self.try_json()?;
        Ok(self.decoded_json.get_or_init(|| Arc::new(document)))
    }

    /// 解码响应 JSON，可按点路径选择其中一项。
    pub fn json_at(&self, path: Option<&str>) -> Result<serde_json::Value, serde_json::Error> {
        let document = self.decode_response_json()?;
        Ok(crate::support::data_get(document, path).unwrap_or(serde_json::Value::Null))
    }

    /// 读取显式路径段对应的值，段内的点号按字段名处理。
    pub fn json_at_segments(
        &self,
        segments: &[&str],
    ) -> Result<serde_json::Value, serde_json::Error> {
        let document = self.decode_response_json()?;
        Ok((segments.len() <= crate::support::DATA_MAX_DEPTH)
            .then(|| crate::support::data_read(document, segments))
            .flatten()
            .unwrap_or(serde_json::Value::Null))
    }

    #[track_caller]
    pub(super) fn assertion_json_at_segments(&self, segments: &[&str]) -> serde_json::Value {
        assert!(
            segments.len() <= crate::support::DATA_MAX_DEPTH,
            "JSON 路径深度超过支持范围{}",
            self.response_diagnostic()
        );
        crate::support::data_read(self.json_value(), segments).unwrap_or(serde_json::Value::Null)
    }

    /// 输出响应正文。JSON 可通过路径选取并缩进显示。
    pub fn dump(&self, path: Option<&str>) -> io::Result<&Self> {
        self.dump_to(io::stdout().lock(), path)
    }

    pub fn dump_to(&self, mut output: impl Write, path: Option<&str>) -> io::Result<&Self> {
        match self.decoded_json_value() {
            Ok(document) => {
                let value =
                    crate::support::data_get(document, path).unwrap_or(serde_json::Value::Null);
                serde_json::to_writer_pretty(&mut output, &value)?;
            }
            Err(_) if path.is_some() => output.write_all(b"null")?,
            Err(_) => output.write_all(self.body())?,
        }
        output.write_all(b"\n")?;
        Ok(self)
    }

    /// 输出显式路径段对应的 JSON 值。
    pub fn dump_at_segments(&self, segments: &[&str]) -> io::Result<&Self> {
        self.dump_at_segments_to(io::stdout().lock(), segments)
    }

    pub fn dump_at_segments_to(
        &self,
        mut output: impl Write,
        segments: &[&str],
    ) -> io::Result<&Self> {
        let value = self
            .decoded_json_value()
            .ok()
            .filter(|_| segments.len() <= crate::support::DATA_MAX_DEPTH)
            .and_then(|document| crate::support::data_read(document, segments))
            .unwrap_or(serde_json::Value::Null);
        serde_json::to_writer_pretty(&mut output, &value)?;
        output.write_all(b"\n")?;
        Ok(self)
    }

    /// 输出响应头，保留重复头及原始头值。
    pub fn dump_headers(&self) -> io::Result<&Self> {
        self.dump_headers_to(io::stdout().lock())
    }

    pub fn dump_headers_to(&self, mut output: impl Write) -> io::Result<&Self> {
        writeln!(output, "{:#?}", self.headers())?;
        Ok(self)
    }

    /// 输出响应的会话快照。空键列表表示输出全部字段。
    pub fn dump_session(&self, keys: &[&str]) -> io::Result<&Self> {
        self.dump_session_to(io::stdout().lock(), keys)
    }

    pub fn dump_session_to(&self, mut output: impl Write, keys: &[&str]) -> io::Result<&Self> {
        if keys.is_empty() {
            serde_json::to_writer_pretty(&mut output, &self.session)?;
        } else {
            let selected = crate::support::Arr::only(&self.session, keys);
            serde_json::to_writer_pretty(&mut output, &selected)?;
        }
        output.write_all(b"\n")?;
        Ok(self)
    }

    /// 以诊断错误终止当前测试操作。
    pub fn dd_body(&self, path: Option<&str>) -> Result<Infallible, HttpError> {
        diagnostic_error(|output| {
            match self.json_at(path) {
                Ok(value) => serde_json::to_writer_pretty(output, &value)?,
                Err(error) if error.is_data() => return Err(io::Error::from(error)),
                Err(_) => output.write_all(self.body())?,
            }
            Ok(())
        })
    }

    pub fn dd_json(&self, path: Option<&str>) -> Result<Infallible, HttpError> {
        let value = self.json_at(path).map_err(io::Error::from)?;
        Self::dd_json_value(&value)
    }

    /// 输出显式路径段对应的 JSON 值并返回终止诊断。
    pub fn dd_json_at_segments(&self, segments: &[&str]) -> Result<Infallible, HttpError> {
        let value = self.json_at_segments(segments).map_err(io::Error::from)?;
        Self::dd_json_value(&value)
    }

    fn dd_json_value(value: &serde_json::Value) -> Result<Infallible, HttpError> {
        diagnostic_error(|output| {
            serde_json::to_writer_pretty(output, value)?;
            Ok(())
        })
    }

    pub fn dd_headers(&self) -> Result<Infallible, HttpError> {
        diagnostic_error(|output| {
            self.dump_headers_to(output)?;
            Ok(())
        })
    }

    pub fn dd_session(&self, keys: &[&str]) -> Result<Infallible, HttpError> {
        diagnostic_error(|output| {
            self.dump_session_to(output, keys)?;
            Ok(())
        })
    }

    /// 将响应 JSON 或选中的路径转换为保留键和顺序的集合。
    pub fn collect(
        &self,
        path: Option<&str>,
    ) -> Result<crate::support::Collection, serde_json::Error> {
        self.json_at(path)
            .map(crate::support::Collection::from_value)
    }

    /// 将显式路径段对应的值转换为集合。
    pub fn collect_at_segments(
        &self,
        segments: &[&str],
    ) -> Result<crate::support::Collection, serde_json::Error> {
        self.json_at_segments(segments)
            .map(crate::support::Collection::from_value)
    }

    #[track_caller]
    pub fn assert_status(&self, expected: impl IntoStatusCode) -> &Self {
        let expected = expected.into_status_code();
        assert_eq!(self.status, expected, "{}", self.response_diagnostic());
        self
    }

    pub(super) fn response_diagnostic(&self) -> String {
        use std::fmt::Write as _;

        let mut diagnostic = format!("\nHTTP {}", self.status);
        if self.status.is_redirection()
            && let Some(location) = self.header("location")
        {
            write!(diagnostic, "，重定向到 {location}").expect("写入字符串");
        }
        let html = self
            .header("content-type")
            .is_some_and(|value| value.starts_with("text/html"));
        // 已捕获的服务端错误会单独列出，不重复显示 HTML 调试页。
        if !(html && self.status.is_server_error() && self.error().is_some()) {
            let body = String::from_utf8_lossy(&self.body);
            let excerpt = if html && let Some(start) = body.find("<body") {
                &body[start..]
            } else {
                &body
            };
            if !excerpt.is_empty() {
                let end = excerpt.floor_char_boundary(2000);
                diagnostic.push('\n');
                diagnostic.push_str(&excerpt[..end]);
                if end < excerpt.len() {
                    diagnostic.push('…');
                }
            }
        }
        if let Some(failure) = &self.body_failure {
            write!(diagnostic, "\n响应正文流中途失败，{}", failure.error).expect("写入字符串");
        }
        diagnostic.push_str(&self.response_context_diagnostic());
        diagnostic
    }

    fn response_context_diagnostic(&self) -> String {
        use std::fmt::Write as _;

        let mut diagnostic = String::new();
        let mut append = |heading: &str, error: &dyn Error, mut source: Option<&dyn Error>| {
            write!(diagnostic, "\n{heading}\n{error}").expect("写入字符串");
            let mut seen = vec![error];
            while let Some(error) = source {
                if seen.len() == 32 || seen.iter().any(|previous| std::ptr::eq(*previous, error)) {
                    diagnostic.push_str("\n异常来源链已截断");
                    break;
                }
                seen.push(error);
                write!(diagnostic, "\n原因 {error}").expect("写入字符串");
                source = error.source();
            }
        };
        for exception in &self.exceptions {
            append(
                "请求报告的异常",
                exception,
                exception.source().and_then(Error::source),
            );
        }
        if let Some(error) = self.error()
            && !self.exceptions.iter().any(|reported| {
                reported
                    .source()
                    .and_then(|source| source.downcast_ref::<HttpError>())
                    .is_some_and(|reported| std::ptr::eq(reported, error))
            })
        {
            append("响应处理的异常", error, error.source());
        }
        if let Some(errors) = self.session.get("errors")
            && errors.as_object().is_some_and(|bags| {
                bags.values()
                    .any(|bag| bag.as_object().is_some_and(|fields| !fields.is_empty()))
            })
        {
            write!(diagnostic, "\n响应的会话验证错误\n{errors:#}").expect("写入字符串");
        }
        if self.header("content-type") == Some("application/json")
            && let Ok(document) = self.decode_response_json()
            && let Some(errors) = document.get("errors").filter(|value| !value.is_null())
        {
            write!(diagnostic, "\n响应的 JSON 验证错误\n{errors}").expect("写入字符串");
        }
        diagnostic
    }

    #[track_caller]
    pub fn assert_ok(&self) -> &Self {
        self.assert_status(StatusCode::OK)
    }

    /// 精确比较首个可读取的响应头值。
    #[track_caller]
    pub fn assert_header(&self, name: &str, expected: &str) -> &Self {
        assert!(
            self.header(name) == Some(expected),
            "响应头 {name} 不匹配，实际 {:?}，预期 {expected:?}\n{}",
            self.headers.get(name),
            self.response_diagnostic()
        );
        self
    }

    /// 检查首个可读取的响应头值是否包含指定文本。
    #[track_caller]
    pub fn assert_header_contains(&self, name: &str, text: &str) -> &Self {
        assert!(
            self.header(name)
                .is_some_and(|actual| actual.contains(text)),
            "响应头 {name} 的可读值不包含 {text:?}\n{}",
            self.response_diagnostic()
        );
        self
    }

    /// 检查响应缺少指定头字段的可读取值。
    #[track_caller]
    pub fn assert_header_missing(&self, name: &str) -> &Self {
        assert!(
            self.header(name).is_none(),
            "响应包含不应出现的可读头 {name}\n{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_successful(&self) -> &Self {
        assert!(
            self.status.is_success(),
            "响应状态 {} 不在 200..300 范围\n{}",
            self.status,
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_client_error(&self) -> &Self {
        assert!(
            self.status.is_client_error(),
            "响应状态 {} 不在 400..500 范围\n{}",
            self.status,
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_server_error(&self) -> &Self {
        assert!(
            self.status.is_server_error(),
            "响应状态 {} 不在 500..600 范围\n{}",
            self.status,
            self.response_diagnostic()
        );
        self
    }

    /// 断言响应状态为 204，且正文没有任何字节。
    #[track_caller]
    pub fn assert_no_content(&self) -> &Self {
        self.assert_status(StatusCode::NO_CONTENT);
        assert!(
            self.body.is_empty(),
            "响应正文不为空{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_successful_precognition(&self) -> &Self {
        self.assert_no_content()
            .assert_header("precognition-success", "true")
    }

    #[track_caller]
    pub fn assert_content(&self, expected: impl AsRef<[u8]>) -> &Self {
        assert_eq!(
            self.body(),
            expected.as_ref(),
            "响应正文不完全匹配{}",
            self.response_diagnostic()
        );
        self
    }

    /// 按 PHP 序列化规则比较完整 JSON。
    #[track_caller]
    pub fn assert_exact_json_php(&self, expected: &serde_json::Value) -> &Self {
        let actual = self.json_value();
        assert!(
            super::json_assertions::exact_json(actual, expected),
            "JSON 内容不完全匹配，实际 {actual}，预期 {expected}{}",
            self.response_diagnostic()
        );
        self
    }
}

impl std::fmt::Debug for TestResponse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TestResponse")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .field("body", &self.body)
            .field("exceptions", &self.exceptions)
            .finish_non_exhaustive()
    }
}

macro_rules! status_assertions {
    ($($method:ident => $status:ident),+ $(,)?) => {
        impl TestResponse {
            $(#[track_caller]
            pub fn $method(&self) -> &Self {
                self.assert_status(StatusCode::$status)
            })+
        }
    };
}

status_assertions! {
    assert_created => CREATED,
    assert_accepted => ACCEPTED,
    assert_moved_permanently => MOVED_PERMANENTLY,
    assert_found => FOUND,
    assert_not_modified => NOT_MODIFIED,
    assert_temporary_redirect => TEMPORARY_REDIRECT,
    assert_permanent_redirect => PERMANENT_REDIRECT,
    assert_bad_request => BAD_REQUEST,
    assert_unauthorized => UNAUTHORIZED,
    assert_payment_required => PAYMENT_REQUIRED,
    assert_forbidden => FORBIDDEN,
    assert_not_found => NOT_FOUND,
    assert_method_not_allowed => METHOD_NOT_ALLOWED,
    assert_not_acceptable => NOT_ACCEPTABLE,
    assert_request_timeout => REQUEST_TIMEOUT,
    assert_conflict => CONFLICT,
    assert_gone => GONE,
    assert_unsupported_media_type => UNSUPPORTED_MEDIA_TYPE,
    assert_unprocessable => UNPROCESSABLE_ENTITY,
    assert_failed_dependency => FAILED_DEPENDENCY,
    assert_too_many_requests => TOO_MANY_REQUESTS,
    assert_internal_server_error => INTERNAL_SERVER_ERROR,
    assert_service_unavailable => SERVICE_UNAVAILABLE,
}

/// 单个字符串或字符串列表，用于正文断言的类型化输入。
pub struct ContentValues(Vec<String>);

impl From<&str> for ContentValues {
    fn from(value: &str) -> Self {
        Self(vec![value.to_owned()])
    }
}
impl From<String> for ContentValues {
    fn from(value: String) -> Self {
        Self(vec![value])
    }
}
impl From<&String> for ContentValues {
    fn from(value: &String) -> Self {
        Self::from(value.as_str())
    }
}
impl From<Vec<String>> for ContentValues {
    fn from(values: Vec<String>) -> Self {
        Self(values)
    }
}
impl From<&[&str]> for ContentValues {
    fn from(values: &[&str]) -> Self {
        Self(values.iter().map(|value| (*value).to_owned()).collect())
    }
}
impl<const N: usize> From<[&str; N]> for ContentValues {
    fn from(values: [&str; N]) -> Self {
        Self::from(values.as_slice())
    }
}
impl<const N: usize> From<&[&str; N]> for ContentValues {
    fn from(values: &[&str; N]) -> Self {
        Self::from(values.as_slice())
    }
}

pub(super) fn diagnostic_error(
    write: impl FnOnce(&mut Vec<u8>) -> io::Result<()>,
) -> Result<Infallible, HttpError> {
    let mut bytes = Vec::new();
    write(&mut bytes)?;
    Err(HttpError::DumpAndDie(
        String::from_utf8_lossy(&bytes).into_owned(),
    ))
}

fn escaped(value: &str, escape: bool) -> String {
    if escape {
        let mut result = String::new();
        crate::support::escape_html(&mut result, value);
        result
    } else {
        value.to_owned()
    }
}

fn find_text(body: &str, text: &str) -> Option<(usize, usize)> {
    let escaped = escaped(text, true);
    [
        body.find(&escaped).map(|offset| (offset, escaped.len())),
        body.find(text).map(|offset| (offset, text.len())),
    ]
    .into_iter()
    .flatten()
    .min_by_key(|(offset, _)| *offset)
}

fn normalized_text(value: &str) -> String {
    use std::sync::LazyLock;
    static WHITESPACE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\s+").expect("空白匹配表达式"));
    let stripped = crate::support::Stringable::from(value)
        .strip_tags(&[])
        .into_string();
    let decoded = crate::support::decode_html_entities(&stripped);
    WHITESPACE
        .replace_all(
            decoded.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b']),
            " ",
        )
        .into_owned()
}

impl TestResponse {
    /// 断言正文包含原文或 HTML 转义后的文本。
    #[track_caller]
    pub fn assert_see(&self, text: &str) -> &Self {
        assert!(
            find_text(&self.text(), text).is_some(),
            "响应正文应包含 {text:?}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 断言正文缺少原文和 HTML 转义后的文本。
    #[track_caller]
    pub fn assert_dont_see(&self, text: &str) -> &Self {
        assert!(
            find_text(&self.text(), text).is_none(),
            "响应正文不应包含 {text:?}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 逐字检查响应正文中的 HTML。
    #[track_caller]
    pub fn assert_see_html(&self, markup: &str) -> &Self {
        assert!(
            self.text().contains(markup),
            "响应正文应包含 HTML {markup:?}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 检查响应正文中不存在指定的原始 HTML。
    #[track_caller]
    pub fn assert_dont_see_html(&self, markup: &str) -> &Self {
        assert!(
            !self.text().contains(markup),
            "响应正文不应包含 HTML {markup:?}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 按顺序匹配每段文本的原文或转义形式。
    #[track_caller]
    pub fn assert_see_in_order(&self, texts: &[&str]) -> &Self {
        let body = self.text();
        let mut remaining = body.as_str();
        for text in texts {
            let (offset, length) = find_text(remaining, text).unwrap_or_else(|| {
                panic!(
                    "响应正文未按顺序包含 {texts:?}，缺少 {text:?}{}",
                    self.response_diagnostic()
                )
            });
            remaining = &remaining[offset + length..];
        }
        self
    }

    /// 按显式转义规则检查每个值。
    #[track_caller]
    pub fn assert_see_with_escape(&self, values: impl Into<ContentValues>, escape: bool) -> &Self {
        self.check_raw(values.into(), escape, false)
    }

    /// 按显式转义规则检查每个值是否缺失。
    #[track_caller]
    pub fn assert_dont_see_with_escape(
        &self,
        values: impl Into<ContentValues>,
        escape: bool,
    ) -> &Self {
        self.check_raw(values.into(), escape, true)
    }

    #[track_caller]
    fn check_raw(&self, values: ContentValues, escape: bool, negate: bool) -> &Self {
        for value in values.0 {
            let needle = escaped(&value, escape);
            let found = needle.is_empty()
                || self
                    .body
                    .windows(needle.len())
                    .any(|window| window == needle.as_bytes());
            assert_ne!(
                found,
                negate,
                "响应正文{}包含 {value:?}{}",
                if negate { "不应" } else { "应" },
                self.response_diagnostic()
            );
        }
        self
    }

    #[track_caller]
    pub fn assert_see_in_order_with_escape(&self, values: &[&str], escape: bool) -> &Self {
        let content = std::str::from_utf8(&self.body).unwrap_or_else(|error| {
            panic!(
                "顺序断言要求 UTF-8 响应正文，{error}{}",
                self.response_diagnostic()
            )
        });
        let decoded = crate::support::decode_html_entities(content);
        let mut remaining = decoded.as_ref();
        for value in values {
            let value = escaped(value, escape);
            if value.is_empty() || value == "0" {
                continue;
            }
            let needle = crate::support::decode_html_entities(&value);
            let offset = remaining.find(needle.as_ref()).unwrap_or_else(|| {
                panic!(
                    "响应正文未按顺序包含 {value:?}{}",
                    self.response_diagnostic()
                )
            });
            remaining = &remaining[offset + needle.len()..];
        }
        self
    }
    #[track_caller]
    pub fn assert_see_html_in_order(&self, values: &[&str]) -> &Self {
        self.assert_see_in_order_with_escape(values, false)
    }

    #[track_caller]
    pub fn assert_see_text(&self, values: impl Into<ContentValues>, escape: bool) -> &Self {
        self.check_text(values.into(), escape, false, false)
    }
    #[track_caller]
    pub fn assert_dont_see_text(&self, values: impl Into<ContentValues>, escape: bool) -> &Self {
        self.check_text(values.into(), escape, false, true)
    }
    #[track_caller]
    pub fn assert_see_text_in_order(&self, values: &[&str], escape: bool) -> &Self {
        self.check_text(values.into(), escape, true, false)
    }

    #[track_caller]
    fn check_text(
        &self,
        values: ContentValues,
        escape: bool,
        ordered: bool,
        negate: bool,
    ) -> &Self {
        let content = std::str::from_utf8(&self.body).unwrap_or_else(|error| {
            panic!(
                "文本断言要求 UTF-8 响应正文，{error}{}",
                self.response_diagnostic()
            )
        });
        let content = normalized_text(content);
        let mut remaining = content.as_str();
        for value in values.0 {
            let value = escaped(&value, escape);
            if value
                .trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
                .is_empty()
            {
                continue;
            }
            let needle = normalized_text(&value);
            let offset = remaining.find(&needle);
            assert_ne!(
                offset.is_some(),
                negate,
                "响应文本{}包含 {value:?}{}",
                if negate { "不应" } else { "应" },
                self.response_diagnostic()
            );
            if ordered {
                remaining = &remaining[offset.expect("已检查文本存在") + needle.len()..];
            }
        }
        self
    }
}

fn attachment_filename(disposition: &str) -> Option<String> {
    let mut quoted = false;
    let mut escaped = false;
    let mut parts = disposition.split(|ch| {
        if escaped {
            escaped = false;
        } else if quoted && ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            quoted = !quoted;
        }
        ch == ';' && !quoted
    });
    if !parts.next()?.trim().eq_ignore_ascii_case("attachment") {
        return None;
    }

    let mut fallback = None;
    let mut extended = None;
    for (key, value) in parts.filter_map(|part| part.split_once('=')) {
        let key = key.trim();
        let value = value.trim();
        if key.eq_ignore_ascii_case("filename*") && extended.is_none() {
            extended = Some(value);
        }
        if key.eq_ignore_ascii_case("filename") && fallback.is_none() {
            fallback = Some(value);
        }
    }
    if let Some((encoding, text)) = extended.and_then(|value| value.split_once('\''))
        && encoding.eq_ignore_ascii_case("utf-8")
        && let Some((_, text)) = text.split_once('\'')
        && let Ok(text) = percent_encoding::percent_decode_str(text).decode_utf8()
    {
        return Some(text.into_owned());
    }
    let filename = fallback?;
    let Some(value) = filename.strip_prefix('"') else {
        return Some(filename.to_owned());
    };
    let mut chars = value.strip_suffix('"')?.chars();
    let mut name = String::new();
    while let Some(ch) = chars.next() {
        name.push(if ch == '\\' { chars.next()? } else { ch });
    }
    Some(name)
}
