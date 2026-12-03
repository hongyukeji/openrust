//! Application exception reporting and rendering.

mod facade;
mod handler;
pub use facade::Exceptions;
mod render;
mod reportable_handler;
pub use reportable_handler::{ReportableHandler, ReportableTypeError};
mod validation_redirect;

pub use handler::Handler;
pub(crate) use handler::reporting;
pub(super) use render::maintenance_page;

pub(crate) mod view_exception;

pub(crate) async fn handle_http_error(
    handler: &dyn crate::contracts::debug::ExceptionHandler,
    request: &mut crate::http::Request,
    error: crate::http::HttpError,
) -> crate::http::Response {
    if let crate::http::HttpError::Response(rejection) = &error
        && rejection.is_extractor_rejection()
    {
        return error.bare_response();
    }
    let error = std::sync::Arc::new(error);
    let response =
        view_exception::scope(error.clone(), handler.handle_http(request, error.clone())).await;
    crate::testing::exception_handler_fake::capture_handled_error(response, error)
}
