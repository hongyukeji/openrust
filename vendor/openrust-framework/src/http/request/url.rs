use std::fmt::Display;

use ::http::{header::HOST, uri::Authority};
use serde_json::Value;

use crate::{
    http::{HttpError, proxy::parse_authority},
    support::{Arr, Collection},
};

use super::{Request, matches_pattern};

mod query;

impl Request {
    pub fn normalize_query_string(query: &str) -> Result<String, HttpError> {
        query::canonical(query)
    }
    /// 返回有效主机，保留原始拼写并去掉端口。缺少有效来源时返回 `localhost`。
    pub fn host(&self) -> String {
        self.effective_authority().map_or_else(
            |_| "localhost".to_owned(),
            |authority| authority.host().to_owned(),
        )
    }

    /// 返回去掉端口并规范化的应用主机。
    pub fn get_host(&self) -> Result<String, HttpError> {
        Ok(host_name(&self.effective_authority()?))
    }

    /// Returns the effective host and any non-default port.
    pub fn http_host(&self) -> Result<String, HttpError> {
        let authority = self.effective_authority()?;
        let host = host_name(&authority);
        match authority.port_u16() {
            Some(port) if port != if self.secure() { 443 } else { 80 } => {
                Ok(format!("{host}:{port}"))
            }
            _ => Ok(host),
        }
    }

    pub fn scheme_and_http_host(&self) -> Result<String, HttpError> {
        let scheme = if self.secure() { "https" } else { "http" };
        Ok(format!("{scheme}://{}", self.http_host()?))
    }

    /// 返回有效协议与主机，保留请求中明确指定的端口。
    pub fn origin(&self) -> String {
        let scheme = if self.is_secure() { "https" } else { "http" };
        if let Ok(authority) = self.effective_authority() {
            return format!("{scheme}://{authority}");
        }
        format!("{scheme}://localhost")
    }

    /// Returns the origin and trusted proxy base path.
    pub fn root(&self) -> Result<String, HttpError> {
        Ok(format!(
            "{}{}",
            self.scheme_and_http_host()?,
            self.get_base_url()
        ))
    }

    /// 返回有效来源及原始编码路径。
    pub fn url(&self) -> String {
        format!("{}{}", self.origin(), self.path())
    }

    /// 返回有效来源及原始请求目标，保留查询串的编码和顺序。
    pub fn full_url(&self) -> String {
        let target = self
            .uri()
            .path_and_query()
            .map_or("/", |target| target.as_str());
        format!("{}{target}", self.origin())
    }

    /// 返回代理基础路径与应用路径组成的 URL，移除尾部斜杠。
    pub fn normalized_url(&self) -> Result<String, HttpError> {
        Ok(format!(
            "{}{}",
            self.root()?,
            self.get_path_info().trim_end_matches('/')
        ))
    }

    /// 返回应用 URL 及规范化后的查询串。
    pub fn normalized_full_url(&self) -> Result<String, HttpError> {
        let url = self.normalized_url()?;
        let query = query::canonical(self.effective_uri().query().unwrap_or_default())?;
        Ok(if query.is_empty() {
            url
        } else {
            format!("{url}{}{query}", self.query_separator())
        })
    }

    /// Checks the full request URL against any supplied wildcard pattern.
    pub fn full_url_is(&self, patterns: &[&str]) -> Result<bool, HttpError> {
        let url = self.normalized_full_url()?;
        Ok(patterns
            .iter()
            .any(|pattern| matches_pattern(&url, pattern)))
    }

    /// 添加查询参数，使用新值替换同名参数及其方括号子项。
    pub fn full_url_with_query<Q, Kind>(&self, additional: Q) -> Q::Output
    where
        Q: FullUrlQueryAddition<Kind>,
    {
        additional.add_to(self)
    }

    fn full_url_with_json_query(&self, additional: &Value) -> Result<String, HttpError> {
        if !Arr::accessible(additional) {
            return Err(HttpError::InvalidRequest);
        }
        let current = self.query(None)?.unwrap_or_default();
        let (url, query) = if empty_query(&current) {
            (self.normalized_full_url()?, additional.clone())
        } else {
            let query = Collection::from_value(current)
                .merge(Collection::from_value(additional.clone()))
                .to_array()?;
            (self.normalized_url()?, query)
        };
        let query = query::encode(&query)?;
        Ok(format!("{url}{}{query}", self.query_separator()))
    }

    /// 移除指定查询参数及其方括号子项。
    pub fn full_url_without_query<Q, Kind>(&self, keys: Q) -> Q::Output
    where
        Q: FullUrlQueryRemoval<Kind>,
    {
        keys.remove_from(self)
    }

