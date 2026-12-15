use crate::{
    auth::AuthResult,
    contracts::container::Container as _,
    contracts::http::Middleware,
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response},
    support::facades::current_container,
};

use super::authenticate::{authenticate, redirect, redirect_target};

/// Redirects users who are already authenticated.
#[derive(Default)]
pub struct RedirectIfAuthenticated {
    guards: Vec<String>,
    location: Option<::http::HeaderValue>,
}

impl RedirectIfAuthenticated {
    pub fn new(
        guards: impl IntoIterator<Item = impl Into<String>>,
        path: &str,
    ) -> AuthResult<Self> {
        Ok(Self {
            guards: guards.into_iter().map(Into::into).collect(),
            location: Some(redirect_target(path)?),
        })
    }
}

impl Middleware for RedirectIfAuthenticated {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if authenticate(request, &self.guards).await? {
                if let Some(location) = &self.location {
                    return Ok(redirect(location.clone()));
                }
                if let Some(response) = current_container()
                    .and_then(|owner| {
                        let pages = owner.make::<crate::auth::pages::AuthPages>().ok()?;
                        Some(pages.redirect_home(&owner, request))
                    })
                    .transpose()?
                    .flatten()
                {
                    return Ok(response);
                }
                return Ok(redirect(::http::HeaderValue::from_static("/")));
            }
            Ok(next.run(request).await)
        })
    }
}
