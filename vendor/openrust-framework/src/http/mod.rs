//! Transport-independent types for the HTTP request lifecycle.

use std::{future::Future, pin::Pin};

mod api_result;
mod around;
mod axum_path;
mod binary_file_response;
mod body;
pub mod client;
mod delete_after_send;
mod download;
mod error;
mod extract;
mod file;
mod html;
mod http_response_exception;
mod into_response;
mod json;
mod json_formatter;
mod jsonp_response;
mod method_override;
pub(crate) use around::apply_group;
pub use around::{Around, AroundLayer, AroundService, call_next};
pub mod middleware;
mod next;
mod tower_layer;
pub use method_override::MethodOverride;
mod proxy;
mod redirect;
mod redirect_response;
mod request;
pub(crate) use request::cookies::parse_native as parse_native_cookies;
pub mod request_id;
mod request_macros;
pub use request_id::RequestId;
pub use request_macros::RequestMacro;
pub(crate) use request_macros::{RequestMacros, RequestServiceProvider};
pub mod resources;
mod response;
mod response_factory;
pub mod sse;
mod status;
mod stream_scope;
mod streamed;
mod streamed_response;
mod success;
mod trusted_hosts;
mod uploaded_file;

pub use ::http::{
    Extensions, HeaderMap, Method, StatusCode, Uri, request::Parts as RequestParts,
    response::Parts as ResponseParts,
};
/// 请求扩展，使用 ApiResult 渲染已协商为 JSON 的异常。
#[derive(Clone)]
pub struct ApiResultErrors;

pub use crate::redirect;
pub use api_result::{ApiResult, ApiResultPath, PageMeta};
pub use body::Body;
pub use body::BodyTimedOut;
pub(crate) use body::{BodyTimeout, is_body_timeout, is_length_limit_error};
pub use download::Download;
pub(crate) use download::{content_disposition, filename_header};
pub(crate) use error::api_error_code;
pub use error::{HttpError, abort, abort_responsable, abort_response};
pub(crate) use extract::RequestPartsGuard;
pub(crate) use extract::RequestServices;
pub use extract::{AxumBody, AxumParts, FromRequest, FromRequestParts};
pub use file::File;
pub use html::Html;
pub use http_response_exception::HttpResponseException;
pub use into_response::IntoResponse;
pub use json::Json;
pub(crate) use json::native_rejection;
pub(crate) use json::parse_json_value;
pub use next::BorrowedNext;
mod owned_middleware;
pub use openrust_routing_macros::middleware;
pub use owned_middleware::{Middleware, Next};
pub(crate) use proxy::{ProxyPolicy, ProxyRequest};
pub use proxy::{RequestSecurity, TrustedProxyHeaders};
pub use redirect::Redirect;
pub use redirect_response::RedirectResponse;
pub(crate) use request::context as request_context;
pub use request::{
    FullUrlQueryAddition, FullUrlQueryRemoval, Request, RequestAttributes, RequestField,
    RequestValue, ResolvedRoute, RouteResolver, UserResolver,
};
pub(crate) use request::{parse_query, parse_uri_query};
pub use response::Response;
pub use response::ResponseFlash;
pub use response::ResponseHeaders;
pub(crate) use response::ResponseKind;
pub(crate) use response::ResponseOutput;
pub(crate) use response::{InvalidResponseHeader, parse_response_header, pending_header};
pub(crate) use response_factory::ResponseServiceProvider;
pub use response_factory::{ResponseFactory, ResponseMacro};
pub use status::IntoStatusCode;
pub use streamed::{ClientGone, Sender, Streamed};
pub use streamed_response::{JsonStream, StreamedEvent, StreamedJson};
pub use success::{Created, NoContent};
pub use tower_layer::{Layer, layer};
pub(crate) use trusted_hosts::TrustedHosts;
pub use uploaded_file::{PendingStore, UploadedFile, UploadedFileValue};
pub(crate) use uploaded_file::{UPLOAD_NEWTYPE, with_decoding_file};

pub use crate::contracts::http::Middleware as BorrowedMiddleware;
pub use crate::foundation::configuration::{Middleware as MiddlewareConfig, MiddlewareGroup};
pub use crate::routing::IntoMiddleware;
#[doc(hidden)]
pub use crate::routing::RouteDependency as __MiddlewareDependency;
pub use crate::validation::Query;

#[doc(hidden)]
pub trait __MiddlewareResult {
    fn into_result(self) -> Result<Response, HttpError>;
}

impl __MiddlewareResult for Response {
    fn into_result(self) -> Result<Response, HttpError> {
        Ok(self)
    }
}

#[doc(hidden)]
pub fn __extract<T>(request: &mut Request) -> HttpFuture<'_, Result<T, Box<Response>>>
where
    T: axum::extract::FromRequestParts<()>,
{
    Box::pin(async move {
        axum_path::install(request.extensions_mut())
            .await
            .map_err(|error| Box::new(error.bare_response()))?;
        let value = T::from_request_parts(request.parts_mut(), &())
            .await
            .map_err(|error| {
                Box::new(Response::from_http(
                    axum::response::IntoResponse::into_response(error),
                ))
            })?;
        crate::session::MiddlewareSession::capture(request)
            .map_err(|error| Box::new(error.bare_response()))?;
        Ok(value)
    })
}

#[doc(hidden)]
pub trait __OwnedMiddlewareResult {
    fn into_result(self) -> crate::Result<Response>;
}

impl __OwnedMiddlewareResult for Response {
    fn into_result(self) -> crate::Result<Response> {
        Ok(self)
    }
}

impl __OwnedMiddlewareResult for crate::Result<Response> {
    fn into_result(self) -> crate::Result<Response> {
        self
    }
}

impl __MiddlewareResult for crate::Result<Response> {
    fn into_result(self) -> Result<Response, HttpError> {
        self.map_err(HttpError::Application)
    }
}

impl __MiddlewareResult for Result<Response, HttpError> {
    fn into_result(self) -> Result<Response, HttpError> {
        self
    }
}

/// A request lifecycle step that can be awaited by a multithreaded runtime.
pub type HttpFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub(crate) use request::matches_pattern;