    fn full_url_without_json_query(&self, keys: &[&str]) -> Result<String, HttpError> {
        let mut current = self.query(None)?.unwrap_or_default();
        for key in keys {
            Arr::forget(&mut current, key).map_err(|_| HttpError::InvalidRequest)?;
        }
        let url = self.normalized_url()?;
        Ok(if empty_query(&current) {
            url
        } else {
            format!(
                "{url}{}{}",
                self.query_separator(),
                query::encode(&current)?
            )
        })
    }

    fn native_query_pairs(&self) -> Vec<(String, String)> {
        self.uri()
            .query()
            .and_then(|query| serde_urlencoded::from_str(query).ok())
            .unwrap_or_default()
    }

    fn full_url_with_pairs(&self, pairs: &[(String, String)]) -> String {
        let root = self.url();
        if pairs.is_empty() {
            return root;
        }
        let query = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs)
            .finish();
        format!("{root}?{query}")
    }

    fn query_separator(&self) -> &'static str {
        if self.get_base_url().is_empty() && self.get_path_info() == "/" {
            "/?"
        } else {
            "?"
        }
    }

    fn effective_authority(&self) -> Result<Authority, HttpError> {
        let authority = self
            .effective_uri()
            .authority()
            .map(Authority::as_str)
            .or_else(|| self.headers().get(HOST)?.to_str().ok())
            .ok_or(HttpError::InvalidRequest)?;
        parse_authority(authority)
    }
}

/// 请求 URL 接受有序键值对，也兼容已有的 JSON 参数对象。
pub trait FullUrlQueryAddition<Kind> {
    type Output;

    #[doc(hidden)]
    fn add_to(self, request: &Request) -> Self::Output;
}

impl FullUrlQueryAddition<()> for &Value {
    type Output = Result<String, HttpError>;

    fn add_to(self, request: &Request) -> Self::Output {
        request.full_url_with_json_query(self)
    }
}

impl<I, K, V> FullUrlQueryAddition<(K, V)> for I
where
    I: IntoIterator<Item = (K, V)>,
    K: Into<String>,
    V: Display,
{
    type Output = String;

    fn add_to(self, request: &Request) -> Self::Output {
        let added: Vec<(String, String)> = self
            .into_iter()
            .map(|(key, value)| (key.into(), value.to_string()))
            .collect();
        let mut pairs = request.native_query_pairs();
        pairs.retain(|(key, _)| {
            !added
                .iter()
                .any(|(name, _)| query_parameter_matches(key, name))
        });
        pairs.extend(added);
        request.full_url_with_pairs(&pairs)
    }
}

/// 请求 URL 接受迭代的原始查询键，也兼容旧的点路径切片。
pub trait FullUrlQueryRemoval<Kind> {
    type Output;

    #[doc(hidden)]
    fn remove_from(self, request: &Request) -> Self::Output;
}

impl FullUrlQueryRemoval<()> for &[&str] {
    type Output = Result<String, HttpError>;

    fn remove_from(self, request: &Request) -> Self::Output {
        request.full_url_without_json_query(self)
    }
}

impl<const N: usize> FullUrlQueryRemoval<()> for &[&str; N] {
    type Output = Result<String, HttpError>;

    fn remove_from(self, request: &Request) -> Self::Output {
        request.full_url_without_json_query(self)
    }
}

impl FullUrlQueryRemoval<()> for &Vec<&str> {
    type Output = Result<String, HttpError>;

    fn remove_from(self, request: &Request) -> Self::Output {
        request.full_url_without_json_query(self)
    }
}

impl<'a, I> FullUrlQueryRemoval<(&'a str,)> for I
where
    I: IntoIterator<Item = &'a str>,
{
    type Output = String;

    fn remove_from(self, request: &Request) -> Self::Output {
        let keys: Vec<_> = self.into_iter().collect();
        let mut pairs = request.native_query_pairs();
        pairs.retain(|(key, _)| !keys.iter().any(|name| query_parameter_matches(key, name)));
        request.full_url_with_pairs(&pairs)
    }
}

fn query_parameter_matches(key: &str, name: &str) -> bool {
    key == name
        || key
            .strip_prefix(name)
            .is_some_and(|suffix| suffix.starts_with('['))
}

fn host_name(authority: &Authority) -> String {
    authority.host().trim_end_matches('.').to_ascii_lowercase()
}

fn empty_query(query: &Value) -> bool {
    match query {
        Value::Object(entries) => entries.is_empty(),
        Value::Array(entries) => entries.is_empty(),
        _ => true,
    }
}
