use openrust::{
    container::ServiceKey,
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    http::HttpFuture,
    queue::QueueManager,
    support::{ProviderResult, ServiceProvider},
};
use std::sync::Arc;

use crate::{
    ModerationCredentialProvider, ModerationManager, configuration, credentials::FileCredentials,
    drivers,
};

pub struct ModerationServiceProvider;

impl ServiceProvider for ModerationServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        self.merge_startup_config(config, configuration::load(env)?, "moderation")?;
        Ok(())
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container();
            container.singleton_if::<dyn ModerationCredentialProvider, _>(|container| {
                Ok(Arc::new(FileCredentials(container.get("config")?)))
            })?;
            #[cfg(feature = "webhooks")]
            crate::provider_webhooks::register(container)?;
            container.singleton_named("moderation", |container| {
                let manager = ModerationManager::new(container.get("config")?);
                drivers::register(
                    &manager,
                    container.make()?,
                    container.make()?,
                    container.make()?,
                    container.make()?,
                );
                Ok(Arc::new(manager))
            })?;
            container.alias("moderation", ServiceKey::typed::<ModerationManager>())?;
            Ok(())
        })
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.load_migrations_with_application_overrides(app, Self::migrations())
                .await?;
            self.publishes(app, MIGRATION_SOURCES, "moderation-migrations")?;
            app.make::<QueueManager>().await?.register(
                crate::recovery::JOB_NAME,
                Arc::new(crate::recovery::RecoverVideoReview),
            )?;
            self.commands(app, crate::recovery::register_command);
            self.publishes(
                app,
                &[(
                    "config/moderation.rs",
                    include_bytes!("../config/moderation.rs"),
                )],
                "moderation-config",
            )
        })
    }
}

openrust::compiled_migration_assets!("content-moderation");

impl ModerationServiceProvider {
    pub fn migrations() -> &'static [openrust::database::migrations::MigrationEntry] {
        MIGRATION_ENTRIES
    }
}

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(ModerationServiceProvider)]
}
