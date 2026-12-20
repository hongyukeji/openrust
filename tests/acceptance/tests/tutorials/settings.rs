mod support;
use openrust::{
    contracts::{config::Repository as _, foundation::Application as _},
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
use openrust_settings::{SettingsManager, SettingsServiceProvider};
use serde_json::json;
mod app {
    pub(crate) mod settings {
        // DOC site
    }
}
mod consumer {
    // DOC imports
    pub struct Consumer;
    impl openrust::support::ServiceProvider for Consumer {
        // DOC boot
    }
}
struct Configure {
    database: serde_json::Value,
    table: String,
}
impl ServiceProvider for Configure {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let config = app.config()?;
            config.set("database", self.database.clone())?;
            config.set("settings.repositories.database.table", json!(self.table))?;
            config.set("settings.refresh_interval", json!(0))?;
            config.set(
                "cache",
                json!({"default":"array","stores":{"array":{"driver":"array"}}}),
            )?;
            Ok(())
        })
    }
}
