use std::error::Error;

use ::http::{
    HeaderName, HeaderValue,
    header::{CONTENT_TYPE, LOCATION},
};
use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use serde_json::{Map, Value};

use crate::{
    contracts::session::Session as _,
    cookie::Cookie,
    routing::{UrlError, UrlResult, valid_http_url},
    support::{Arr, Uri, data_forget},
};

use super::{Body, HeaderMap, HttpError, Request, Response, StatusCode};

const INERTIA_LOCATION: HeaderName = HeaderName::from_static("x-inertia-location");
const FRAGMENT_ENCODE: &AsciiSet = &CONTROLS.add(b' ').add(b'"').add(b'<').add(b'>').add(b'`');

#[derive(Clone, Copy)]
pub(super) struct RedirectMarker;

/// An HTTP redirect with fluent session flashing.
pub struct RedirectResponse(Response);

impl RedirectResponse {
    pub(crate) fn new(target: &str, status: StatusCode, headers: HeaderMap) -> UrlResult<Self> {
        if !matches!(status.as_u16(), 201 | 301 | 302 | 303 | 307 | 308) {
            return Err(UrlError::InvalidRedirect);
        }
        let location = redirect_location(target)?;
        let mut response = Response::new((status, redirect_body(target)))
            .with_headers(headers)
            .header(
                CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            )
            .header(LOCATION, location);
        response.parts_mut().extensions.insert(RedirectMarker);
        Ok(Self(response))
    }

    /// 让 Inertia 客户端以整页导航打开授权站点。
    pub fn for_external_navigation(mut self, request: &Request) -> Self {
        if request.headers().contains_key("x-inertia") {
            let parts = self.0.parts_mut();
            let location = parts.headers[LOCATION].clone();
            parts.headers.insert(INERTIA_LOCATION, location);
            parts.headers.remove(CONTENT_TYPE);
            parts.status = StatusCode::CONFLICT;
            self.0.set_content(bytes::Bytes::new());
        }
        self
    }

    /// Attaches an exception to the response.
    pub fn with_exception(self, error: impl Error + Send + Sync + 'static) -> Self {
        Self(self.0.with_exception(error))
    }

    pub fn exception(&self) -> Option<&(dyn Error + Send + Sync + 'static)> {
        self.0.exception()
    }

    pub fn throw_response(self) -> HttpError {
        self.0.throw_response()
    }

    /// Attaches a cookie while keeping the redirect available for further changes.
    pub fn cookie(self, cookie: &Cookie, request: &Request) -> Result<Self, HttpError> {
        self.with_cookie(cookie, request)
    }

    pub fn with_cookie(self, cookie: &Cookie, request: &Request) -> Result<Self, HttpError> {
        self.0.cookie(cookie, request).map(Self)
    }

