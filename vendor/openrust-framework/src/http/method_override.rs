use std::borrow::Cow;

use super::{HttpError, Method};

static DEFAULT_METHODS: [Method; 3] = [Method::PUT, Method::PATCH, Method::DELETE];

/// 每个应用的 HTTP 方法覆写策略，不修改进程级全局设置。
#[derive(Clone, Debug)]
pub struct MethodOverride {
    pub parameter: bool,
    allowed: Option<Cow<'static, [Method]>>,
    native: bool,
}
impl Default for MethodOverride {
    fn default() -> Self {
        Self {
            parameter: true,
            allowed: Some(Cow::Borrowed(&DEFAULT_METHODS)),
            native: true,
        }
    }
}
impl MethodOverride {
    pub fn new(parameter: bool, allowed: Option<Vec<Method>>) -> Result<Self, HttpError> {
        if allowed.as_ref().is_some_and(|methods| {
            methods.iter().any(|method| {
                matches!(
                    *method,
                    Method::GET | Method::HEAD | Method::CONNECT | Method::TRACE
                )
            })
        }) {
            return Err(HttpError::InvalidRequest);
        }
        Ok(Self {
            parameter,
            allowed: allowed.map(Cow::Owned),
            native: false,
        })
    }
    pub(crate) fn uses_native_rules(&self) -> bool {
        self.native
    }

    pub fn allowed(&self) -> Option<&[Method]> {
        self.allowed.as_deref()
    }
}
