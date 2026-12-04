//! Application exception reporting and rendering.

mod facade;
mod handler;
mod native_report;
pub use facade::Exceptions;
pub use native_report::report;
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
    let mut response =
        view_exception::scope(error.clone(), handler.handle_http(request, error.clone())).await;
    if let Some(build_error) = response.take_build_error() {
        // 异常响应本身构造失败时直接返回错误状态，避免再次执行同一个渲染器。
        response = build_error.bare_response();
    } else if let Err(render_error) = response.resolve_pending_view(request).await {
        response = render_error.bare_response();
    }
    crate::testing::exception_handler_fake::capture_handled_error(response, error)
}