    pub fn with_cookies<'a>(
        self,
        cookies: impl IntoIterator<Item = &'a Cookie>,
        request: &Request,
    ) -> Result<Self, HttpError> {
        self.0.with_cookies(cookies, request).map(Self)
    }

    pub fn without_cookie(
        self,
        name: &str,
        path: Option<&str>,
        domain: Option<&str>,
        request: &Request,
    ) -> Result<Self, HttpError> {
        self.0
            .without_cookies([name], path, domain, request)
            .map(Self)
    }

    pub fn without_cookies<'a>(
        self,
        names: impl IntoIterator<Item = &'a str>,
        path: Option<&str>,
        domain: Option<&str>,
        request: &Request,
    ) -> Result<Self, HttpError> {
        self.0
            .without_cookies(names, path, domain, request)
            .map(Self)
    }

    /// 替换 URL 片段并对其编码，保留路径和查询参数。
    pub fn with_fragment(self, fragment: &str) -> UrlResult<Self> {
        let fragment = fragment
            .split_once('#')
            .map_or(fragment, |(_, fragment)| fragment);
        self.with_encoded_fragment(fragment)
    }

    pub(super) fn with_encoded_fragment(self, fragment: &str) -> UrlResult<Self> {
        let current = self.target()?;
        let base = current.split_once('#').map_or(current, |(base, _)| base);
        if base.is_empty() {
            return Err(UrlError::InvalidRedirect);
        }
        if fragment.bytes().any(|byte| byte.is_ascii_control()) {
            return Err(UrlError::InvalidRedirect);
        }
        let fragment = utf8_percent_encode(fragment, FRAGMENT_ENCODE);
        let target = format!("{base}#{fragment}");
        self.with_target(&target)
    }

    /// Removes the target's fragment, including the separator.
    pub fn without_fragment(self) -> UrlResult<Self> {
        let target = self.target()?;
        let Some((base, _)) = target.split_once('#') else {
            return Ok(self);
        };
        let base = base.to_owned();
        self.with_target(&base)
    }

    /// Keeps the target when its origin matches the request, or uses the supplied fallback.
    pub fn enforce_same_origin(
        self,
        request: &Request,
        fallback: &str,
        validate_scheme: bool,
        validate_port: bool,
    ) -> Result<Self, HttpError> {
        let target = Uri::of(self.target()?).map_err(|_| UrlError::InvalidRedirect)?;
        let current =
            Uri::of(&request.scheme_and_http_host()?).map_err(|_| HttpError::InvalidRequest)?;
        if target.host() == current.host()
            && (!validate_scheme || target.scheme() == current.scheme())
            && (!validate_port || target.port() == current.port())
        {
            return Ok(self);
        }
        Ok(self.with_target(fallback)?)
    }

    fn target(&self) -> UrlResult<&str> {
        self.0
            .headers()
            .get(LOCATION)
            .and_then(|location| str::from_utf8(location.as_bytes()).ok())
            .ok_or(UrlError::InvalidRedirect)
    }

    fn with_target(mut self, target: &str) -> UrlResult<Self> {
        let location = redirect_location(target)?;
        let parts = self.0.parts_mut();
        if parts.status == StatusCode::CONFLICT {
            parts.headers.insert(INERTIA_LOCATION, location.clone());
        } else {
            self.0.body = redirect_body(target);
        }
        self.0.parts_mut().headers.insert(LOCATION, location);
        Ok(self)
    }

    /// Flashes a value to the next request's session.
    pub fn with(self, request: &mut Request, key: &str, value: Value) -> UrlResult<Self> {
        request
            .session_mut()
            .and_then(|session| session.flash(key, value))
            .map_err(UrlError::Session)?;
        Ok(self)
    }

    /// Flashes supplied input, or reads the current request's input when omitted.
    pub async fn with_input(
        self,
        request: &mut Request,
        input: Option<Value>,
    ) -> Result<Self, HttpError> {
        let input = match input {
            Some(input) => input,
            None => request_input(request).await?,
        };
        Ok(self.flash_input(request, input)?)
    }

    /// Flashes only the selected input paths.
    pub async fn only_input(self, request: &mut Request, keys: &[&str]) -> Result<Self, HttpError> {
        let input = request_input(request).await?;
        let mut selected = Value::Object(Map::new());
        for key in keys {
            if let Some(value) = Arr::get(&input, key) {
                Arr::set(&mut selected, key, value.clone())
                    .map_err(|_| HttpError::InvalidRequest)?;
            }
        }
        Ok(self.flash_input(request, selected)?)
    }

    /// Flashes input after removing the specified paths.
    pub async fn except_input(
        self,
        request: &mut Request,
        keys: &[&str],
    ) -> Result<Self, HttpError> {
        let mut input = request_input(request).await?;
        for key in keys {
            if let Some(fields) = input.as_object_mut() {
                fields.remove(*key);
            }
            data_forget(&mut input, key).map_err(|_| HttpError::InvalidRequest)?;
        }
        Ok(self.flash_input(request, input)?)
    }

    /// Flashes an error bag without replacing other named bags.
    pub fn with_errors<'a>(
        self,
        request: &mut Request,
        errors: impl Into<crate::support::MessageSource<'a>>,
        bag: &str,
    ) -> UrlResult<Self> {
        let errors = errors.into();
        request
            .session_mut()
            .and_then(|session| session.flash_errors(bag, errors.as_ref()))
            .map_err(UrlError::Session)?;
        Ok(self)
    }

    fn flash_input(self, request: &mut Request, mut input: Value) -> UrlResult<Self> {
        request.sanitize_old_input(&mut input);
        request
            .session_mut()
            .and_then(|session| session.flash_input(input))
            .map_err(UrlError::Session)?;
        Ok(self)
    }
}

impl Request {
    pub(crate) fn old_input_snapshot(&self) -> serde_json::Map<String, Value> {
        let Some(mut input @ Value::Object(_)) = self.input_snapshot() else {
            return Default::default();
        };
        self.sanitize_old_input(&mut input);
        match input {
            Value::Object(fields) => fields,
            _ => Default::default(),
        }
    }

    fn sanitize_old_input(&self, input: &mut Value) {
        use crate::contracts::container::Container as _;
        let exclusions = self
            .exceptions
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .and_then(|owner| {
                owner
                    .make::<dyn crate::contracts::debug::ExceptionHandler>()
                    .ok()
            })
            .map(|handler| handler.flash_exclusions())
            .unwrap_or_default();
        crate::foundation::exceptions::sanitize_input(self, input, &exclusions);
    }
}

impl From<RedirectResponse> for Response {
    fn from(redirect: RedirectResponse) -> Self {
        redirect.0
    }
}

fn redirect_location(target: &str) -> UrlResult<HeaderValue> {
    if target.is_empty()
        || target.contains('\\')
        || target.bytes().any(|byte| byte.is_ascii_control())
        || target.starts_with("//")
        || (target
            .split(['/', '?', '#'])
            .next()
            .is_some_and(|segment| segment.contains(':'))
            && valid_http_url(target).is_err())
    {
        return Err(UrlError::InvalidRedirect);
    }
    HeaderValue::from_str(target).map_err(|_| UrlError::InvalidRedirect)
}

fn redirect_body(target: &str) -> Body {
    let escaped = target
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&#39;");
    Body::from(format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="refresh" content="0;url={escaped}"><title>Redirecting</title></head><body><a href="{escaped}">Redirecting</a></body></html>"#
    ))
}

async fn request_input(request: &mut Request) -> Result<Value, HttpError> {
    Ok(request.input(None).await?.unwrap_or_default())
}
