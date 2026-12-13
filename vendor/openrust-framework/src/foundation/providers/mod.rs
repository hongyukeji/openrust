//! Providers for foundation request services.

use std::fmt;

use crate::support::ServiceProvider;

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

/// 在构建应用时按顺序添加 Provider。
pub struct ProviderRegistrar<'a>(pub(super) &'a mut Vec<Box<dyn ServiceProvider>>);

impl ProviderRegistrar<'_> {
    /// 添加一个 Provider，最终装配时按实际类型去重。
    pub fn add<P: ServiceProvider>(&mut self, provider: P) -> &mut Self {
        self.0.push(Box::new(provider));
        self
    }

    /// 添加由包或应用提供的 Provider 实例。
    pub fn extend(
        &mut self,
        providers: impl IntoIterator<Item = Box<dyn ServiceProvider>>,
    ) -> &mut Self {
        self.0.extend(providers);
        self
    }
}
