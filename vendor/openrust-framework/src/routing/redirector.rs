use std::time::SystemTime;

use crate::{
    contracts::{routing::UrlGenerator as _, session::Session as _},
    http::{HeaderMap, RedirectResponse, Request, Response, StatusCode},
};

use super::{
    RouteParameter, SignatureMode, UrlError, UrlGenerator, UrlResult,
    redirect_target::RedirectTarget, route::Route,
};

/// Creates HTTP redirects through the application's URL generator.
pub struct Redirector {
    urls: UrlGenerator,
}

/// Response settings for a redirect.
#[derive(Debug)]
pub struct RedirectOptions {
    pub status: StatusCode,
    pub headers: HeaderMap,
}

impl Default for RedirectOptions {
    fn default() -> Self {
        Self {
            status: StatusCode::FOUND,
            headers: HeaderMap::new(),
        }
    }
}

impl Redirector {
    pub fn new(urls: UrlGenerator) -> Self {
        Self { urls }
    }

    pub fn to(&self, path: &str, options: RedirectOptions) -> UrlResult<RedirectResponse> {
        redirect_response(&self.urls.to(path, &[], None)?, options)
    }

    pub fn secure(&self, path: &str, options: RedirectOptions) -> UrlResult<RedirectResponse> {
        redirect_response(&self.urls.to(path, &[], Some(true))?, options)
    }

    pub fn route(
        &self,
        name: &str,
        parameters: &[RouteParameter],
        options: RedirectOptions,
    ) -> UrlResult<RedirectResponse> {
        redirect_response(&self.urls.route(name, parameters, true)?, options)
    }

    pub fn action(
        &self,
        action: &str,
        parameters: &[RouteParameter],
        options: RedirectOptions,
    ) -> UrlResult<RedirectResponse> {
        redirect_response(&self.urls.action(action, parameters, true)?, options)
    }

    pub fn signed_route(
        &self,
        name: &str,
        parameters: &[RouteParameter],
        expiration: Option<SystemTime>,
        options: RedirectOptions,
    ) -> UrlResult<RedirectResponse> {
        let target =
            self.urls
                .signed_route(name, parameters, expiration, SignatureMode::Absolute)?;
        redirect_response(&target, options)
    }

    pub fn temporary_signed_route(
        &self,
        name: &str,
        expiration: SystemTime,
        parameters: &[RouteParameter],
        options: RedirectOptions,
    ) -> UrlResult<RedirectResponse> {
        self.signed_route(name, parameters, Some(expiration), options)
    }

    pub fn refresh(&self, options: RedirectOptions) -> UrlResult<RedirectResponse> {
        redirect_response(&self.urls.current()?, options)
    }

    pub fn away(&self, target: &str, options: RedirectOptions) -> UrlResult<RedirectResponse> {
        redirect_response(target, options)
    }

    pub fn back(
        &self,
        request: &Request,
        fallback: Option<&str>,
        options: RedirectOptions,
    ) -> UrlResult<RedirectResponse> {
        let target = self.urls.for_request(request).previous(fallback)?;
        redirect_response(&target, options)
    }

    pub fn guest(
        &self,
        request: &mut Request,
        path: &str,
        options: RedirectOptions,
    ) -> UrlResult<RedirectResponse> {
        let urls = self.urls.for_request(request);
        let response = Self::new(urls.clone()).to(path, options)?;
        let target = if request.matched_route
            && request.method() == crate::http::Method::GET
            && !request.expects_json()
        {
            urls.full()?
        } else {
            urls.previous(None)?
        };
        self.set_intended_url(request, &target)?;
        Ok(response)
    }

    pub fn intended(
        &self,
        request: &mut Request,
        fallback: &str,
        options: RedirectOptions,
    ) -> UrlResult<RedirectResponse> {
        let urls = self.urls.for_request(request);
        let target = Self::pull_intended_url(request)?;
        Self::new(urls).to(target.as_deref().unwrap_or(fallback), options)
    }

    pub(crate) fn pull_intended_url(request: &mut Request) -> UrlResult<Option<String>> {
        Ok(request
            .session_mut()
            .map_err(UrlError::Session)?
            .pull("url.intended")
            .and_then(|value| value.as_str().map(str::to_owned)))
    }

    pub fn get_intended_url<'a>(&self, request: &'a Request) -> UrlResult<Option<&'a str>> {
        Ok(request
            .session()
            .map_err(UrlError::Session)?
            .get("url.intended")
            .and_then(serde_json::Value::as_str))
    }

    pub fn set_intended_url(&self, request: &mut Request, target: &str) -> UrlResult<()> {
        request
            .session_mut()
            .map_err(UrlError::Session)?
            .put("url.intended", target.into())
            .map_err(UrlError::Session)
    }
}

pub(crate) fn redirect_response(
    target: &str,
    options: RedirectOptions,
) -> UrlResult<RedirectResponse> {
    RedirectResponse::new(target, options.status, options.headers)
}

pub(super) struct RedirectRoute {
    target: RedirectTarget,
    status: StatusCode,
}

impl RedirectRoute {
    pub(super) fn new(target: RedirectTarget, status: StatusCode) -> Self {
        Self { target, status }
    }

    pub(super) fn check_target(&self, route: &Route) -> Result<(), String> {
        self.target.check(route)
    }

    fn response(&self, request: &Request) -> UrlResult<RedirectResponse> {
        let target = self.target.fill(request)?;
        redirect_response(
            &target,
            RedirectOptions {
                status: self.status,
                ..Default::default()
            },
        )
    }
}

impl crate::contracts::routing::Handler for RedirectRoute {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> crate::http::HttpFuture<'a, Result<Response, crate::http::HttpError>> {
        Box::pin(async move { Ok(self.response(request)?.into()) })
    }
}
