use http::{HeaderName, HeaderValue};
use serde::Serialize;
use serde_json::Value;

use crate::{
    contracts::{routing::UrlGenerator as _, support::Responsable},
    cookie::{Cookie, Removal},
    log::{Level, Log},
    routing::{RedirectOptions, Redirector, RouteHandler, UrlError, UrlResult, redirect_response},
    support::facades::Url,
    url::{self, RouteParams},
    validation::InvalidInput,
};

use super::{
    HeaderMap, HttpError, IntoStatusCode, InvalidResponseHeader, Request, Response, StatusCode,
    pending_header,
};

/// 在返回响应时构建重定向，并将待写数据闪存到当前会话。
#[derive(Debug)]
#[must_use = "返回重定向才会发送响应"]
pub struct Redirect {
    target: Target,
    options: RedirectOptions,
    query: String,
    fragment: Option<String>,
    flash: Vec<Flash>,
    cookies: Vec<Cookie>,
    header_error: Option<InvalidResponseHeader>,
}

#[derive(Debug)]
enum Target {
    Built(UrlResult<String>),
    Back,
    Intended(UrlResult<String>),
}

#[derive(Debug)]
enum Flash {
    Value(String, Result<Value, serde_json::Error>),
    Errors(InvalidInput),
}

impl Redirect {
    pub fn to(target: impl Into<String>) -> Self {
        Self::to_built(Ok(target.into()))
    }

    #[doc(hidden)]
    pub fn to_built(target: UrlResult<String>) -> Self {
        Self::new(Target::Built(target))
    }

    fn new(target: Target) -> Self {
        Self {
            target,
            options: RedirectOptions::default(),
            query: String::new(),
            fragment: None,
            flash: Vec::new(),
            cookies: Vec::new(),
            header_error: None,
        }
    }

    /// 从当前请求回到同源上一页，无记录时回到应用根路径。
    pub fn back() -> Self {
        Self::new(Target::Back)
    }

    /// 跳转到登录前记录的目标，只消费一次；没有目标时按处理器生成 URL。
    pub fn intended<H, Arguments>(fallback: H, parameters: impl RouteParams) -> Self
    where
        H: RouteHandler<Arguments>,
    {
        Self::new(Target::Intended(url::route(fallback, parameters)))
    }

    pub fn route<H, Arguments>(handler: H, parameters: impl RouteParams) -> Self
    where
        H: RouteHandler<Arguments>,
    {
        Self::to_built(url::route(handler, parameters))
    }

    #[track_caller]
    pub fn status(mut self, status: impl IntoStatusCode) -> Self {
        self.options.status = status.into_status_code();
        self
    }

    pub fn permanent(self) -> Self {
        self.status(StatusCode::MOVED_PERMANENTLY)
    }

    pub fn header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.options.headers.insert(name, value);
        self
    }

    pub fn headers(mut self, headers: HeaderMap) -> Self {
        self.options.headers.extend(headers);
        self
    }

    /// 设置响应头。同名值由后写入的值替换。
    pub fn with_header<K, V>(mut self, name: K, value: V) -> Self
    where
        K: TryInto<HeaderName>,
        V: TryInto<HeaderValue>,
    {
        if self.header_error.is_none() {
            match pending_header(name, value) {
                Ok((name, value)) => self = self.header(name, value),
                Err(error) => self.header_error = Some(error),
            }
        }
        self
    }

    /// 按给定顺序设置响应头。
    pub fn with_headers<K, V>(self, headers: impl IntoIterator<Item = (K, V)>) -> Self
    where
        K: TryInto<HeaderName>,
        V: TryInto<HeaderValue>,
    {
        headers.into_iter().fold(self, |redirect, (name, value)| {
            redirect.with_header(name, value)
        })
    }

    /// 附加 Cookie 并保留当前响应类型。
    pub fn with_cookie(mut self, cookie: impl Into<Cookie>) -> Self {
        self.cookies.push(cookie.into());
        self
    }

    /// 发送用于删除指定浏览器值的 Cookie。
    pub fn without_cookie(self, cookie: impl Into<Removal>) -> Self {
        self.with_cookie(Cookie::from(cookie.into()))
    }

    pub fn with(mut self, key: impl Into<String>, value: impl Serialize) -> Self {
        self.flash
            .push(Flash::Value(key.into(), serde_json::to_value(value)));
        self
    }

    /// 暂存已加载的请求输入，移除密码和应用配置的排除字段。
    pub fn with_input(self, request: &Request) -> Self {
        self.with("_old_input", request.old_input_snapshot())
    }

    /// 在重定向时把业务错误写入当前表单的会话错误袋。
    pub fn with_errors(mut self, errors: impl std::borrow::Borrow<InvalidInput>) -> Self {
        self.flash.push(Flash::Errors(errors.borrow().clone()));
        self
    }

    pub fn with_query(mut self, query: impl Serialize) -> Self {
        if !matches!(self.target, Target::Built(Err(_))) {
            match serde_urlencoded::to_string(query) {
                Ok(query) if query.is_empty() => {}
                Ok(query) => {
                    if !self.query.is_empty() {
                        self.query.push('&');
                    }
                    self.query.push_str(&query);
                }
                Err(_) => self.target = Target::Built(Err(UrlError::InvalidParameter)),
            }
        }
        self
    }

    pub fn with_fragment(mut self, fragment: impl AsRef<str>) -> Self {
        self.fragment = Some(fragment.as_ref().into());
        self
    }
}

