use crate::{Passkeys, http};
use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
use serde_json::json;

pub struct PasskeysServiceProvider;
impl ServiceProvider for PasskeysServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        environment: &openrust::config::Environment,
    ) -> ProviderResult {
        let url = config
            .get("app.url")
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        let host = url::Url::parse(&url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned));
        let secret = environment
            .get_utf8("PASSKEYS_USER_HANDLE_SECRET")?
            .map(serde_json::Value::from)
            .or_else(|| config.get("app.key"));
        self.merge_startup_config(config,json!({"relying_party_id":host,"allowed_origins":[url],"user_handle_secret":secret,"timeout":60000,"guard":"web","middleware":["web"],"management_middleware":["password.confirm"],"throttle":"throttle:6,1","redirect":"/"}),"passkeys")?;
        Ok(())
    }

    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move { http::register(app) })
    }
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            crate::resources::register(app)?;
            if app.make::<Passkeys>().await?.should_register_routes() {
                app.make::<Passkeys>().await?.webauthn()?;
                self.load_routes_from(app, crate::routes::register)?;
            }
            Ok(())
        })
    }
}
