//! 应用处理器可返回的错误及 HTTP 失败构造函数。

use std::{
    any::type_name,
    backtrace::{Backtrace, BacktraceStatus},
    error::Error as StdError,
    fmt,
    panic::Location,
    sync::Arc,
};

use ::http::{HeaderName, HeaderValue};

use crate::{
    http::{HeaderMap, HttpError, IntoResponse, Response, StatusCode},
    log::{Log, LogContext},
};

/// 默认以应用错误作为失败值。
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// 保留原始错误类型、诊断上下文及 HTTP 响应选项。
#[derive(Clone)]
#[must_use = "请返回此错误，或在错误处理分支中显式处理它"]
pub struct Error(Arc<Details>);

#[derive(Clone)]
struct Details {
    cause: Arc<anyhow::Error>,
    name: &'static str,
    context: Vec<Message>,
    status: Option<StatusCode>,
    headers: Option<Box<HeaderMap>>,
    location: Option<&'static Location<'static>>,
    trace: Option<Arc<Backtrace>>,
    abort: bool,
    configured_message: Option<Box<str>>,
}

#[derive(Clone, Debug)]
struct Message(String);

impl fmt::Display for Message {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl StdError for Message {}

impl Error {
    pub(crate) fn from_boxed_ref(error: &(dyn StdError + 'static)) -> Option<Self> {
        error.downcast_ref::<Boxed>().map(|boxed| boxed.0.clone())
    }

    /// 指定原始错误在 HTTP 中使用的状态码。
    #[track_caller]
    pub fn new(status: impl crate::http::IntoStatusCode, cause: impl Into<anyhow::Error>) -> Self {
        let mut error = Self::from(cause);
        Arc::make_mut(&mut error.0).status = Some(status.into_status_code());
        error
    }

    /// 为开发者创建一条 500 诊断。
    #[track_caller]
    pub fn msg(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, Message(message.into()))
    }

    /// 附加需要随 HTTP 响应发送的头字段。
    #[track_caller]
    pub fn with_header<K, V>(mut self, name: K, value: V) -> Self
    where
        K: TryInto<HeaderName>,
        K::Error: fmt::Debug,
        V: TryInto<HeaderValue>,
        V::Error: fmt::Debug,
    {
        let Ok(name) = name.try_into() else {
            let _ = Log::warning("已跳过无效的异常响应头名称", &LogContext::new());
            return self;
        };
        let Ok(value) = value.try_into() else {
            let _ = Log::warning("已跳过无效的异常响应头值", &LogContext::new());
            return self;
        };
        Arc::make_mut(&mut self.0)
            .headers
            .get_or_insert_default()
            .append(name, value);
        self
    }

    pub fn status(&self) -> StatusCode {
        self.0
            .status
            .or_else(|| {
                self.is::<crate::rate_limit::TooManyAttempts>()
                    .then_some(StatusCode::TOO_MANY_REQUESTS)
            })
            .or_else(|| self.derived_status().map(|(status, _)| status))
            .or_else(|| self.downcast_ref::<HttpError>().map(HttpError::status))
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
    }

    pub fn type_name(&self) -> &'static str {
        self.0.name
    }

