use std::sync::Arc;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    contracts::session::Session as StoreContract,
    http::{HttpError, Request, request_context::SessionWindow},
    support::facades::RequestHandle,
};

use super::{SessionError, SessionResult, Store};

/// 路由处理器中的当前会话。克隆句柄访问同一个请求的会话存储。
#[derive(Clone)]
pub struct Session {
    source: SessionSource,
}

#[derive(Clone)]
enum SessionSource {
    Request(Arc<RequestHandle>),
    Context(SessionWindow),
}

/// 供认证扩展在请求作用域内取得会话并安排保存后的清理。
#[doc(hidden)]
pub trait SessionInternals: Sized {
    fn of(context: &crate::context::Context) -> Option<Self>;
    fn destroy_other_sessions(&self, user_id: Value);
}

impl SessionInternals for Session {
    fn of(context: &crate::context::Context) -> Option<Self> {
        if !context.is_current_request() {
            return None;
        }
        let window = SessionWindow::current()?;
        window.with(|_| ())?;
        Some(Self {
            source: SessionSource::Context(window),
        })
    }

    fn destroy_other_sessions(&self, user_id: Value) {
        use crate::database::Value as Id;

        let id = match &user_id {
            Value::String(value) => Id::Text(value.clone()),
            Value::Number(value) => value
                .as_i64()
                .map(Id::Integer)
                .or_else(|| value.as_u64().map(Id::Unsigned))
                .unwrap_or_else(|| Id::Json(user_id.clone())),
            Value::Null => return,
            value => Id::Json(value.clone()),
        };
        session_value(self.write(move |store| {
            store.destroy_other_sessions_after_save(id, move |payload| {
                serde_json::from_slice(payload).is_ok_and(|data| {
                    super::get_attribute(&data, super::USER_ID_KEY) == Some(&user_id)
                })
            });
            Ok(())
        }))
    }
}

#[derive(Clone, Default)]
pub(crate) struct MiddlewareSession(Arc<std::sync::OnceLock<Arc<RequestHandle>>>);

impl MiddlewareSession {
    pub(crate) fn capture(request: &mut Request) -> Result<(), HttpError> {
        if request.has_session()
            && let Some(session) = request
                .extensions()
                .get::<Self>()
                .and_then(|slot| slot.0.get())
                .cloned()
        {
            session.with_mut(|holder| request.transfer_session(holder))?;
        }
        Ok(())
    }

    pub(crate) fn resume(&self, request: &mut Request) -> Result<(), HttpError> {
        if let Some(session) = self.0.get() {
            session.with_mut(|holder| request.lend_session(holder))??;
        }
        Ok(())
    }

    pub(crate) fn release(&self) -> Result<(), HttpError> {
        if let Some(session) = self.0.get() {
            session.with_mut(Request::release_session_lease)?;
        }
        Ok(())
    }
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Session {
    type Rejection = axum::response::Response;

    async fn from_request_parts(
        parts: &mut crate::http::RequestParts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        if let Some(slot) = parts.extensions.get::<MiddlewareSession>() {
            let holder = slot
                .0
                .get_or_init(|| {
                    Arc::new(RequestHandle::from_request(Request::from_http(
                        http::Request::new(crate::http::Body::empty()),
                    )))
                })
                .clone();
            return Ok(Self {
                source: SessionSource::Request(holder),
            });
        }
        parts
            .extensions
            .get::<Self>()
            .cloned()
            .ok_or_else(|| crate::http::native_rejection(SessionError::Configuration.into()))
    }
}

impl Session {
    pub(crate) async fn extract(request: &mut Request) -> Result<Self, HttpError> {
        request.session()?;
        request
            .with_container(async {
                Ok(Self {
                    source: SessionSource::Request(RequestHandle::for_current_request()?),
                })
            })
            .await
    }

    fn read<T>(&self, read: impl FnOnce(&Store) -> T) -> Result<T, HttpError> {
        match &self.source {
            SessionSource::Request(handle) => {
                handle.with(|request| Ok(read(request.session()?)))?
            }
            SessionSource::Context(window) => window
                .with(|store| read(store))
                .ok_or_else(|| SessionError::Configuration.into()),
        }
    }

    fn write<T>(&self, write: impl FnOnce(&mut Store) -> SessionResult<T>) -> Result<T, HttpError> {
        match &self.source {
            SessionSource::Request(handle) => {
                handle.with_mut(|request| Ok(write(request.session_mut()?)?))?
            }
            SessionSource::Context(window) => {
                Ok(window.with(write).ok_or(SessionError::Configuration)??)
            }
        }
    }

    pub fn id(&self) -> String {
        session_value(self.try_id())
    }

    pub fn try_id(&self) -> Result<String, HttpError> {
        self.read(|store| store.get_id().to_owned())
    }

    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        session_value(self.try_get(key))
    }

