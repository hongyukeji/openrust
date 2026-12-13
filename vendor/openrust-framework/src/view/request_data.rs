use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};

use crate::{
    auth::access::Argument,
    contracts::session::Session as _,
    http::Request,
    log::context::Context,
    support::facades::{Auth, Gate},
};

use super::{TemplateSession, ViewError, ViewResult, ViewValue, rendering::render_error};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum AuthorizationMode {
    All,
    Denied,
    Any,
}

pub(super) enum GateArgument {
    Value(ViewValue),
    Typed(Arc<Argument>),
}

enum RequestCheck {
    Authenticated(Option<String>),
    Authorized(AuthorizationMode, Vec<String>, Vec<GateArgument>),
    Read(RequestRead),
    Object(super::ObjectValue, String, Vec<ViewValue>),
}

/// 请求读取与对象调用由持有真实请求的异步管线执行，不复制请求体或暴露可变请求。
pub(super) enum RequestRead {
    Query(Option<String>, ViewValue),
    Input(Option<String>, ViewValue),
    Old(Option<String>, ViewValue),
    Header(String, ViewValue),
    Path,
    PathInfo,
    BaseUrl,
    Url,
    FullUrl,
    Method,
    Secure,
    LocaleSelection,
}

tokio::task_local! {
    // 仅在当前同步渲染树内绑定，退出（包括 panic）自动恢复外层绑定。
    static RENDER_REQUEST: Arc<ViewRequestData>;
}

pub(super) fn render_scope<T>(request: Arc<ViewRequestData>, render: impl FnOnce() -> T) -> T {
    RENDER_REQUEST.sync_scope(request, render)
}

pub(super) fn current() -> Option<Arc<ViewRequestData>> {
    RENDER_REQUEST.try_with(Arc::clone).ok()
}

pub(super) fn read(read: RequestRead) -> ViewResult<ViewValue> {
    RENDER_REQUEST
        .try_with(|request| request.query(RequestCheck::Read(read)))
        .map_err(|_| render_error("Blade 请求读取需要通过 HTTP 响应渲染。"))?
}

pub(super) fn call_object(
    object: &super::ObjectValue,
    method: &str,
    arguments: Vec<ViewValue>,
) -> ViewResult<ViewValue> {
    match RENDER_REQUEST.try_with(|request| request.clone()) {
        Ok(request) => request.query(RequestCheck::Object(
            object.clone(),
            method.to_owned(),
            arguments,
        )),
        Err(_) => object.call(method, &arguments),
    }
}

pub(super) struct ViewRequestQuery {
    check: RequestCheck,
    answer: oneshot::Sender<ViewResult<(ViewValue, RequestSnapshot)>>,
}

impl ViewRequestQuery {
    pub async fn resolve(self, request: &mut Request) {
        let result = match self.check {
            RequestCheck::Read(read) => read.resolve(request).await,
            RequestCheck::Object(object, method, arguments) => {
                object.call_async(&method, arguments).await
            }
            check => async {
                match check {
                    RequestCheck::Authenticated(guard) => Ok(Auth::manager()?
                        .user_for_guard(request, guard.as_deref())
                        .await?
                        .is_some()),
                    RequestCheck::Authorized(mode, abilities, arguments) => {
                        let gate = Gate::for_request(request).await?;
                        let abilities: Vec<_> = abilities.iter().map(String::as_str).collect();
                        let arguments: Vec<&Argument> = arguments
                            .iter()
                            .map(|argument| match argument {
                                GateArgument::Value(value) => value as &Argument,
                                GateArgument::Typed(value) => value.as_ref(),
                            })
                            .collect();
                        match mode {
                            AuthorizationMode::All => gate.check(&abilities, &arguments).await,
                            AuthorizationMode::Denied => gate
                                .check(&abilities, &arguments)
                                .await
                                .map(|allowed| !allowed),
                            AuthorizationMode::Any => gate.any(&abilities, &arguments).await,
                        }
                    }
                    RequestCheck::Read(_) | RequestCheck::Object(..) => unreachable!(),
                }
            }
            .await
            .map(ViewValue::Bool)
            .map_err(|error: crate::auth::AuthError| ViewError::RenderFailed(Box::new(error))),
        };
        let _ = self
            .answer
            .send(result.map(|value| (value, RequestSnapshot::capture(request))));
    }
}

