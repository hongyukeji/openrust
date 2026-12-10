use std::{fmt::Write as _, sync::Arc};

use ::http::{HeaderValue, header::CONTENT_TYPE};

use crate::{
    contracts::debug::Exception,
    http::{ApiResult, Body, HttpError, Request, Response, StatusCode},
    view::Factory,
};

use super::diagnostics::Diagnostics;

#[derive(Clone)]
pub(super) struct ViewFailure {
    pub(super) error: crate::contracts::debug::SharedException,
}

pub(super) fn default_response(
    request: &Request,
    exception: &Exception<'_>,
    error: Option<&HttpError>,
    json: bool,
    debug: impl FnOnce() -> bool,
) -> Response {
    let status = match error {
        None | Some(HttpError::Internal { .. }) => {
            crate::errors::derived_status(exception).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
        }
        Some(error) => error.status(),
    };
    let public = match error {
        Some(HttpError::Application(error)) if error.is_abort() || status.is_client_error() => {
            Some(error.public_message())
        }
        _ => None,
    };
    let explicit_abort = match error {
        Some(HttpError::Aborted { .. }) => true,
        Some(HttpError::Application(error)) => error.is_abort(),
        _ => false,
    };
    let message = match error {
        Some(HttpError::Application(_)) if public.is_some() => {
            public.as_deref().unwrap_or_default()
        }
        #[cfg(feature = "sanctum")]
        Some(HttpError::MissingAbility(_)) => crate::sanctum::MissingAbilityException::MESSAGE,
        #[cfg(feature = "sanctum")]
        Some(HttpError::MissingScope(_)) => crate::sanctum::MissingScopeException::MESSAGE,
        Some(HttpError::InvalidSignature) => "Invalid signature.",
        Some(HttpError::InvalidVerificationLink(_)) => {
            crate::auth::InvalidVerificationLink::MESSAGE
        }
        Some(HttpError::Unauthenticated) => "Unauthenticated.",
        Some(HttpError::OriginMismatch) => "Origin mismatch.",
        Some(HttpError::Throttled { .. }) => "Too Many Attempts.",
        Some(HttpError::TokenMismatch) => "CSRF token mismatch.",
        Some(HttpError::AuthorizationDenied(message)) if !message.is_empty() => message,
        Some(HttpError::AuthorizationDeniedWithStatus { message, .. }) if !message.is_empty() => {
            message
        }
        Some(HttpError::Aborted { message, .. }) if !message.is_empty() => message,
        Some(HttpError::Validation(exception)) => exception.message(),
        _ => status.canonical_reason().unwrap_or("HTTP Error"),
    };
    let debug = debug();
    let mut view_failure = None;
    let diagnostics = (status.is_server_error() && debug).then(|| Diagnostics::new(exception));
    let sources = diagnostics.as_ref().map(|_| debug_sources(exception));
    #[cfg(feature = "inertia")]
    if !json
        && (status.is_client_error() || status.is_server_error())
        && sources.is_none()
        && let Some(response) = crate::inertia::render_error_page(request, status, message)
    {
        return match error {
            Some(error) => error.with_response_headers(response),
            None => response,
        };
    }
    if json && (request.is_api_request() || request.wraps_json_errors()) {
        let message = json_message(explicit_abort, status, message, sources.as_deref());
        let code = match error {
            Some(HttpError::InvalidSignature) => "invalid_signature",
            _ if exception
                .downcast_ref::<crate::http::middleware::TokenMismatch>()
                .is_some() =>
            {
                "csrf_token_mismatch"
            }
            _ => crate::http::api_error_code(status),
        };
        let mut result = ApiResult::failure(code, message);
        if let Some(HttpError::Validation(exception)) = error {
            result =
                result.with_errors(exception.errors().messages().clone().into_iter().collect());
        }
        if let Some(sources) = sources {
            result = result.with_field("sources", serde_json::json!(sources));
        }
        for (key, value) in diagnostics.iter().flat_map(Diagnostics::fields) {
            result = result.with_field(key, value);
        }
        let response = Response::json(status, result).unwrap_or_else(|_| Response::empty(status));
        return match error {
            Some(error) => error.with_response_headers(response),
            None => response,
        };
    }
    let (content_type, body) = if json {
        let message = json_message(explicit_abort, status, message, sources.as_deref());
        let mut payload = serde_json::json!({"message": message});
        if let Some(HttpError::Validation(exception)) = error {
            payload["errors"] = serde_json::json!(exception.errors().messages());
        }
        if let Some(sources) = sources {
            payload["sources"] = serde_json::json!(sources);
        }
        for (key, value) in diagnostics.iter().flat_map(Diagnostics::fields) {
            payload[key] = value;
        }
        ("application/json", payload.to_string())
    } else {
        let page = if let Some(diagnostics) = diagnostics {
            let message = debug_message(message, sources.as_deref());
            Some(diagnostics.page(request, status, message))
        } else {
            match error_page(request, exception, status, message) {
                Ok(page) => page,
                Err(error) => {
                    view_failure = Some(ViewFailure {
                        error: crate::contracts::debug::SharedException::new(error),
                    });
                    None
                }
            }
        };
        (
            "text/html; charset=utf-8",
            page.unwrap_or_else(|| html(status, message, sources.as_deref())),
        )
    };
    let mut response = Response::new((status, Body::from(body)));
    if let Some(failure) = view_failure {
        response.parts_mut().extensions.insert(failure);
    }
    response
        .parts_mut()
        .headers
        .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    match error {
        Some(error) => error.with_response_headers(response),
        None => response,
    }
}

