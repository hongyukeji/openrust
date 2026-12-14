//! Middleware for HTTP protocol behavior.

pub use crate::foundation::http::middleware::{
    ConvertEmptyStringsToNull, PreventRequestForgery, TokenMismatch, TrimStrings,
};

mod body_limits;
mod handle_cors;
mod prevent_stale_database_reads;
pub use prevent_stale_database_reads::PreventStaleDatabaseReads;
mod security_headers;
mod set_cache_headers;
mod set_locale;
mod spoof_methods;
pub(crate) use set_locale::PrivateLocaleResponse;
mod timeout;
mod throttle;
pub use throttle::Throttle;
mod validate_path_encoding;
mod validate_post_size;
mod validate_signature;

pub(crate) use body_limits::BodyLimits;
pub use body_limits::{LimitBody, LimitUploads};
pub use handle_cors::HandleCors;
pub use super::trusted_hosts::TrustHosts;
pub use super::proxy::InvalidProxy;
pub use security_headers::SecurityHeaders;
pub(crate) use handle_cors::SkipCallback as CorsSkipCallback;
pub(super) use set_cache_headers::set_public_cache_control;
#[cfg(feature = "inertia")]
pub(crate) use set_cache_headers::tag_rendered;
pub use set_cache_headers::{CacheHeaders, SetCacheHeaders};
pub use set_locale::{LocaleSelection, SetLocale};
pub(crate) use spoof_methods::MethodOverrideApplied;
pub use spoof_methods::SpoofMethods;
pub use timeout::{TimedOut, Timeout};
pub use validate_path_encoding::ValidatePathEncoding;
pub use validate_post_size::ValidatePostSize;
pub use validate_signature::{ValidateSignature, ValidateSignatureIgnoring};

mod prefers_json_responses;
pub use prefers_json_responses::PrefersJsonResponses;

mod protect_sensitive_data;
pub use protect_sensitive_data::ProtectSensitiveData;

pub(super) fn closest_limit<T: std::any::Any + Copy>(
    stack: &[std::sync::Arc<dyn crate::contracts::http::Middleware>],
) -> Option<T> {
    stack.iter().rev().find_map(|middleware| {
        let middleware: &dyn std::any::Any = middleware.as_ref();
        middleware.downcast_ref::<T>().copied()
    })
}