impl RequestRead {
    async fn resolve(self, request: &mut Request) -> ViewResult<ViewValue> {
        let result: Result<ViewValue, crate::http::HttpError> = async {
            Ok(match self {
                Self::Query(key, default) => request
                    .query(key.as_deref())?
                    .map(Into::into)
                    .unwrap_or(default),
                Self::Input(key, default) => request
                    .input(key.as_deref())
                    .await?
                    .map(Into::into)
                    .unwrap_or(default),
                Self::Old(key, default) => request
                    .old(key.as_deref())
                    .cloned()
                    .map(Into::into)
                    .unwrap_or(default),
                Self::Header(name, default) => request
                    .try_header(&name)?
                    .map(|value| value.to_owned().into())
                    .unwrap_or(default),
                Self::Path => request.trimmed_path().into(),
                Self::PathInfo => request.get_path_info().into(),
                Self::BaseUrl => request.get_base_url().into(),
                Self::Url => request.normalized_url()?.into(),
                Self::FullUrl => request.normalized_full_url()?.into(),
                Self::Method => request.method().as_str().into(),
                Self::Secure => request.secure().into(),
                Self::LocaleSelection => serde_json::to_value(request.locale_selection())?.into(),
            })
        }
        .await;
        result.map_err(|error| ViewError::RenderFailed(Box::new(error)))
    }
}

#[derive(Default)]
pub(super) struct ViewRequestData {
    snapshot: Mutex<RequestSnapshot>,
    checks: Option<mpsc::Sender<ViewRequestQuery>>,
}

#[derive(Default)]
struct RequestSnapshot {
    session: Option<TemplateSession>,
    context: Option<serde_json::Map<String, serde_json::Value>>,
}

impl RequestSnapshot {
    fn capture(request: &Request) -> Self {
        let session = request.session().ok();
        Self {
            session: session.map(|session| TemplateSession {
                attributes: session.all().clone(),
                token: session.token().map(Arc::from),
            }),
            context: Context::all().ok(),
        }
    }
}

impl ViewRequestData {
    pub fn capture(request: &Request, checks: mpsc::Sender<ViewRequestQuery>) -> Self {
        Self {
            snapshot: Mutex::new(RequestSnapshot::capture(request)),
            checks: Some(checks),
        }
    }

    pub fn csrf_token(&self) -> Option<Arc<str>> {
        self.snapshot
            .lock()
            .unwrap()
            .session
            .as_ref()?
            .token
            .clone()
    }

    pub fn session(&self, name: &str) -> Option<ViewValue> {
        self.snapshot
            .lock()
            .unwrap()
            .session
            .as_ref()?
            .get(name)
            .filter(|value| !value.is_null())
            .cloned()
            .map(Into::into)
    }

    pub(super) fn template_session(&self) -> Option<TemplateSession> {
        self.snapshot.lock().unwrap().session.clone()
    }

    pub fn context(&self, name: &str) -> Option<ViewValue> {
        match &self.snapshot.lock().unwrap().context {
            Some(context) => context.get(name).cloned().map(Into::into),
            None => Context::get(name).ok().flatten().map(Into::into),
        }
    }

    pub fn authenticated(&self, guard: Option<&str>) -> ViewResult<bool> {
        if self.checks.is_none() {
            return Ok(false);
        }
        self.check(RequestCheck::Authenticated(guard.map(str::to_owned)))
    }

    pub fn authorized(
        &self,
        mode: AuthorizationMode,
        abilities: Vec<String>,
        arguments: Vec<GateArgument>,
    ) -> ViewResult<bool> {
        self.check(RequestCheck::Authorized(mode, abilities, arguments))
    }

    fn check(&self, check: RequestCheck) -> ViewResult<bool> {
        self.query(check)?
            .as_bool()
            .ok_or_else(|| render_error("Blade 授权结果必须是布尔值。"))
    }

    fn query(&self, check: RequestCheck) -> ViewResult<ViewValue> {
        let sender = self
            .checks
            .as_ref()
            .ok_or_else(|| render_error("Blade authorization requires an HTTP request."))?;
        let (answer, result) = oneshot::channel();
        sender
            .blocking_send(ViewRequestQuery { check, answer })
            .map_err(|_| render_error("The Blade request is no longer available."))?;
        let (value, snapshot) = result
            .blocking_recv()
            .map_err(|_| render_error("The Blade request ended without a result."))??;
        *self.snapshot.lock().unwrap() = snapshot;
        Ok(value)
    }
}
