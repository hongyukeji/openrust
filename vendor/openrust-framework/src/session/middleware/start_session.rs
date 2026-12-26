use crate::{
    contracts::{
        container::Container as _, http::Middleware, routing::UrlGenerator as _, session::Session,
    },
    http::{BorrowedNext, HttpError, HttpFuture, Method, Request, Response, ResponseFlash},
    session::{
        BranchSessions, SessionError, SessionManager, SessionSeed, session_manager::RequestSession,
    },
    support::facades::{Auth, Url, current_container},
};

/// 请求进入时加载会话，返回响应时持久化会话。
#[derive(Debug, Clone, Copy, Default)]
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
            let cookie = request.cookie_input(Some(manager.cookie_name()))?;
            let incoming = cookie.as_ref().and_then(serde_json::Value::as_str);
            let Some(mut session) = manager.build(request, incoming)? else {
                return Ok(next.run(request).await);
            };
            if let Some(branches) = BranchSessions::current() {
                let id = session.store.get_id();
                if manager.locks_request(request.session_block) {
                    branches
                        .acquire(id, manager.lock(request.session_block, id))
                        .await?;
                }
                // Cookie 驱动在当前分支内生成客户端载荷。
                if session.cookie_payload.is_none() {
                    session.store.stage_branch();
                }
                return handle_session(&manager, request, next, session).await;
            }
            let lock = manager
                .lock(request.session_block, session.store.get_id())
                .await?;
            let response = handle_session(&manager, request, next, session).await;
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
        resume,
        cookie_payload,
        database_user,
    }: RequestSession,
) -> Result<Response, HttpError> {
    session.start_request(resume).await?;
    if let Some(SessionSeed(values)) = request.extensions_mut().remove::<SessionSeed>() {
        for (key, value) in values {
            session.put(&key, value)?;
        }
    }
    request.attach_session(session);
    // 下游可能改写 URI 或请求头；仅记住用户进入当前路由时的地址。
    let precognitive = request.is_precognitive();
    let navigation = if request.matched_route
        && request.method() == Method::GET
        && !request.ajax()
        && !request.prefetch()
        && !precognitive
        && let Some(path) = request.effective_uri().path_and_query()
        && path.as_str().starts_with('/')
        && !path.as_str().starts_with("//")
    {
        Some((
            Url::for_request(request)?.full()?,
            request.route_name.clone(),
        ))
    } else {
        None
    };
    let mut response = next.run(request).await;
    // 路由中间件也可能在会话启动后才确认预验证请求。
    let precognitive = precognitive || request.is_precognitive();
    // Login and logout can change the identity. The guard still needs the active store.
    if !precognitive
        && let Some(database_user) = database_user
        && let Some(user) = Auth::manager()?.database_session_user(request).await?
    {
        let _ = database_user.set(user);
    }
    let mut session = request.take_session().ok_or(SessionError::Configuration)?;
    if let Some((url, route)) = navigation
        && !precognitive
    {
        session.set_previous_url(&url)?;
        session.set_previous_route(route.as_deref())?;
    }
    if let Some(ResponseFlash(values)) = response.parts_mut().extensions.remove::<ResponseFlash>()
        && !precognitive
    {
        for (key, value) in values {
            session.flash(&key, value)?;
        }
    }
    #[cfg(feature = "sanctum")]
    let stateful_frontend = crate::sanctum::StatefulFrontend::is_active(request);
    #[cfg(not(feature = "sanctum"))]
    let stateful_frontend = false;
    if !precognitive {
        session.save().await?;
        // 回收可能写入主库，不能让它影响路由中的读写分离。
        manager.collect_garbage(&mut session).await;
    }
    if !precognitive || cookie_payload.is_none() {
        let payload = cookie_payload
            .as_ref()
            .map(|value| value.lock().map_err(|_| SessionError::Storage))
            .transpose()?;
        let payload = payload.as_ref().map(|v| v.as_str());
        let limit = super::super::cookie_session_handler::COOKIE_LIMIT;
        if let Some(value) = payload.filter(|value| value.len() > limit) {
            crate::cookie::report_session_overflow("明文", value.len(), limit)?;
        } else {
            let cookie = manager.cookie(&session, payload, stateful_frontend)?;
            response.set_cookie(&cookie, request.is_secure())?;
        }
    }
    // 框架 请求在响应完成后仍可访问 Session，供终止回调及 HTTP 断言读取。
    request.attach_session(session);
    Ok(response)
}
