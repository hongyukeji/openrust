//! Providers for foundation request services.

use std::fmt;

mod form_request_service_provider;

pub use form_request_service_provider::FormRequestServiceProvider;

/// 应用选用的包和应用 Provider 清单。
#[derive(Clone, Default)]
pub struct Providers(pub(super) Vec<&'static str>);

impl Providers {
    /// 按注册顺序返回 Provider 的 Rust 类型名。
    pub fn names(&self) -> impl ExactSizeIterator<Item = &'static str> + '_ {
        self.0.iter().copied()
    }
}

impl fmt::Debug for Providers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.names()).finish()
    }
}
