use std::error::Error;

pub use axum::body::Body;

pub(crate) fn is_length_limit_error(error: &(dyn Error + 'static)) -> bool {
    std::iter::successors(Some(error), |&source| source.source())
        .take(32)
        .any(|source| source.is::<http_body_util::LengthLimitError>())
}
