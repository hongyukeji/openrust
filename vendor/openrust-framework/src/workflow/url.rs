use std::{fmt, time::SystemTime};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::{Resumed, Token};
use crate::{
    Result,
    contracts::routing::UrlGenerator as _,
    http::{FromRequest, HttpError, Method, Request, StatusCode},
    routing::{
        HandlerId, RouteHandler, RouteParameter, Router, RoutingError, SignatureMode, UrlError,
        UrlGenerator, UrlResult,
    },
    support::facades::Url,
    time::Moment,
};

const ROUTE: &str = "workflow.resume";
const TOKEN: &str = "workflow_token";
const VALUE: &str = "workflow_value";

/// 生成带签名的固定值恢复链接。
pub fn resume_url<T: Serialize>(token: impl Into<Token<T>>, value: T) -> Result<ResumeUrl> {
    ResumeUrl::new(token.into().into(), Some(serde_json::to_string(&value)?))
}

/// 生成接收 JSON 正文的带签名回调链接。
pub fn webhook_url(token: impl Into<String>) -> Result<ResumeUrl> {
    ResumeUrl::new(token.into(), None)
}

#[derive(Clone)]
#[must_use]
pub struct ResumeUrl {
    generator: UrlGenerator,
    token: String,
    value: Option<String>,
    expiration: Option<SystemTime>,
    target: Option<String>,
}

impl ResumeUrl {
    fn new(token: String, value: Option<String>) -> Result<Self> {
        let link = Self {
            generator: Url::generator()?,
            token,
            value,
            expiration: None,
            target: None,
        };
        link.url()?;
        Ok(link)
    }

    pub fn expires(mut self, expiration: impl Into<Moment>) -> Self {
        self.expiration = Some(expiration.into().time());
        self
    }

    /// 将签名链接指向接收类型化恢复值的应用处理器。
    pub fn respond<H, Arguments>(
        mut self,
        handler: H,
        parameters: impl crate::url::RouteParams,
    ) -> Result<Self>
    where
        H: RouteHandler<Arguments>,
        Arguments: TakesResume,
    {
        let target = crate::url::route_from(&self.generator, HandlerId::of(handler), parameters)?;
        let parsed = crate::routing::valid_http_url(&target)?;
        if parsed
            .query_pairs()
            .any(|(name, _)| name == TOKEN || name == VALUE)
        {
            return Err(UrlError::ReservedSignatureParameter.into());
        }
        self.target = Some(target);
        self.url()?;
        Ok(self)
    }

    fn url(&self) -> UrlResult<String> {
        let mut parameters = vec![RouteParameter::named(TOKEN, self.token.clone())];
        if let Some(value) = &self.value {
            parameters.push(RouteParameter::named(VALUE, value.clone()));
        }
        if let Some(target) = &self.target {
            self.generator
                .signed_absolute_url(target, &parameters, self.expiration)
        } else {
            self.generator.signed_route(
                ROUTE,
                &parameters,
                self.expiration,
                SignatureMode::Absolute,
            )
        }
    }
}

impl fmt::Display for ResumeUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.url().map_err(|_| fmt::Error)?)
    }
}

impl fmt::Debug for ResumeUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResumeUrl")
            .field("expiration", &self.expiration)
            .finish_non_exhaustive()
    }
}

impl Serialize for ResumeUrl {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[derive(Debug)]
#[non_exhaustive]
pub struct Resume<T> {
    pub value: T,
    pub outcome: Resumed,
}

#[doc(hidden)]
pub trait TakesResume {}

macro_rules! takes_resume {
    ($($arg:ident),*) => {
        impl<$($arg,)* V> TakesResume for ($($arg,)* Resume<V>,) {}
    };
}

takes_resume!();
takes_resume!(A);
takes_resume!(A, B);
takes_resume!(A, B, C);
takes_resume!(A, B, C, D);
takes_resume!(A, B, C, D, E);
takes_resume!(A, B, C, D, E, F);
takes_resume!(A, B, C, D, E, F, G);
takes_resume!(A, B, C, D, E, F, G, H);
takes_resume!(A, B, C, D, E, F, G, H, I);
takes_resume!(A, B, C, D, E, F, G, H, I, J);
takes_resume!(A, B, C, D, E, F, G, H, I, J, K);
takes_resume!(A, B, C, D, E, F, G, H, I, J, K, L);
takes_resume!(A, B, C, D, E, F, G, H, I, J, K, L, M);
takes_resume!(A, B, C, D, E, F, G, H, I, J, K, L, M, N);
takes_resume!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O);

impl<T: DeserializeOwned + Send + 'static> FromRequest for Resume<T> {
    async fn from_request(request: &mut Request) -> std::result::Result<Self, HttpError> {
        if request.method() != Method::GET && request.method() != Method::POST {
            return Err(HttpError::MethodNotAllowed {
                allowed: vec![Method::GET, Method::POST],
            });
        }
        if !request.try_has_valid_signature(true)? {
            return Err(HttpError::InvalidSignature);
        }
        let query: Vec<(String, String)> =
            serde_urlencoded::from_str(request.uri().query().unwrap_or_default())
                .map_err(|_| HttpError::InvalidRequest)?;
        if query.iter().any(|(key, value)| {
            key == "expires"
                && value
                    .parse::<u64>()
                    .ok()
                    .is_none_or(|timestamp| timestamp == 0)
        }) {
            return Err(HttpError::InvalidSignature);
        }
        let token = query
            .iter()
            .find(|(key, _)| key == TOKEN)
            .map(|(_, value)| value)
            .ok_or(HttpError::InvalidRequest)?;
        let value = match query.iter().find(|(key, _)| key == VALUE) {
            Some((_, value)) => {
                serde_json::from_str::<Value>(value).map_err(|_| HttpError::InvalidRequest)?
            }
            None => {
                let body = request.to_http_request().await?;
                if body.body().is_empty() {
                    Value::Null
                } else {
                    serde_json::from_slice(body.body()).map_err(|_| HttpError::InvalidRequest)?
                }
            }
        };
        let typed = T::deserialize(&value).map_err(|_| HttpError::InvalidRequest)?;
        let outcome = super::resume(token.as_str(), value)
            .await
            .map_err(HttpError::from)?;
        Ok(Self {
            value: typed,
            outcome,
        })
    }
}

async fn accept(resume: Resume<Value>) -> StatusCode {
    match resume.outcome {
        Resumed::NotFound => StatusCode::NOT_FOUND,
        Resumed::Delivered | Resumed::Pending => StatusCode::ACCEPTED,
    }
}

pub(crate) fn register_routes(router: &mut Router) -> std::result::Result<(), RoutingError> {
    router
        .on(&[Method::GET, Method::POST], "/_workflow/resume", accept)?
        .name(ROUTE);
    Ok(())
}
