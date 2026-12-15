use crate::{
    contracts::{
        container::Container as _, http::Middleware, routing::UrlGenerator as _, session::Session,
    },
    http::{HttpError, HttpFuture, Method, BorrowedNext, Request, Response, ResponseFlash},
    session::{SessionError, SessionManager, session_manager::RequestSession, store::valid_id},
    support::facades::{Auth, Url, current_container},
    testing::TestSessionSeed,
};

/// Loads the request session and persists it on the response path.
pub struct StartSession;

impl Middleware for StartSession {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let manager = current_container()
                .ok_or(SessionError::Configuration)?
                .get::<SessionManager>("session")?;
            if !manager.is_configured() || request.has_session() {
                return Ok(next.run(request).await);
            }
            if !request.cookie_is_protected(manager.cookie_name()) {
                return Err(SessionError::UnprotectedCookie.into());
            }
            let id = request.cookie_input(Some(manager.cookie_name()))?;
            let id = id
                .as_ref()
                .and_then(serde_json::Value::as_str)
                .filter(|id| valid_id(id));
            let Some(mut session) = manager.build(request, id)? else {
                return Ok(next.run(request).await);
            };
            if let Some(id) = id {
                session.store.set_id(Some(id))?;
            }
            let lock = manager
                .lock(request.session_block, session.store.get_id())
                .await?;
            let response = handle_session(&manager, request, next, session, id.is_some()).await;
            if let Some(lock) = lock {
                let release = lock.release().await;
                if response.is_ok() {
                    release?;
                }
            }
            response
        })
    }
}

async fn handle_session(
    manager: &SessionManager,
    request: &mut Request,
    next: BorrowedNext<'_>,
    RequestSession {
        store: mut session,
        database_user,
    }: RequestSession,
    resume: bool,
) -> Result<Response, HttpError> {
    session.start_request(resume).await?;
    if let Some(TestSessionSeed(values)) = request.extensions_mut().remove::<TestSessionSeed>() {
        for (key, value) in values {
            session.put(&key, value)?;
        }
    }
    request.attach_session(session);
    let mut response = next.run(request).await;
    // Login and logout can change the identity. The guard still needs the active store.
    if !request.is_precognitive()
        && let Some(database_user) = database_user
        && let Some(user) = Auth::manager()?.database_session_user(request).await?
    {
        let _ = database_user.set(user);
    }
    let mut session = request.take_session().ok_or(SessionError::Configuration)?;
    if let Some(ResponseFlash(values)) = response.parts_mut().extensions.remove::<ResponseFlash>()
        && !request.is_precognitive()
    {
        for (key, value) in values {
            session.flash(&key, value)?;
        }
    }
    if request.matched_route
        && request.method() == Method::GET
        && !request.ajax()
        && !request.prefetch()
        && !request.is_precognitive()
        && let Some(path) = request.effective_uri().path_and_query()
        && path.as_str().starts_with('/')
        && !path.as_str().starts_with("//")
    {
        session.set_previous_url(&Url::for_request(request)?.full()?)?;
        session.set_previous_route(request.route_name.as_deref())?;
    }
    #[cfg(feature = "sanctum")]
    let stateful_frontend = crate::sanctum::StatefulFrontend::is_active(request);
    #[cfg(not(feature = "sanctum"))]
    let stateful_frontend = false;
    let cookie = manager.cookie(&session, stateful_frontend)?;
    response.set_cookie(&cookie, request.is_secure())?;
    if !request.is_precognitive() {
        session.save().await?;
        // 回收可能写入主库，不能让它影响路由中的读写分离。
        manager.collect_garbage(&mut session).await;
    }
    // 框架 请求在响应完成后仍可访问 Session，供终止回调及 HTTP 断言读取。
    request.attach_session(session);
    Ok(response)
}
