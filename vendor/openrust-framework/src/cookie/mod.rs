//! Cookie creation, encryption middleware, and response queues.

mod cookie_definition;
mod cookie_jar;
mod cookie_service_provider;
mod cookie_value_prefix;
pub(crate) mod facade;
pub mod middleware;

pub use cookie_definition::{Cookie, CookieOptions, Removal, SameSite};
pub use cookie_jar::CookieJar;
pub use cookie_service_provider::CookieServiceProvider;
pub use cookie_value_prefix::CookieValuePrefix;

/// A cookie creation, encoding, or protection failure.
#[derive(Debug)]
pub struct CookieError;

pub(crate) fn report_session_overflow(
    stage: &str,
    size: usize,
    limit: usize,
) -> Result<(), crate::http::HttpError> {
    use crate::support::facades::Config;

    let error = crate::fail(format!(
        "{stage}会话 Cookie 为 {size} 字节，超过浏览器的 {limit} 字节限制，请减少会话数据或改用服务端驱动"
    ));
    if Config::get("app.debug")?.and_then(|value| value.as_bool()) == Some(true)
        || Config::get("app.env")?
            .as_ref()
            .and_then(|value| value.as_str())
            == Some("testing")
    {
        return Err(error.into());
    }
    crate::report(error);
    Ok(())
}

impl std::fmt::Display for CookieError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("invalid cookie or unavailable cookie scope")
    }
}

impl std::error::Error for CookieError {}

impl From<CookieError> for crate::http::HttpError {
    fn from(source: CookieError) -> Self {
        Self::Internal {
            source: Box::new(source),
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct ResponseCookies(pub(crate) Vec<(::http::HeaderValue, Cookie)>);

#[derive(Clone)]
pub(crate) struct CookieEncryption {
    pub(crate) encrypter: std::sync::Arc<dyn crate::contracts::encryption::Encrypter>,
    pub(crate) exceptions: std::sync::Arc<std::collections::HashSet<String>>,
    pub(crate) request_headers: std::sync::Arc<::http::HeaderMap>,
    pub(crate) plaintext: Option<crate::testing::PlaintextRequestCookies>,
}

impl CookieEncryption {
    pub(crate) fn decrypt_request_value(
        encrypter: &dyn crate::contracts::encryption::Encrypter,
        name: &str,
        ciphertext: &str,
    ) -> Result<Option<String>, ()> {
        let clear = zeroize::Zeroizing::new(encrypter.decrypt_string(ciphertext).map_err(|_| ())?);
        Ok(
            CookieValuePrefix::validate(name, &clear, encrypter.get_all_keys())
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .map(str::to_owned),
        )
    }

    pub(crate) fn request_cookie(&self, name: &str) -> Option<String> {
        crate::http::parse_native_cookies(&self.request_headers)
            .filter(|cookie| cookie.name() == name)
            .find_map(|cookie| {
                if self.exceptions.contains(name)
                    || self
                        .plaintext
                        .as_ref()
                        .is_some_and(|cookies| cookies.0.contains(name))
                {
                    return Some(cookie.value().to_owned());
                }
                Self::decrypt_request_value(self.encrypter.as_ref(), name, cookie.value())
                    .ok()
                    .flatten()
            })
    }
}
