//! Session state shared within an HTTP request.

/// Web 会话守卫保存登录用户标识的路径。
pub const USER_ID_KEY: &str = "_auth.web.id";

/// 表单路径逐段读取，带点的字面键不能覆盖嵌套字段。
pub(crate) fn old_input_field<'a>(
    input: &'a serde_json::Value,
    path: &str,
) -> Option<&'a serde_json::Value> {
    let mut parts = path.split('.');
    let root = input.as_object()?.get(parts.next()?)?;
    parts.try_fold(root, |value, part| match value {
        serde_json::Value::Array(items) => items.get(part.parse::<usize>().ok()?),
        serde_json::Value::Object(fields) => fields.get(part),
        _ => None,
    })
}

mod array_session_handler;
mod blocking;
mod branch_sessions;
mod cache_based_session_handler;
mod cookie_session_handler;
mod current;
mod database_session_handler;
mod encrypted_store;
pub(crate) mod facade;
mod facade_store;
mod file_session_handler;
pub mod middleware;
mod null_session_handler;
mod session_manager;
mod session_service_provider;
mod store;
mod store_access;

use std::{future::Future, pin::Pin};

mod drivers;
pub use crate::contracts::session::Write;
pub use crate::foundation::http::middleware::PreventRequestForgery;
pub use crate::http::ResponseFlash as Flash;
pub use array_session_handler::{ArraySessionHandler, MemoryStore};
pub(crate) use blocking::{RouteBlock, SessionLock};
pub(crate) use branch_sessions::BranchSessions;
pub use cache_based_session_handler::CacheBasedSessionHandler;
pub use cookie_session_handler::CookieSessionHandler;
pub(crate) use current::MiddlewareSession;
pub use current::{Session, SessionInternals};
pub use database_session_handler::{
    DatabaseSessionHandler, DatabaseSessionMetadata, DatabaseSessionRecord,
};
pub use drivers::{Drivers, Identity, SessionStore};
pub use encrypted_store::EncryptedStore;
pub use file_session_handler::FileSessionHandler;
pub use middleware::StartSession;
pub use null_session_handler::NullSessionHandler;
pub use session_manager::SessionManager;
pub use session_service_provider::SessionServiceProvider;
pub(crate) use store::SessionState;
pub use store::Store;

/// 当前请求的 CSRF 令牌，未启动会话时返回错误。
pub fn csrf_token() -> crate::Result<String> {
    let owner = crate::support::facades::current_container().ok_or(SessionError::Configuration)?;
    crate::http::request_context::csrf_token(&owner)
        .ok_or_else(|| SessionError::Configuration.into())
}

/// 生成可以直接放入表单的隐藏字段。
pub fn csrf_field() -> crate::Result<crate::http::Html> {
    Ok(token_field(&csrf_token()?))
}

pub(crate) fn token_field(token: &str) -> crate::http::Html {
    let mut html = String::from(r#"<input type="hidden" name="_token" value=""#);
    crate::support::escape_html(&mut html, token);
    html.push_str(r#"" autocomplete="off">"#);
    crate::http::Html::raw(html)
}
pub(crate) use store::random_alphanumeric;
pub(crate) use store::{
    CacheAttributes, PASSWORD_CONFIRMED_AT, confirmation_seconds, get as get_attribute,
    insert as insert_attribute, remove as remove_attribute,
};

/// An asynchronous session or storage operation.
pub type SessionFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The result of a session operation.
pub type SessionResult<T> = Result<T, SessionError>;

/// A session configuration, encoding, or storage failure.
#[derive(Debug)]
#[non_exhaustive]
pub enum SessionError {
    Configuration,
    Encoding,
    InvalidValue,
    PayloadTooLarge,
    Storage,
    Clock,
    Random,
    UnprotectedCookie,
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Configuration => "invalid session configuration",
            Self::Encoding => "invalid session payload",
            Self::InvalidValue => "invalid session attribute value",
            Self::PayloadTooLarge => "session payload exceeds the configured limit",
            Self::Storage => "session storage is unavailable",
            Self::Clock => "session clock is unavailable",
            Self::Random => "session randomness is unavailable",
            Self::UnprotectedCookie => "session cookie requires encryption",
        })
    }
}

impl std::error::Error for SessionError {}

/// A typed attribute stored in a session.
pub type Value = serde_json::Value;

/// 由可信的进程内请求扩展提供，在启动会话后写入一次。
#[derive(Debug, Clone)]
pub struct SessionSeed(pub serde_json::Map<String, Value>);

impl From<SessionError> for crate::http::HttpError {
    fn from(source: SessionError) -> Self {
        Self::Internal {
            source: Box::new(source),
        }
    }
}
