use http::{HeaderName, HeaderValue};
use serde::Serialize;
use serde_json::Value;

use crate::{
    contracts::support::Responsable,
    log::{Level, Log},
    routing::{RedirectOptions, RouteHandler, UrlError, UrlResult, redirect_response},
    url::{self, RouteParams},
    validation::InvalidInput,
};

use super::{HeaderMap, HttpError, Request, Response, StatusCode};

/// 在返回响应时构建重定向，并将待写数据闪存到当前会话。
#[derive(Debug)]
#[must_use = "返回重定向才会发送响应"]
pub struct Redirect {
    target: UrlResult<String>,
    options: RedirectOptions,
    fragment: Option<String>,
    flash: Vec<Flash>,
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
        Self {
            target,
            options: RedirectOptions::default(),
            fragment: None,
            flash: Vec::new(),
        }
    }

    pub fn route<H, Arguments>(handler: H, parameters: impl RouteParams) -> Self
    where
        H: RouteHandler<Arguments>,
    {
        Self::to_built(url::route(handler, parameters))
    }

    pub fn status(mut self, status: StatusCode) -> Self {
        self.options.status = status;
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

    pub fn with(mut self, key: impl Into<String>, value: impl Serialize) -> Self {
        self.flash
            .push(Flash::Value(key.into(), serde_json::to_value(value)));
        self
    }

    /// 在重定向时把业务错误写入当前表单的会话错误袋。
    pub fn with_errors(mut self, errors: InvalidInput) -> Self {
        self.flash.push(Flash::Errors(errors));
        self
    }

    pub fn with_query(mut self, query: impl Serialize) -> Self {
        if let Ok(target) = &mut self.target {
            match serde_urlencoded::to_string(query) {
                Ok(query) if query.is_empty() => {}
                Ok(query) => {
                    let suffix = target.split_off(target.find('#').unwrap_or(target.len()));
                    target.push(if target.contains('?') { '&' } else { '?' });
                    target.push_str(&query);
                    target.push_str(&suffix);
                }
                Err(_) => self.target = Err(UrlError::InvalidParameter),
            }
        }
        self
    }

    pub fn with_fragment(mut self, fragment: impl Into<String>) -> Self {
        self.fragment = Some(fragment.into());
        self
    }
}

impl Responsable for Redirect {
    async fn to_response(self, request: &mut Request) -> Result<Response, HttpError> {
        let mut response = redirect_response(&self.target?, self.options)?;
        if let Some(fragment) = self.fragment {
            response = response.with_fragment(&fragment)?;
        }

        if !self.flash.is_empty() && !request.has_session() {
            let _ = Log::log(Level::Warning, "重定向闪存需要会话", &Default::default());
        } else {
            for flash in self.flash {
                match flash {
                    Flash::Value(key, Ok(value)) => {
                        response = response.with(request, &key, value)?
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
                        let form = errors.form_for_request(request).await;
                        response = response.with_errors(request, &errors, &form)?;
                    }
                }
            }
        }

        Ok(response.into())
    }
}

/// 重定向到已登记的处理器，参数与 route! 一致。
#[macro_export]
macro_rules! redirect {
    ($($arguments:tt)*) => {
        $crate::http::Redirect::to_built($crate::route!($($arguments)*))
    };
}