pub(super) fn panic_response(request: &Request, panic: &crate::Error, debug: bool) -> Response {
    let status = StatusCode::INTERNAL_SERVER_ERROR;
    crate::http::request_context::with_page_head(|head| head.status = Some(status));

    if debug || request.expects_json() || request.is_api_request() {
        let message = if debug {
            panic.to_string()
        } else {
            "Server Error".to_owned()
        };
        return Response::json(status, serde_json::json!({ "message": message }))
            .unwrap_or_else(|_| Response::empty(status));
    }

    Response::new((status, Body::from(html(status, "Server Error", None)))).header(
        CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    )
}

fn json_message<'a>(
    explicit_abort: bool,
    status: StatusCode,
    message: &'a str,
    sources: Option<&'a [String]>,
) -> &'a str {
    if let Some(sources) = sources {
        debug_message(message, Some(sources))
    } else if status.is_server_error() && !explicit_abort {
        "Server Error"
    } else {
        message
    }
}

fn debug_message<'a>(message: &'a str, sources: Option<&'a [String]>) -> &'a str {
    sources
        .and_then(|sources| sources.first())
        .map_or(message, String::as_str)
}

fn error_page(
    request: &Request,
    exception: &Exception<'_>,
    status: StatusCode,
    message: &str,
) -> crate::view::ViewResult<Option<String>> {
    let Some(views) = request.parts().extensions.get::<Arc<Factory>>() else {
        return Ok(None);
    };
    let exact = format!("errors.{}", status.as_u16());
    if let Some(html) = views.render_error(
        &exact,
        status.as_u16(),
        message,
        super::view_exception::value(exception),
    )? {
        return Ok(Some(html));
    }
    let family = if status.is_client_error() {
        "errors.4xx"
    } else if status.is_server_error() {
        "errors.5xx"
    } else {
        return Ok(None);
    };
    if let Some(html) = views.render_error(
        family,
        status.as_u16(),
        message,
        super::view_exception::value(exception),
    )? {
        return Ok(Some(html));
    }
    // 保留按状态发布的框架模板，作为应用精确页和状态族页之后的默认页面。
    if matches!(
        status,
        StatusCode::UNAUTHORIZED
            | StatusCode::PAYMENT_REQUIRED
            | StatusCode::FORBIDDEN
            | StatusCode::NOT_FOUND
            | StatusCode::TOO_MANY_REQUESTS
            | StatusCode::INTERNAL_SERVER_ERROR
            | StatusCode::SERVICE_UNAVAILABLE
    ) {
        return views.render_error(
            &format!("errors::{}", status.as_u16()),
            status.as_u16(),
            message,
            super::view_exception::value(exception),
        );
    }
    Ok(None)
}

fn debug_sources(exception: &Exception<'_>) -> Vec<String> {
    let original = exception.root_error();
    let mut sources = Vec::new();
    let mut current = match exception {
        Exception::Http(HttpError::Application(error)) => {
            sources.push(error.to_string().chars().take(2048).collect());
            error.cause().source()
        }
        Exception::Http(_) => original.source(),
        Exception::Error(_) | Exception::Mapped(_) | Exception::Typed(_, _) => Some(original),
    };
    while let Some(error) = current {
        if sources.len() == 16 {
            break;
        }
        sources.push(error.to_string().chars().take(2048).collect());
        current = error.source();
    }
    sources
}

pub(in crate::foundation) fn maintenance_page() -> String {
    html(StatusCode::SERVICE_UNAVAILABLE, "Service Unavailable", None)
}

fn html(status: StatusCode, message: &str, sources: Option<&[String]>) -> String {
    let title = format!("{} {}", status.as_u16(), escape_html(message));
    let mut html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{title}</title></head><body><h1>{title}</h1>"
    );
    if let Some(sources) = sources.filter(|sources| !sources.is_empty()) {
        html.push_str("<ol>");
        for source in sources {
            write!(html, "<li>{}</li>", escape_html(source)).expect("writing to String");
        }
        html.push_str("</ol>");
    }
    html.push_str("</body></html>");
    html
}

fn escape_html(text: &str) -> String {
    let mut html = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            '\'' => html.push_str("&#39;"),
            _ => html.push(character),
        }
    }
    html
}
