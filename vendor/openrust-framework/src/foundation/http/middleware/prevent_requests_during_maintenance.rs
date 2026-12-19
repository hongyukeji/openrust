use std::{
    sync::{Arc, Weak},
    time::{SystemTime, UNIX_EPOCH},
};

use ::http::{
    HeaderMap, HeaderName, HeaderValue,
    header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, LOCATION, RETRY_AFTER},
};
use aws_lc_rs::hmac;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use subtle::ConstantTimeEq as _;

use crate::{
    contracts::{
        container::{BindingResolutionError, Container as _},
        foundation::MaintenanceMode,
        http::Middleware,
    },
    cookie::CookieOptions,
    foundation::maintenance::MaintenancePayload,
    http::{
        Body, BorrowedNext, HttpError, HttpFuture, Method, Request, Response, StatusCode, abort,
    },
    support::facades::{Cookie, Redirect},
};

const BYPASS_COOKIE: &str = "maintenance_bypass";
const BYPASS_MINUTES: i64 = 12 * 60;

#[derive(Clone)]
struct PendingBypass(crate::cookie::Cookie);

/// Enforces application maintenance state before route middleware runs.
pub struct PreventRequestsDuringMaintenance {
    mode: ModeResolver,
    except: Vec<String>,
}

impl PreventRequestsDuringMaintenance {
    /// 供已授权的维护入口在停站前签发通行 Cookie。调用方必须自行生成并保管每次维护的随机密钥。
    pub fn prepare_bypass(mut response: Response, secret: &str) -> Result<Response, HttpError> {
        response
            .parts_mut()
            .extensions
            .insert(PendingBypass(bypass_cookie(secret)?));
        Ok(response)
    }

    /// 在后续请求上按全局维护中间件读取的原始 Cookie 复核浏览器是否收到通行凭据。
    pub fn has_bypass(request: &Request, secret: &str) -> bool {
        valid_bypass(request, secret)
    }

    pub fn new(mode: Arc<dyn MaintenanceMode>, except: Vec<String>) -> Self {
        Self {
            mode: ModeResolver::Fixed(mode),
            except,
        }
    }
    pub(crate) fn for_application(
        container: Weak<crate::container::Container>,
        except: Vec<String>,
    ) -> Self {
        Self {
            mode: ModeResolver::Application(container),
            except,
        }
    }
}

enum ModeResolver {
    Fixed(Arc<dyn MaintenanceMode>),
    Application(Weak<crate::container::Container>),
}
impl ModeResolver {
    fn resolve(&self) -> Result<Arc<dyn MaintenanceMode>, BindingResolutionError> {
        match self {
            Self::Fixed(mode) => Ok(mode.clone()),
            Self::Application(container) => container
                .upgrade()
                .ok_or(BindingResolutionError::FacadeNotSet)?
                .make(),
        }
    }
}

impl Middleware for PreventRequestsDuringMaintenance {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if self
                .except
                .iter()
                .any(|path| request.matches_url_or_path(path))
            {
                return Ok(next.run(request).await);
            }
            let mode = self.mode.resolve().map_err(|source| HttpError::Internal {
                source: Box::new(source),
            })?;
            let data = match mode.data().await {
                Ok(Some(data)) => data,
                Ok(None) => {
                    let mut response = next.run(request).await;
                    // 与原生密钥路径相同，在 Web 加密层外写入，保证停站后可被全局中间件读取。
                    if response.status().is_success()
                        && let Some(PendingBypass(cookie)) =
                            response.parts_mut().extensions.remove()
                    {
                        response = response
                            .header(CACHE_CONTROL, HeaderValue::from_static("no-store, private"))
                            .cookie(&cookie, request)?;
                    }
                    return Ok(response);
                }
                Err(error) => {
                    if matches!(mode.active().await, Ok(false)) {
                        return Ok(next.run(request).await);
                    }
                    return Err(HttpError::Internal {
                        source: Box::new(error),
                    });
                }
            };
            let path = request.effective_uri().path().trim_matches('/');
            let path = if path.is_empty() { "/" } else { path };
            if let Some(secret) = data.get("secret").and_then(Value::as_str) {
                if bool::from(secret.as_bytes().ct_eq(path.as_bytes())) {
                    request
                        .extensions_mut()
                        .insert(super::super::access_log::RedactPath);
                    return bypass_response(request, secret);
                }
                if valid_bypass(request, secret) {
                    return Ok(next.run(request).await);
                }
            }

            let status = maintenance_status(&data);
            let headers = maintenance_headers(&data)?;
            if !request.expects_json() {
                if let Some(target) = data.get("redirect").and_then(Value::as_str) {
                    let target_path = target.trim_matches('/');
                    let target_path = if target_path.is_empty() {
                        "/"
                    } else {
                        target_path
                    };
                    if path != target_path {
                        return Redirect::to(target, Default::default())
                            .map(Into::into)
                            .map_err(Into::into);
                    }
                }
                if let Some(template) = data.get("template").and_then(Value::as_str) {
                    return Ok(Response::new((status, Body::from(template.to_owned())))
                        .header(
                            CONTENT_TYPE,
                            HeaderValue::from_static("text/html; charset=UTF-8"),
                        )
                        .with_headers(headers));
                }
            }

