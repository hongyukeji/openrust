use std::{
    collections::BTreeMap,
    net::IpAddr,
    panic::AssertUnwindSafe,
    sync::{Arc, OnceLock, Weak},
    time::Duration,
};

use futures_util::FutureExt;
use serde_json::Value;
use tokio::sync::OnceCell;

use super::{SessionError, SessionFuture, SessionManager, SessionResult, Write};
use crate::{
    container::Container,
    contracts::{container::Container as _, session::SessionHandler},
    database::Value as UserId,
};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Identity {
    ip_address: Option<IpAddr>,
    user_agent: Option<String>,
    user_id: Option<Value>,
}

impl Identity {
    pub fn ip_address(&self) -> Option<IpAddr> {
        self.ip_address
    }

    pub fn user_agent(&self) -> Option<&str> {
        self.user_agent.as_deref()
    }

    pub fn user_id(&self) -> Option<&Value> {
        self.user_id.as_ref()
    }
}

/// 应用共享的会话后端。已有会话应按 ID 条件更新，避免恢复并发注销的记录。
pub trait SessionStore: Send + Sync + 'static {
    fn read(
        &self,
        id: &str,
        lifetime: Duration,
    ) -> impl Future<Output = crate::Result<Option<String>>> + Send;

    fn write(
        &self,
        id: &str,
        payload: String,
        lifetime: Duration,
        identity: &Identity,
        write: Write,
    ) -> impl Future<Output = crate::Result<()>> + Send;

    fn destroy(&self, id: &str) -> impl Future<Output = crate::Result<()>> + Send;

    fn destroy_others(
        &self,
        _user_id: &Value,
        _except: &str,
    ) -> impl Future<Output = crate::Result<()>> + Send {
        async { Ok(()) }
    }

    fn collect_garbage(
        &self,
        _lifetime: Duration,
    ) -> impl Future<Output = crate::Result<()>> + Send {
        async { Ok(()) }
    }
}

impl<S: SessionStore> SessionStore for Arc<S> {
    async fn read(&self, id: &str, lifetime: Duration) -> crate::Result<Option<String>> {
        self.as_ref().read(id, lifetime).await
    }

    async fn write(
        &self,
        id: &str,
        payload: String,
        lifetime: Duration,
        identity: &Identity,
        write: Write,
    ) -> crate::Result<()> {
        self.as_ref()
            .write(id, payload, lifetime, identity, write)
            .await
    }

    async fn destroy(&self, id: &str) -> crate::Result<()> {
        self.as_ref().destroy(id).await
    }

    async fn destroy_others(&self, user_id: &Value, except: &str) -> crate::Result<()> {
        self.as_ref().destroy_others(user_id, except).await
    }

    async fn collect_garbage(&self, lifetime: Duration) -> crate::Result<()> {
        self.as_ref().collect_garbage(lifetime).await
    }
}

type Install = Box<dyn FnOnce(&SessionManager, Weak<Container>) -> SessionResult<()> + Send + Sync>;

#[derive(Default)]
pub struct Drivers {
    factories: BTreeMap<String, Install>,
}

impl std::fmt::Debug for Drivers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drivers")
            .field("drivers", &self.factories.keys())
            .finish()
    }
}

