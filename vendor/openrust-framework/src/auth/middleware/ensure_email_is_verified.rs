use crate::{
    auth::{
        Auth, AuthError,
        pages::{__PageKind, AuthPages, remember_and_redirect},
    },
    contracts::http::Middleware,
    http::{HttpError, HttpFuture, Next, Request, Response, StatusCode},
    support::facades::Url,
};

/// Requires verified email for users that declare the verification capability.
#[derive(Default)]
pub struct EnsureEmailIsVerified {
    route: Option<String>,
}

impl EnsureEmailIsVerified {
    pub fn redirect_to(route: impl Into<String>) -> Self {
        Self {
            route: Some(route.into()),
        }
    }
}

impl Middleware for EnsureEmailIsVerified {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: Next<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let user = Auth::user(request).await?;
            if user.as_ref().is_some_and(|user| {
                user.as_email_verification()
                    .is_none_or(|user| user.has_verified_email())
            }) {
                return Ok(next.run(request).await);
            }
            let page = if self.route.is_none() {
                AuthPages::marked(__PageKind::VerificationNotice)
            } else {
                None
            };
            if page.is_some() && user.is_none() {
                return Err(HttpError::Unauthenticated);
            }
            if request.expects_json() {
                return Err(HttpError::AuthorizationDenied(
                    "Your email address is not verified.".into(),
                ));
            }
            if let Some(handler) = page {
                return remember_and_redirect(Url::for_request(request)?, handler, request);
            }
            let url = Url::route(
                self.route.as_deref().unwrap_or("verification.notice"),
                &[],
                true,
            )?;
            let location = url
                .parse::<::http::HeaderValue>()
                .map_err(AuthError::backend)?;
            Ok(Response::empty(StatusCode::FOUND).header(::http::header::LOCATION, location))
        })
    }
}