    pub fn try_get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, HttpError> {
        Ok(self
            .read(|store| store.get(key).cloned())?
            .and_then(|value| serde_json::from_value(value).ok()))
    }

    pub fn old<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        session_value(self.try_old(key))
    }

    pub fn try_old<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, HttpError> {
        Ok(self
            .read(|store| super::old_input_field(store.get("_old_input")?, key).cloned())?
            .and_then(|value| serde_json::from_value(value).ok()))
    }

    pub fn has(&self, key: &str) -> bool {
        session_value(self.try_has(key))
    }

    pub fn try_has(&self, key: &str) -> Result<bool, HttpError> {
        self.read(|store| store.has(key))
    }

    pub fn exists(&self, key: &str) -> bool {
        session_value(self.try_exists(key))
    }

    pub fn try_exists(&self, key: &str) -> Result<bool, HttpError> {
        self.read(|store| store.exists(key))
    }

    pub fn put(&self, key: &str, value: impl Serialize) {
        session_value(self.try_put(key, value))
    }

    pub fn try_put(&self, key: &str, value: impl Serialize) -> Result<(), HttpError> {
        let value = serde_json::to_value(value).map_err(|_| SessionError::Encoding)?;
        self.write(|store| store.put(key, value))
    }

    pub fn pull<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        session_value(self.try_pull(key))
    }

    pub fn try_pull<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, HttpError> {
        let value = self.try_get(key)?;
        if value.is_some() {
            self.try_forget(key)?;
        }
        Ok(value)
    }

    pub fn forget(&self, key: &str) {
        session_value(self.try_forget(key))
    }

    pub fn try_forget(&self, key: &str) -> Result<(), HttpError> {
        self.write(|store| {
            store.forget(&[key]);
            Ok(())
        })
    }

    pub fn flush(&self) {
        session_value(self.try_flush())
    }

    pub fn try_flush(&self) -> Result<(), HttpError> {
        self.write(flush_preserving_token)
    }

    pub fn all(&self) -> Map<String, Value> {
        session_value(self.try_all())
    }

    pub fn try_all(&self) -> Result<Map<String, Value>, HttpError> {
        self.read(|store| store.all().clone().into_iter().collect())
    }

    pub fn flash(&self, key: &str, value: impl Serialize) {
        session_value(self.try_flash(key, value))
    }

    pub fn try_flash(&self, key: &str, value: impl Serialize) -> Result<(), HttpError> {
        let value = serde_json::to_value(value).map_err(|_| SessionError::Encoding)?;
        self.write(|store| store.flash(key, value))
    }

    pub fn now(&self, key: &str, value: impl Serialize) {
        session_value(self.try_now(key, value))
    }

    pub fn try_now(&self, key: &str, value: impl Serialize) -> Result<(), HttpError> {
        let value = serde_json::to_value(value).map_err(|_| SessionError::Encoding)?;
        self.write(|store| store.now(key, value))
    }

    pub fn reflash(&self) {
        session_value(self.try_reflash())
    }

    pub fn try_reflash(&self) -> Result<(), HttpError> {
        self.write(|store| {
            store.reflash();
            Ok(())
        })
    }

    pub fn keep(&self, keys: impl IntoIterator<Item = impl AsRef<str>>) {
        session_value(self.try_keep(keys))
    }

    pub fn try_keep(
        &self,
        keys: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<(), HttpError> {
        let keys: Vec<_> = keys.into_iter().collect();
        let keys: Vec<_> = keys.iter().map(AsRef::as_ref).collect();
        self.write(|store| {
            store.keep(&keys);
            Ok(())
        })
    }

    pub fn token(&self) -> String {
        session_value(self.try_token())
    }

    pub fn try_token(&self) -> Result<String, HttpError> {
        Ok(self.try_get("_token")?.unwrap_or_default())
    }

    pub fn regenerate_token(&self) -> Result<(), HttpError> {
        self.write(StoreContract::regenerate_token)
    }

    pub fn regenerate(&self) -> crate::Result<()> {
        Ok(self.write(|store| store.rotate(false))?)
    }

    pub fn invalidate(&self) -> crate::Result<()> {
        Ok(self.write(|store| store.rotate(true))?)
    }

    pub fn previous_url(&self) -> Option<String> {
        session_value(self.try_previous_url())
    }

    pub fn try_previous_url(&self) -> Result<Option<String>, HttpError> {
        self.read(|store| store.previous_url().map(str::to_owned))
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Session").finish_non_exhaustive()
    }
}

fn session_value<T: Default>(result: Result<T, HttpError>) -> T {
    result.unwrap_or_else(|error| {
        tracing::error!(%error, "会话操作失败");
        T::default()
    })
}

fn flush_preserving_token(store: &mut Store) -> SessionResult<()> {
    let token = store.get("_token").cloned();
    store.flush();
    if let Some(token) = token {
        store.put("_token", token)?;
    }
    Ok(())
}