impl Responsable for Redirect {
    async fn to_response(self, request: &mut Request) -> Result<Response, HttpError> {
        let mut target = match self.target {
            Target::Built(target) => target?,
            Target::Back => {
                let urls = Url::for_request(request)?;
                let root = format!("{}/", urls.to("/", &[], None)?.trim_end_matches('/'));
                urls.previous(Some(&root))?
            }
            Target::Intended(fallback) => {
                let target = if request.has_session() {
                    Redirector::pull_intended_url(request)?
                } else {
                    None
                };
                match target {
                    Some(target) => Url::for_request(request)?.to(&target, &[], None)?,
                    None => fallback?,
                }
            }
        };
        if !self.query.is_empty() {
            let fragment = target.split_off(target.find('#').unwrap_or(target.len()));
            target.push(if target.contains('?') { '&' } else { '?' });
            target.push_str(&self.query);
            target.push_str(&fragment);
        }
        if let Some(error) = self.header_error {
            return Err(error.into_http_error());
        }
        let mut response = redirect_response(&target, self.options)?;
        if let Some(fragment) = self.fragment {
            response =
                response.with_encoded_fragment(fragment.strip_prefix('#').unwrap_or(&fragment))?;
        }

        let mut response = Response::from(response);
        if !self.flash.is_empty() && !request.has_session() {
            let _ = Log::log(Level::Warning, "重定向闪存需要会话", &Default::default());
        } else {
            // 先解析隐式表单名，正文读取失败时不能留下部分闪存数据。
            let implicit_form = if self.flash.iter().any(|flash| {
                matches!(flash, Flash::Errors(errors) if errors.explicit_form().is_none())
            }) {
                InvalidInput::request_form(request).await?
            } else {
                String::new()
            };
            // 仅合并本次响应的表单，避免续存上一次请求的错误袋。
            let mut pending_errors = None;
            for flash in self.flash {
                match flash {
                    Flash::Value(key, Ok(value)) if key == "errors" => {
                        pending_errors = Some(value);
                    }
                    Flash::Value(key, Ok(value)) => {
                        response = response.with(key, value);
                    }
                    Flash::Value(_, Err(error)) => {
                        let _ = Log::log_exception(
                            Level::Error,
                            "无法序列化重定向闪存",
                            &error,
                            &Default::default(),
                        );
                    }
                    Flash::Errors(errors) => {
                        let form = errors.explicit_form().unwrap_or(&implicit_form);
                        let messages = serde_json::json!(errors.errors());
                        if let Some(Value::Object(forms)) = &mut pending_errors {
                            forms.insert(form.to_owned(), messages);
                        } else {
                            pending_errors = Some(serde_json::json!({ (form): messages }));
                        }
                    }
                }
            }
            if let Some(errors) = pending_errors {
                response = response.with("errors", errors);
            }
        }

        Ok(response.with_response_cookies(self.cookies))
    }
}

/// 重定向到已登记的处理器，参数与 route! 一致。
#[macro_export]
macro_rules! redirect {
    ($($arguments:tt)*) => {
        $crate::http::Redirect::to_built($crate::route!($($arguments)*))
    };
}