    pub fn is<E: StdError + Send + Sync + 'static>(&self) -> bool {
        self.downcast_ref::<E>().is_some()
    }

    pub fn downcast_ref<E: StdError + Send + Sync + 'static>(&self) -> Option<&E> {
        self.0
            .cause
            .downcast_ref::<E>()
            .or_else(|| {
                self.0
                    .cause
                    .downcast_ref::<Box<dyn StdError + Send + Sync>>()?
                    .downcast_ref::<E>()
            })
            .or_else(|| {
                let shared = self
                    .0
                    .cause
                    .downcast_ref::<crate::contracts::debug::SharedException>()?;
                crate::contracts::debug::Exception::Error(shared).downcast_ref::<E>()
            })
    }

    /// 从外部诊断上下文到原始错误逐项迭代。
    pub fn chain(&self) -> impl Iterator<Item = &(dyn StdError + 'static)> {
        self.0
            .context
            .iter()
            .rev()
            .map(|context| context as &(dyn StdError + 'static))
            .chain(self.0.cause.chain())
    }

    /// 附加诊断上下文，同时保留原始错误类型与来源。
    pub fn context(mut self, context: impl fmt::Display) -> Self {
        Arc::make_mut(&mut self.0)
            .context
            .push(Message(context.to_string()));
        self
    }

    pub fn location(&self) -> Option<&'static Location<'static>> {
        self.0.location
    }

    #[doc(hidden)]
    pub fn at(mut self, location: &'static Location<'static>) -> Self {
        Arc::make_mut(&mut self.0).location = Some(location);
        self
    }

    pub fn backtrace(&self) -> Option<&Backtrace> {
        if let Some(panic) = self.downcast_ref::<crate::errors::Panic>() {
            return panic.backtrace();
        }
        if let Some(trace) = self.0.trace.as_deref() {
            return Some(trace);
        }
        let trace = self.0.cause.backtrace();
        (trace.status() == BacktraceStatus::Captured).then_some(trace)
    }

    pub(crate) fn from_panic(panic: crate::errors::Panic) -> Self {
        let mut error = Self::new(StatusCode::INTERNAL_SERVER_ERROR, panic);
        Arc::make_mut(&mut error.0).location = None;
        error
    }

    pub(crate) fn from_shared(
        error: crate::contracts::debug::SharedException,
        status: StatusCode,
        name: Option<&'static str>,
    ) -> Self {
        let location = error.origin();
        let mut result = Self::new(status, error);
        let details = Arc::make_mut(&mut result.0);
        details.location = location;
        if let Some(name) = name {
            details.name = name;
        }
        result
    }

    pub(crate) fn from_dependency(
        error: crate::contracts::container::BindingResolutionError,
    ) -> Self {
        let mut cause: &(dyn StdError + 'static) = &error;
        for _ in 0..32 {
            if let Some(boxed) = cause.downcast_ref::<Boxed>() {
                return boxed.0.clone();
            }
            if let Some(HttpError::Application(error)) = cause.downcast_ref::<HttpError>() {
                return error.clone();
            }
            let Some(source) = cause.source() else { break };
            cause = source;
        }
        Self::from(error)
    }

    #[cfg(feature = "inertia")]
    pub(crate) fn from_boxed(cause: Box<dyn StdError + Send + Sync>, name: &'static str) -> Self {
        match cause.downcast::<Boxed>() {
            Ok(boxed) => boxed.0,
            Err(cause) => {
                let mut error = Self::from(anyhow::Error::from_boxed(cause));
                let details = Arc::make_mut(&mut error.0);
                details.name = name;
                details.location = None;
                error
            }
        }
    }

    pub(crate) fn cause(&self) -> &(dyn StdError + Send + Sync + 'static) {
        self.0.cause.as_ref().as_ref()
    }

    pub(crate) fn is_abort(&self) -> bool {
        self.0.abort
    }

    pub(crate) fn has_explicit_status(&self) -> bool {
        self.0.status.is_some()
    }

    pub(crate) fn with_resolved_status(&self, status: StatusCode, message: String) -> Self {
        let mut error = self.clone();
        let details = Arc::make_mut(&mut error.0);
        details.status = Some(status);
        details.configured_message = Some(message.into_boxed_str());
        error
    }

    pub(crate) fn public_message(&self) -> String {
        if let Some(message) = &self.0.configured_message {
            return message.to_string();
        }
        if self.0.status.is_none()
            && let Some((_, cause)) = self.derived_status()
        {
            return cause.to_string();
        }
        self.0.cause.to_string()
    }

    fn derived_status(&self) -> Option<(StatusCode, &(dyn StdError + 'static))> {
        self.0
            .cause
            .chain()
            .take(32)
            .find_map(|cause| crate::errors::declared_status(cause).map(|status| (status, cause)))
    }

    pub(crate) fn apply_headers(&self, headers: &mut HeaderMap) {
        if let Some(limit) = self.downcast_ref::<crate::rate_limit::TooManyAttempts>() {
            for (name, value) in &limit.headers() {
                headers.entry(name.clone()).or_insert_with(|| value.clone());
            }
        }
        if let Some(attached) = &self.0.headers {
            for name in attached.keys() {
                if !headers.contains_key(name) {
                    for value in attached.get_all(name) {
                        headers.append(name.clone(), value.clone());
                    }
                }
            }
        }
    }
}

impl<E: Into<anyhow::Error>> From<E> for Error {
    #[track_caller]
    fn from(error: E) -> Self {
        let cause = match error.into().downcast::<Boxed>() {
            Ok(Boxed(error)) => return error,
            Err(cause) => cause,
        };
        // 缓存工厂经驱动契约返回的应用错误仍携带原状态码和响应头。
        if let Some(original) = cause
            .downcast_ref::<crate::cache::CacheError>()
            .and_then(crate::cache::CacheError::application_error)
        {
            return original;
        }
        let trace = (cause.backtrace().status() != BacktraceStatus::Captured
            && !cause.is::<crate::errors::Panic>()
            && crate::errors::panic::captures_trace())
        .then(|| Arc::new(Backtrace::force_capture()))
        .filter(|trace| trace.status() == BacktraceStatus::Captured);
        let location = cause
            .downcast_ref::<crate::database::DatabaseError>()
            .and_then(crate::database::DatabaseError::query_location)
            .unwrap_or(Location::caller());
        Self(Arc::new(Details {
            cause: Arc::new(cause),
            name: type_name::<E>(),
            context: Vec::new(),
            status: None,
            headers: None,
            location: Some(location),
            trace,
            abort: false,
            configured_message: None,
        }))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for context in self.0.context.iter().rev() {
            write!(formatter, "{context}: ")?;
        }
        fmt::Display::fmt(&self.0.cause, formatter)
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Error")
            .field("message", &format_args!("{self}"))
            .field("cause", &self.0.cause)
            .field("location", &self.0.location)
            .finish()
    }
}

#[derive(Debug)]
struct Boxed(Error);

impl fmt::Display for Boxed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, formatter)
    }
}

