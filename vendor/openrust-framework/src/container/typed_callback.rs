use std::any::type_name;

use crate::{Result, config::Section, support::facades::current_container};

use super::{__ServiceDependency, Container, Inject};

/// 应用在调用时解析其类型化参数的可重复执行异步回调。
///
/// 回调可接收最多 16 个 `Inject<T>` 或 `Section<T>` 参数。带参数的回调
/// 需要应用作用域。服务工厂错误及配置解析错误由 `call` 返回。
pub trait TypedCallback<Args>: Send + Sync + 'static {
    type Output;

    fn call(&self) -> impl Future<Output = Result<Self::Output>> + Send;

    #[doc(hidden)]
    fn missing_dependency(_container: &Container) -> Option<&'static str> {
        None
    }
}

/// 只通过副作用工作的回调可返回 `()` 或 `openrust::Result<()>`。
pub trait CallbackResult: sealed::Result {
    #[doc(hidden)]
    fn into_result(self) -> Result<()>;
}

impl CallbackResult for () {
    fn into_result(self) -> Result<()> {
        Ok(())
    }
}

impl CallbackResult for Result<()> {
    fn into_result(self) -> Result<()> {
        self
    }
}

mod sealed {
    pub trait Result {}
    impl Result for () {}
    impl Result for crate::Result<()> {}
}

trait Argument: __ServiceDependency {
    fn service_name() -> &'static str;
}

impl<T: ?Sized + Send + Sync + 'static> Argument for Inject<T> {
    fn service_name() -> &'static str {
        type_name::<T>()
    }
}

impl<T: crate::config::ConfigSection> Argument for Section<T> {
    fn service_name() -> &'static str {
        type_name::<T>()
    }
}

impl<H, F, R> TypedCallback<()> for H
where
    H: Fn() -> F + Send + Sync + 'static,
    F: Future<Output = R> + Send,
    R: Send,
{
    type Output = R;

    async fn call(&self) -> Result<R> {
        Ok(self().await)
    }
}

macro_rules! impl_typed_callback {
    ($($argument:ident),+) => {
        impl<H, F, R, $($argument),+> TypedCallback<($($argument,)+)> for H
        where
            H: Fn($($argument),+) -> F + Send + Sync + 'static,
            F: Future<Output = R> + Send,
            R: Send,
            $($argument: Argument + Send,)+
        {
            type Output = R;

            async fn call(&self) -> Result<R> {
                let container = current_container().expect("带参数的异步回调必须在应用作用域中执行");
                Ok(self($($argument::resolve(&container).await?),+).await)
            }

            fn missing_dependency(container: &Container) -> Option<&'static str> {
                $(if !$argument::available(container) {
                    return Some($argument::service_name());
                })+
                None
            }
        }
    };
}

macro_rules! callback_arities {
    (($($prefix:ident),*) $head:ident $(, $tail:ident)*) => {
        impl_typed_callback!($($prefix,)* $head);
        callback_arities!(($($prefix,)* $head) $($tail),*);
    };
    (($($prefix:ident),*)) => {};
}

callback_arities!(() A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11, A12, A13, A14, A15, A16);
