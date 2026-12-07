use std::sync::{Arc, RwLock};

use crate::{
    container::ServiceKey,
    contracts::{
        auth::Authenticatable,
        config::Repository,
        container::{BindingResolutionError, Container as _},
        events::Dispatcher as _,
        foundation::Application as _,
    },
    events::{Delivery, Dispatcher},
    foundation::Application,
    http::{HttpFuture, request_context},
    support::{ProviderResult, ServiceProvider},
};

use super::{AuthManager, passwords::PasswordBrokerManager};

/// Registers the application's authentication factory.
pub struct AuthServiceProvider;

impl ServiceProvider for AuthServiceProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container();
            let app_container = Arc::downgrade(&app.container_handle());
            container.singleton_named("auth", move |container| {
                let config = container.get::<dyn Repository>("config")?;
                Ok(Arc::new(AuthManager::new(app_container.clone(), config)))
            })?;
            container.alias("auth", crate::container::ServiceKey::typed::<AuthManager>())?;
            super::social::drivers::register(container)?;
            super::social::register_fakes(container)?;
            container
                .bind_if_async::<dyn Authenticatable, _>(|container| {
                    Box::pin(async move {
                        let manager = container.make_async::<AuthManager>().await?;
                        let missing = || BindingResolutionError::NotBound {
                            service: ServiceKey::typed::<dyn Authenticatable>(),
                        };
                        let mut request = request_context::borrow_for_resolution(container)
                            .ok_or_else(missing)?;
                        manager
                            .user(&mut request)
                            .await
                            .map_err(|source| BindingResolutionError::FactoryFailed {
                                service: "auth",
                                source: Box::new(source),
                            })?
                            .ok_or_else(missing)
                    })
                })
                .await?;
            #[cfg(feature = "sanctum")]
            container.singleton::<crate::sanctum::Sanctum, _>(|container| {
                Ok(Arc::new(crate::sanctum::Sanctum::configured(
                    container.get::<dyn Repository>("config")?,
                )))
            })?;
            let owner = Arc::downgrade(&app.container_handle());
            container.singleton_named("auth.password", move |container| {
                let config = container.get::<dyn Repository>("config")?;
                Ok(Arc::new(PasswordBrokerManager::new(config, owner.clone())))
            })?;
            container.alias(
                "auth.password",
                crate::container::ServiceKey::typed::<PasswordBrokerManager>(),
            )?;
            container.singleton::<RwLock<super::notifications::MailCallbacks>, _>(|_| {
                Ok(Arc::default())
            })?;
            let owner = Arc::downgrade(&app.container_handle());
            container.singleton_named("gate", move |_| {
                Ok(Arc::new(super::access::GateRegistry::for_application(
                    owner.clone(),
                )))
            })?;
            container.alias(
                "gate",
                crate::container::ServiceKey::typed::<super::access::GateRegistry>(),
            )?;
            Ok(())
        })
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            #[cfg(feature = "sanctum")]
            app.publishable()
                .lock()
                .expect("publish registry lock")
                .extend(crate::sanctum_service_provider::publishable_resources());
            app.container().make::<Dispatcher>()?.listen(
                "Registered",
                Arc::new(super::listeners::SendEmailVerificationNotification),
                Delivery::Sync,
            )?;
            Ok(())
        })
    }
}