impl StdError for Boxed {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(self.0.cause())
    }
}

impl From<Error> for Box<dyn StdError + Send + Sync> {
    fn from(error: Error) -> Self {
        Box::new(Boxed(error))
    }
}

impl From<Error> for HttpError {
    fn from(error: Error) -> Self {
        Self::Application(error)
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        Response::failed_build(self.into())
    }
}

#[track_caller]
fn for_abort(status: StatusCode, message: String) -> Error {
    let mut error = Error::new(status, Message(message));
    Arc::make_mut(&mut error.0).abort = true;
    error
}

/// 立即返回 HTTP 错误。支持状态码、公开文案及格式化参数。
#[macro_export]
macro_rules! abort {
    ($status:expr $(,)?) => {
        return ::core::result::Result::Err(::core::convert::From::from($crate::abort($status)))
    };
    ($status:expr, $message:literal $(,)?) => {
        $crate::abort!($status, ::std::format!($message))
    };
    ($status:expr, $format:literal, $($argument:tt)+) => {
        $crate::abort!($status, ::std::format!($format, $($argument)+))
    };
    ($status:expr, $message:expr $(,)?) => {
        return ::core::result::Result::Err(::core::convert::From::from($crate::abort_with(
            $status, $message,
        )))
    };
}

/// 创建带指定状态的 HTTP 错误。
#[track_caller]
pub fn abort(status: impl crate::http::IntoStatusCode) -> Error {
    let status = status.into_status_code();
    for_abort(
        status,
        status.canonical_reason().unwrap_or("HTTP Error").to_owned(),
    )
}

/// 创建带指定状态及公开提示的 HTTP 错误。
#[track_caller]
pub fn abort_with(status: impl crate::http::IntoStatusCode, message: impl Into<String>) -> Error {
    for_abort(status.into_status_code(), message.into())
}

/// 条件成立时返回 HTTP 错误。
#[track_caller]
pub fn abort_if(condition: bool, status: impl crate::http::IntoStatusCode) -> Result<()> {
    let status = status.into_status_code();
    if condition {
        Err(abort(status))
    } else {
        Ok(())
    }
}

/// 条件不成立时返回 HTTP 错误。
#[track_caller]
pub fn abort_unless(condition: bool, status: impl crate::http::IntoStatusCode) -> Result<()> {
    abort_if(!condition, status)
}

/// 以供开发者诊断的消息构造 500 错误。
#[track_caller]
pub fn fail(message: impl Into<String>) -> Error {
    Error::msg(message)
}

/// 为结果中的错误补充诊断上下文。
pub trait ErrorContext<T> {
    fn context(self, context: impl fmt::Display) -> Result<T>;

    fn with_context<C: fmt::Display>(self, context: impl FnOnce() -> C) -> Result<T>;
}

impl<T, E: Into<Error>> ErrorContext<T> for Result<T, E> {
    #[track_caller]
    fn context(self, context: impl fmt::Display) -> Result<T> {
        self.with_context(|| context)
    }

    #[track_caller]
    fn with_context<C: fmt::Display>(self, context: impl FnOnce() -> C) -> Result<T> {
        match self {
            Ok(value) => Ok(value),
            Err(error) => Err(error.into().context(context())),
        }
    }
}

/// 将缺失值转换为指定的 HTTP 错误。
pub trait OrAbort<T> {
    fn or_abort(self, status: impl crate::http::IntoStatusCode) -> Result<T>;
}

impl<T> OrAbort<T> for Option<T> {
    #[track_caller]
    fn or_abort(self, status: impl crate::http::IntoStatusCode) -> Result<T> {
        let status = status.into_status_code();
        match self {
            Some(value) => Ok(value),
            None => Err(abort(status)),
        }
    }
}