impl Drivers {
    pub fn extend<S, F, Fut>(&mut self, name: &str, factory: F) -> &mut Self
    where
        S: SessionStore,
        F: Fn(Arc<Container>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = crate::Result<S>> + Send + 'static,
    {
        let driver = name.to_ascii_lowercase();
        self.factories.insert(
            driver.clone(),
            Box::new(move |manager, owner| {
                let shared = Arc::new(Backend {
                    owner,
                    factory: Box::new(move |app| Box::pin(factory(app))),
                    store: OnceCell::new(),
                });
                manager.register_factory(driver, move |_, request, user, lifetime| {
                    let identity = Identity {
                        ip_address: Some(request.ip()),
                        user_agent: request.headers().get(::http::header::USER_AGENT).map(
                            |value| {
                                String::from_utf8_lossy(value.as_bytes())
                                    .chars()
                                    .take(500)
                                    .collect()
                            },
                        ),
                        user_id: None,
                    };
                    Ok(Box::new(Handler {
                        shared: shared.clone(),
                        lifetime,
                        identity,
                        user: user.get_or_insert_with(Default::default).clone(),
                    }))
                })
            }),
        );
        self
    }

    pub(crate) fn install(self, app: Arc<Container>) -> crate::support::ProviderResult {
        let manager = app.make::<SessionManager>()?;
        for install in self.factories.into_values() {
            install(&manager, Arc::downgrade(&app))?;
        }
        Ok(())
    }
}

struct Backend<S> {
    owner: Weak<Container>,
    factory: Box<dyn Fn(Arc<Container>) -> SessionFuture<'static, crate::Result<S>> + Send + Sync>,
    store: OnceCell<S>,
}

impl<S: SessionStore> Backend<S> {
    async fn resolve(&self) -> SessionResult<&S> {
        self.store
            .get_or_try_init(|| async {
                let app = self.owner.upgrade().ok_or(SessionError::Configuration)?;
                let create = crate::support::facades::isolated_scope(app.clone(), async move {
                    (self.factory)(app).await
                });
                AssertUnwindSafe(create)
                    .catch_unwind()
                    .await
                    .map_err(|_| SessionError::Storage)?
                    .map_err(|_| SessionError::Storage)
            })
            .await
    }
}

struct Handler<S> {
    shared: Arc<Backend<S>>,
    lifetime: Duration,
    identity: Identity,
    user: Arc<OnceLock<UserId>>,
}

pub(super) fn json_id(id: &UserId) -> SessionResult<Value> {
    match id {
        UserId::Integer(id) => Ok(Value::from(*id)),
        UserId::Unsigned(id) => Ok(Value::from(*id)),
        UserId::Text(id) => Ok(Value::String(id.clone())),
        UserId::Json(id) => Ok(id.clone()),
        _ => Err(SessionError::InvalidValue),
    }
}

impl<S: SessionStore> SessionHandler for Handler<S> {
    fn read<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<Option<Vec<u8>>>> {
        Box::pin(async move {
            self.shared
                .resolve()
                .await?
                .read(id, self.lifetime)
                .await
                .map(|payload| payload.map(String::into_bytes))
                .map_err(|_| SessionError::Storage)
        })
    }

    fn write<'a>(
        &'a mut self,
        id: &'a str,
        payload: &'a [u8],
    ) -> SessionFuture<'a, SessionResult<()>> {
        self.write_with_mode(id, payload, Write::New)
    }

    fn write_with_mode<'a>(
        &'a mut self,
        id: &'a str,
        payload: &'a [u8],
        mode: Write,
    ) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            let payload =
                String::from_utf8(payload.to_vec()).map_err(|_| SessionError::InvalidValue)?;
            self.identity.user_id = self
                .user
                .get()
                .filter(|id| !matches!(id, UserId::Null))
                .map(json_id)
                .transpose()?;
            self.shared
                .resolve()
                .await?
                .write(id, payload, self.lifetime, &self.identity, mode)
                .await
                .map_err(|_| SessionError::Storage)
        })
    }

    fn destroy<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            self.shared
                .resolve()
                .await?
                .destroy(id)
                .await
                .map_err(|_| SessionError::Storage)
        })
    }

    fn destroy_other_sessions<'a>(
        &'a mut self,
        user_id: &'a UserId,
        except: &'a str,
        _matches: &'a (dyn Fn(&[u8]) -> bool + Send + Sync),
    ) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            self.shared
                .resolve()
                .await?
                .destroy_others(&json_id(user_id)?, except)
                .await
                .map_err(|_| SessionError::Storage)
        })
    }

    fn gc(&mut self, lifetime: Duration) -> SessionFuture<'_, SessionResult<Option<u64>>> {
        Box::pin(async move {
            self.shared
                .resolve()
                .await?
                .collect_garbage(lifetime)
                .await
                .map_err(|_| SessionError::Storage)?;
            Ok(None)
        })
    }
}
