use std::sync::Arc;

use crate::{Application, Result, console::ConsoleFuture, container::TypedCallback};

/// `when` 和 `skip` 的谓词可返回 `bool` 或 `openrust::Result<bool>`。
pub trait FilterResult: sealed::Filter {}

impl FilterResult for bool {}
impl FilterResult for Result<bool> {}

mod sealed {
    use crate::Result;

    pub trait Filter {
        fn into_result(self) -> Result<bool>;
    }

    impl Filter for bool {
        fn into_result(self) -> Result<bool> {
            Ok(self)
        }
    }

    impl Filter for Result<bool> {
        fn into_result(self) -> Result<bool> {
            self
        }
    }
}

pub(super) type Predicate =
    dyn Fn(&Application) -> ConsoleFuture<'static, Result<bool>> + Send + Sync;

pub(super) fn boxed_app_filter(
    filter: impl Fn(&Application) -> bool + Send + Sync + 'static,
) -> Arc<Predicate> {
    Arc::new(move |app| Box::pin(std::future::ready(Ok(filter(app)))))
}

pub(super) fn boxed_filter<H, Args>(filter: H) -> Arc<Predicate>
where
    H: TypedCallback<Args>,
    H::Output: FilterResult,
{
    let filter = Arc::new(filter);
    Arc::new(move |_| {
        let filter = filter.clone();
        Box::pin(async move { sealed::Filter::into_result(filter.call().await?) })
    })
}
