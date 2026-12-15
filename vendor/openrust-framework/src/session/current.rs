use std::sync::Arc;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    contracts::session::Session as StoreContract,
    http::{HttpError, Request},
    support::facades::RequestHandle,
};

use super::{SessionError, SessionResult, Store};

/// 路由处理器中的当前会话。克隆句柄访问同一个请求的会话存储。
#[derive(Clone)]
pub struct Session {
    request: Arc<RequestHandle>,
}

#[derive(Clone, Default)]
pub(crate) struct MiddlewareSession(Arc<std::sync::OnceLock<Session>>);

impl MiddlewareSession {
    pub(crate) fn capture(request: &mut Request) -> Result<(), HttpError> {
        if request.has_session()
            && let Some(session) = request
                .extensions()
                .get::<Self>()
                .and_then(|slot| slot.0.get())
                .cloned()
        {
            session
                .request
                .with_mut(|holder| request.transfer_session(holder))?;
        }
        Ok(())
    }

    pub(crate) fn resume(&self, request: &mut Request) -> Result<(), HttpError> {
        if let Some(session) = self.0.get() {
            session.request.with_mut(|holder| request.lend_session(holder))??;
        }
        Ok(())
    }

    pub(crate) fn release(&self) -> Result<(), HttpError> {
        if let Some(session) = self.0.get() {
            session.request.with_mut(Request::release_session_lease)?;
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
            return Ok(slot
                .0
                .get_or_init(|| Self {
                    request: Arc::new(RequestHandle::from_request(Request::from_http(
                        http::Request::new(crate::http::Body::empty()),
                    ))),
                })
                .clone());
        }
        parts.extensions.get::<Self>().cloned().ok_or_else(|| {
            crate::http::native_rejection(SessionError::Configuration.into())
        })
    }
}

impl Session {
    pub(crate) async fn extract(request: &mut Request) -> Result<Self, HttpError> {
        request.session()?;
        request
            .with_container(async {
                Ok(Self {
                    request: RequestHandle::for_current_request()?,
                })
            })
            .await
    }

    fn read<T>(&self, read: impl FnOnce(&Store) -> T) -> Result<T, HttpError> {
        self.request.with(|request| Ok(read(request.session()?)))?
    }

    fn write<T>(&self, write: impl FnOnce(&mut Store) -> SessionResult<T>) -> Result<T, HttpError> {
        self.request
            .with_mut(|request| Ok(write(request.session_mut()?)?))?
    }

    pub fn id(&self) -> Result<String, HttpError> {
        self.read(|store| store.get_id().to_owned())
    }

    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, HttpError> {
        Ok(self
            .read(|store| store.get(key).cloned())?
            .and_then(|value| serde_json::from_value(value).ok()))
    }

    pub fn old<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, HttpError> {
        Ok(self
            .read(|store| store.get_old_input(Some(key)).cloned())?
            .and_then(|value| serde_json::from_value(value).ok()))
    }

    pub fn has(&self, key: &str) -> Result<bool, HttpError> {
        self.read(|store| store.has(key))
    }

    pub fn exists(&self, key: &str) -> Result<bool, HttpError> {
        self.read(|store| store.exists(key))
    }

    pub fn put(&self, key: &str, value: impl Serialize) -> Result<(), HttpError> {
        let value = serde_json::to_value(value).map_err(|_| SessionError::Encoding)?;
        self.write(|store| store.put(key, value))
    }

    pub fn pull<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, HttpError> {
        let value = self.get(key)?;
        if value.is_some() {
            self.forget(key)?;
        }
        Ok(value)
    }

    pub fn forget(&self, key: &str) -> Result<(), HttpError> {
        self.write(|store| {
            store.forget(&[key]);
            Ok(())
        })
    }

    pub fn flush(&self) -> Result<(), HttpError> {
        self.write(flush_preserving_token)
    }

    pub fn all(&self) -> Result<Map<String, Value>, HttpError> {
        self.read(|store| store.all().clone().into_iter().collect())
    }

    pub fn flash(&self, key: &str, value: impl Serialize) -> Result<(), HttpError> {
        let value = serde_json::to_value(value).map_err(|_| SessionError::Encoding)?;
        self.write(|store| store.flash(key, value))
    }

    pub fn now(&self, key: &str, value: impl Serialize) -> Result<(), HttpError> {
        let value = serde_json::to_value(value).map_err(|_| SessionError::Encoding)?;
        self.write(|store| store.now(key, value))
    }

    pub fn reflash(&self) -> Result<(), HttpError> {
        self.write(|store| {
            store.reflash();
            Ok(())
        })
    }

    pub fn keep(&self, keys: impl IntoIterator<Item = impl AsRef<str>>) -> Result<(), HttpError> {
        let keys: Vec<_> = keys.into_iter().collect();
        let keys: Vec<_> = keys.iter().map(AsRef::as_ref).collect();
        self.write(|store| {
            store.keep(&keys);
            Ok(())
        })
    }

    pub fn token(&self) -> Result<String, HttpError> {
        Ok(self.get("_token")?.unwrap_or_default())
    }

    pub fn regenerate_token(&self) -> Result<(), HttpError> {
        self.write(StoreContract::regenerate_token)
    }

    pub async fn regenerate(&self) -> Result<(), HttpError> {
        self.request
            .with_async(|request| {
                Box::pin(async { Ok(request.session_mut()?.regenerate(true).await?) })
            })
            .await
    }

    pub async fn invalidate(&self) -> Result<(), HttpError> {
        self.request
            .with_async(|request| {
                Box::pin(async {
                    let store = request.session_mut()?;
                    store.regenerate(true).await?;
                    Ok(flush_preserving_token(store)?)
                })
            })
            .await
    }

    pub fn previous_url(&self) -> Result<Option<String>, HttpError> {
        self.read(|store| store.previous_url().map(str::to_owned))
    }
}

fn flush_preserving_token(store: &mut Store) -> SessionResult<()> {
    let token = store.get("_token").cloned();
    store.flush();
    if let Some(token) = token {
        store.put("_token", token)?;
    }
    Ok(())
}
