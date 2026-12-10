//! 声明可由 HTTP 异常处理器识别的错误状态。

use std::error::Error;

use crate::{contracts::debug::Exception, http::StatusCode};

#[doc(hidden)]
pub use inventory as __inventory;
pub use openrust_routing_macros::Status;

mod configuration;
pub(crate) use configuration::ErrorOrigin;
pub use configuration::Errors;

pub(crate) mod panic;
pub use panic::{Panic, PanicLocation};

#[doc(hidden)]
pub struct __Status {
    pub of: fn(&(dyn Error + 'static)) -> Option<StatusCode>,
}

inventory::collect!(__Status);

pub(crate) fn derived_status(exception: &Exception<'_>) -> Option<StatusCode> {
    let mut error = exception.root_error();
    for _ in 0..32 {
        if let Some(status) = declared_status(error) {
            return Some(status);
        }
        if matches!(exception, Exception::Mapped(_)) {
            break;
        }
        error = error.source()?;
    }
    None
}

pub(crate) fn declared_status(error: &(dyn Error + 'static)) -> Option<StatusCode> {
    if error.is::<crate::http::middleware::TokenMismatch>() {
        return Some(StatusCode::FORBIDDEN);
    }
    inventory::iter::<__Status>
        .into_iter()
        .find_map(|entry| (entry.of)(error))
}