            Err(abort(status, "Service Unavailable", headers))
        })
    }
}

fn maintenance_status(data: &MaintenancePayload) -> StatusCode {
    data.get("status")
        .and_then(Value::as_u64)
        .and_then(|value| u16::try_from(value).ok())
        .and_then(|value| StatusCode::from_u16(value).ok())
        .unwrap_or(StatusCode::SERVICE_UNAVAILABLE)
}

pub(in crate::foundation::http) fn prerender(
    request: &mut Request,
    data: &MaintenancePayload,
    except: &[String],
) -> Option<Response> {
    let template = data.get("template")?.as_str()?;
    if let Some(secret) = data.get("secret").and_then(Value::as_str)
        && bool::from(
            secret
                .as_bytes()
                .ct_eq(request.effective_uri().path().trim_matches('/').as_bytes()),
        )
    {
        request
            .extensions_mut()
            .insert(super::super::access_log::RedactPath);
    }
    if request.expects_json()
        || except
            .iter()
            .map(String::as_str)
            .chain(
                data.get("except")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str),
            )
            .any(|path| request.matches_url_or_path(path))
    {
        return None;
    }
    let uri = request.effective_uri();
    let target = uri
        .path_and_query()
        .map_or(uri.path(), ::http::uri::PathAndQuery::as_str);
    if let Some(secret) = data.get("secret").and_then(Value::as_str)
        && (target
            .strip_prefix('/')
            .is_some_and(|path| bool::from(secret.as_bytes().ct_eq(path.as_bytes())))
            || valid_bypass(request, secret))
    {
        return None;
    }
    if let Some(redirect) = data.get("redirect").and_then(Value::as_str)
        && redirect != target
    {
        if !redirect.starts_with('/') || redirect.starts_with("//") || redirect.contains('\\') {
            return None;
        }
        return Some(
            Response::empty(StatusCode::FOUND)
                .header(LOCATION, HeaderValue::from_str(redirect).ok()?),
        );
    }
    let head = request.method() == Method::HEAD;
    let body = if head {
        Body::empty()
    } else {
        Body::from(template.to_owned())
    };
    let mut response = Response::new((maintenance_status(data), body))
        .header(
            CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=UTF-8"),
        )
        .with_headers(maintenance_headers(data).ok()?);
    if head {
        response = response.header(CONTENT_LENGTH, HeaderValue::from(template.len()));
    }
    Some(response)
}

fn maintenance_headers(data: &MaintenancePayload) -> Result<HeaderMap, HttpError> {
    let mut headers = HeaderMap::new();
    for (key, header) in [
        ("retry", RETRY_AFTER),
        ("refresh", HeaderName::from_static("refresh")),
    ] {
        match data.get(key) {
            Some(Value::String(value)) => {
                headers.insert(header, HeaderValue::from_str(value)?);
            }
            Some(Value::Number(value)) => {
                headers.insert(header, HeaderValue::from_str(&value.to_string())?);
            }
            _ => {}
        }
    }
    Ok(headers)
}

#[derive(Serialize, Deserialize)]
struct Bypass {
    expires_at: u64,
    mac: String,
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn signature(secret: &str, expires_at: u64) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let mac = hmac::sign(&key, expires_at.to_string().as_bytes());
    let mut output = String::with_capacity(mac.as_ref().len() * 2);
    use std::fmt::Write as _;
    for byte in mac.as_ref() {
        write!(output, "{byte:02x}").expect("writing to a String succeeds");
    }
    output
}

fn valid_bypass(request: &Request, secret: &str) -> bool {
    request
        .original_cookies()
        .ok()
        .and_then(|cookies| cookies.get(BYPASS_COOKIE))
        .and_then(|value| STANDARD.decode(value.as_str()?).ok())
        .and_then(|bytes| serde_json::from_slice::<Bypass>(&bytes).ok())
        .is_some_and(|payload| {
            payload.expires_at >= unix_seconds()
                && bool::from(
                    signature(secret, payload.expires_at)
                        .as_bytes()
                        .ct_eq(payload.mac.as_bytes()),
                )
        })
}

fn bypass_cookie(secret: &str) -> Result<crate::cookie::Cookie, HttpError> {
    let expires_at = unix_seconds() + (BYPASS_MINUTES as u64) * 60;
    let payload = Bypass {
        expires_at,
        mac: signature(secret, expires_at),
    };
    let encoded = STANDARD.encode(serde_json::to_vec(&payload)?);
    Ok(Cookie::make(
        BYPASS_COOKIE,
        &encoded,
        BYPASS_MINUTES,
        &CookieOptions::default(),
    )?)
}

fn bypass_response(request: &mut Request, secret: &str) -> Result<Response, HttpError> {
    let cookie = bypass_cookie(secret)?;
    let response = if request.session().is_ok() {
        Redirect::intended(request, "/", Default::default())
    } else {
        Redirect::to("/", Default::default())
    }?;
    Response::from(response)
        .header(CACHE_CONTROL, HeaderValue::from_static("no-store, private"))
        .cookie(&cookie, request)
}
