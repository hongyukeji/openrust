use crate::{
    auth::{
        Auth, AuthError, AuthResult,
        guard::{AuthenticateVia, RequestGuard},
    },
    contracts::{auth::Factory as _, http::Middleware},
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response, StatusCode},
};

/// Requires authentication through one of the selected guards.
#[derive(Default)]
pub struct Authenticate {
    guards: Vec<String>,
    login: Option<::http::HeaderValue>,
}

impl Authenticate {
    /// 从容器解析路由专用的请求守卫。
    #[must_use]
    pub fn via<G: RequestGuard>() -> AuthenticateVia<G> {
        AuthenticateVia::new()
    }

    pub fn new(guards: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            guards: guards.into_iter().map(Into::into).collect(),
            login: None,
        }
    }

    pub fn redirect_to(mut self, path: &str) -> AuthResult<Self> {
        self.login = Some(redirect_target(path)?);
        Ok(self)
    }
}

impl Middleware for Authenticate {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if authenticate(request, &self.guards).await? {
                return Ok(next.run(request).await);
            }
            if !request.expects_json()
                && let Some(path) = &self.login
            {
                return Ok(redirect(path.clone()));
            }
            Err(HttpError::Unauthenticated)
        })
    }
}

pub(super) async fn authenticate(request: &mut Request, names: &[String]) -> AuthResult<bool> {
    let manager = Auth::manager()?;
    if names.is_empty() {
        if manager.test_user_for_guard(request, None)?.is_some() {
            return Ok(true);
        }
        return manager.guard(request, None)?.check().await;
    }
    for name in names {
        if manager.test_user_for_guard(request, Some(name))?.is_some()
            || manager.guard(request, Some(name))?.check().await?
        {
            manager.should_use(request, name)?;
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn redirect_target(path: &str) -> AuthResult<::http::HeaderValue> {
    if !path.starts_with('/')
        || path.starts_with("//")
        || path.contains('\\')
        || path.bytes().any(|byte| byte.is_ascii_control())
    {
        return Err(AuthError::Configuration("authentication redirect"));
    }
    path.parse().map_err(AuthError::backend)
}

pub(super) fn redirect(path: ::http::HeaderValue) -> Response {
    Response::empty(StatusCode::FOUND).header(::http::header::LOCATION, path)
}
