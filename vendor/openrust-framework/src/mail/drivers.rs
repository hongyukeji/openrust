use std::{
    any::Any,
    collections::BTreeMap,
    sync::{Arc, OnceLock, Weak},
};

use crate::{config::mail::MailerConfig, container::DriverCell};
use serde::de::DeserializeOwned;

use super::{Email, MailFuture, MailManager, MailResult, SentMessage, transport::Transport};
use crate::{container::Container, contracts::container::Container as _};

/// 单个邮件器的工厂参数。诊断信息只包含名称，不输出凭据。
#[derive(Clone)]
pub struct MailerDefinition {
    name: String,
    config: MailerConfig,
    settings: Option<serde_json::Value>,
    decoded: Arc<OnceLock<Box<dyn Any + Send + Sync>>>,
}

impl MailerDefinition {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub const fn config(&self) -> &MailerConfig {
        &self.config
    }

    pub fn settings<T: 'static>(&self) -> crate::Result<&T> {
        let settings = match &self.config {
            MailerConfig::Custom(custom) => custom.settings.as_ref(),
            _ => None,
        };
        crate::config::DriverSettings::downcast(settings, format_args!("邮件器 {}", self.name))
    }

    pub fn json_settings<T: DeserializeOwned + Send + Sync + 'static>(&self) -> crate::Result<&T> {
        let invalid = || {
            crate::fail(format!(
                "邮件器 `{}` 缺少有效的 {} 配置",
                self.name,
                std::any::type_name::<T>()
            ))
        };
        if self.decoded.get().is_none() {
            let raw = self.settings.as_ref().ok_or_else(invalid)?;
            let settings = T::deserialize(raw).map_err(|_| invalid())?;
            let _ = self.decoded.set(Box::new(settings));
        }
        self.decoded
            .get()
            .and_then(|value| value.downcast_ref())
            .ok_or_else(invalid)
    }
}

impl std::fmt::Debug for MailerDefinition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailerDefinition")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

type Factory = Arc<
    dyn Fn(
            Arc<Container>,
            MailerDefinition,
        ) -> MailFuture<'static, crate::Result<Arc<dyn Transport>>>
        + Send
        + Sync,
>;

#[derive(Default)]
pub struct Drivers {
    factories: BTreeMap<String, Factory>,
    config: Option<crate::config::mail::Mail>,
    mailers: BTreeMap<String, MailerConfig>,
}

impl std::fmt::Debug for Drivers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drivers")
            .field("drivers", &self.factories.keys())
            .finish()
    }
}

impl Drivers {
    pub fn configure(&mut self, config: crate::config::mail::Mail) -> &mut Self {
        self.config = Some(config);
        self
    }

    pub fn add_mailer(
        &mut self,
        name: impl Into<String>,
        config: impl Into<MailerConfig>,
    ) -> &mut Self {
        self.mailers.insert(name.into(), config.into());
        self
    }

    pub fn extend<T, F, Fut>(&mut self, name: &str, factory: F) -> &mut Self
    where
        T: Transport + 'static,
        F: Fn(Arc<Container>, MailerDefinition) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = crate::Result<T>> + Send + 'static,
    {
        self.factories.insert(
            name.to_ascii_lowercase(),
            Arc::new(move |app, definition| {
                let pending = factory(app, definition);
                Box::pin(async move {
                    let transport = pending.await?;
                    Ok(Arc::new(transport) as Arc<dyn Transport>)
                })
            }),
        );
        self
    }

    pub(crate) fn install(self, app: Arc<Container>) -> crate::support::ProviderResult {
        let manager = app.make::<MailManager>()?;
        if let Some(mut config) = self.config {
            config.mailers.extend(self.mailers);
            manager.configure(config)?;
        } else {
            for (name, config) in self.mailers {
                manager.define_mailer(name, config)?;
            }
        }
        for (driver, factory) in self.factories {
            let owner = Arc::downgrade(&app);
            let registered = Arc::downgrade(&manager);
            manager.extend_named(driver, move |name, config| {
                let typed = registered
                    .upgrade()
                    .and_then(|manager| manager.definition(name))
                    .unwrap_or_else(|| MailerConfig::from_value(config));
                Ok(Arc::new(LazyTransport {
                    owner: owner.clone(),
                    factory: factory.clone(),
                    definition: MailerDefinition {
                        name: name.into(),
                        config: typed,
                        settings: config.get("settings").cloned(),
                        decoded: Arc::default(),
                    },
                    transport: DriverCell::default(),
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
    transport: DriverCell<Arc<dyn Transport>>,
}

impl Transport for LazyTransport {
    fn send<'a>(&'a self, message: &'a Email) -> MailFuture<'a, MailResult<SentMessage>> {
        Box::pin(async move {
            if let Some(transport) = self.transport.get() {
                return transport.send(message).await;
            }
            let app = self
                .owner
                .upgrade()
                .ok_or_else(|| super::transport("邮件应用已释放"))?;
            let owner = app.clone();
            let factory = self.factory.clone();
            let definition = self.definition.clone();
            let transport = self
                .transport
                .resolve(
                    &app,
                    || format!("邮件器 {}", self.definition.name()),
                    move || factory(owner, definition),
                )
                .await
                .map_err(super::transport)?;
            transport.send(message).await
        })
    }
}
