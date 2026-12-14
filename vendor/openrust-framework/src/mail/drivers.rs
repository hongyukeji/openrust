use std::{
    any::Any,
    collections::BTreeMap,
    panic::AssertUnwindSafe,
    sync::{Arc, OnceLock, Weak},
};

use futures_util::FutureExt;
use serde::de::DeserializeOwned;
use tokio::sync::OnceCell;

use super::{MailFuture, MailManager, MailResult, Message, SentMessage, transport::Transport};
use crate::{container::Container, contracts::container::Container as _};

/// 单个邮件器的工厂参数。诊断信息只包含名称，不输出凭据。
#[derive(Clone)]
pub struct MailerDefinition {
    name: String,
    settings: Option<serde_json::Value>,
    decoded: Arc<OnceLock<Box<dyn Any + Send + Sync>>>,
}

impl MailerDefinition {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn settings<T: DeserializeOwned + Send + Sync + 'static>(&self) -> crate::Result<&T> {
        let invalid = || crate::fail(format!(
            "邮件器 `{}` 缺少有效的 {} 配置", self.name, std::any::type_name::<T>()
        ));
        if self.decoded.get().is_none() {
            let raw = self.settings.as_ref().ok_or_else(invalid)?;
            let settings = T::deserialize(raw).map_err(|_| invalid())?;
            let _ = self.decoded.set(Box::new(settings));
        }
        self.decoded.get().and_then(|value| value.downcast_ref()).ok_or_else(invalid)
    }
}

impl std::fmt::Debug for MailerDefinition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailerDefinition").field("name", &self.name).finish_non_exhaustive()
    }
}

type Factory = Arc<dyn Fn(Arc<Container>, MailerDefinition)
    -> MailFuture<'static, MailResult<Arc<dyn Transport>>> + Send + Sync>;

#[derive(Default)]
pub struct Drivers {
    factories: BTreeMap<String, Factory>,
}

impl std::fmt::Debug for Drivers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drivers").field("drivers", &self.factories.keys()).finish()
    }
}

impl Drivers {
    pub fn extend<T, F, Fut>(&mut self, name: &str, factory: F) -> &mut Self
    where
        T: Transport + 'static,
        F: Fn(Arc<Container>, MailerDefinition) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = crate::Result<T>> + Send + 'static,
    {
        self.factories.insert(name.to_ascii_lowercase(), Arc::new(move |app, definition| {
            let pending = factory(app, definition);
            Box::pin(async move {
                let transport = pending.await.map_err(super::transport)?;
                Ok(Arc::new(transport) as Arc<dyn Transport>)
            })
        }));
        self
    }

    pub(crate) fn install(self, app: Arc<Container>) -> crate::support::ProviderResult {
        let manager = app.make::<MailManager>()?;
        for (driver, factory) in self.factories {
            let owner = Arc::downgrade(&app);
            manager.extend_named(driver, move |name, config| {
                Ok(Arc::new(LazyTransport {
                    owner: owner.clone(),
                    factory: factory.clone(),
                    definition: MailerDefinition {
                        name: name.into(),
                        settings: config.get("settings").cloned(),
                        decoded: Arc::default(),
                    },
                    transport: OnceCell::new(),
                }))
            });
        }
        Ok(())
    }
}

struct LazyTransport {
    owner: Weak<Container>,
    factory: Factory,
    definition: MailerDefinition,
    transport: OnceCell<Arc<dyn Transport>>,
}

impl Transport for LazyTransport {
    fn send<'a>(&'a self, message: &'a Message) -> MailFuture<'a, MailResult<SentMessage>> {
        Box::pin(async move {
            let transport = self.transport.get_or_try_init(|| async {
                let app = self.owner.upgrade().ok_or_else(|| super::transport("邮件应用已释放"))?;
                let create = crate::support::facades::isolated_scope(app.clone(), async move {
                    (self.factory)(app, self.definition.clone()).await
                });
                AssertUnwindSafe(create).catch_unwind().await
                    .map_err(|_| super::transport("邮件传输工厂异常终止"))?
            }).await?;
            transport.send(message).await
        })
    }
}
