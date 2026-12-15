use crate::{
    auth::{
        Auth, AuthError, native_email_verification,
        pages::{__PageKind, AuthPages, remember_and_redirect},
    },
    contracts::http::Middleware,
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response, StatusCode},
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
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(require_verified(request, next, self.route.as_deref(), true))
    }
}

/// 使用已标记的提示页要求当前用户完成邮箱验证。
#[derive(Debug, Clone, Copy, Default)]
pub struct RequireVerifiedEmail;

impl Middleware for RequireVerifiedEmail {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(require_verified(request, next, None, false))
    }
}

async fn require_verified<'a>(
    request: &'a mut Request,
    next: BorrowedNext<'a>,
    route: Option<&str>,
    named_fallback: bool,
) -> Result<Response, HttpError> {
    let user = Auth::user(request).await?;
    if user
        .as_deref()
        .is_some_and(native_email_verification::verified)
    {
        return Ok(next.run(request).await);
    }
    let page = if route.is_none() {
        AuthPages::marked(__PageKind::VerificationNotice)
    } else {
        None
    };
    if user.is_none() && (!named_fallback || page.is_some()) {
        return Err(HttpError::Unauthenticated);
    }
    if request.expects_json() || (!named_fallback && page.is_none()) {
        return Err(HttpError::AuthorizationDenied(
            "Your email address is not verified.".into(),
        ));
    }
    if let Some(handler) = page {
        return remember_and_redirect(Url::for_request(request)?, handler, request);
    }
    let url = Url::route(route.unwrap_or("verification.notice"), &[], true)?;
    let location = url
        .parse::<::http::HeaderValue>()
        .map_err(AuthError::backend)?;
    Ok(Response::empty(StatusCode::FOUND).header(::http::header::LOCATION, location))
}
