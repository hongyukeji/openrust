use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

openrust::db::migrations!(fn migrations = "database/migrations", prefix = "modules/cms");

struct CmsServiceProvider;

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(CmsServiceProvider)]
}

impl ServiceProvider for CmsServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        self.merge_startup_config(config, crate::configuration::load(env)?, "cms")?;
        Ok(())
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.register_services(|services| {
                services.instance(crate::extensions::Registry::default());
                services
                    .schedule()
                    .call_with_output(|_, output| {
                        Box::pin(async move {
                            let total = crate::services::schedules::dispatch_due().await?;
                            output.stdout.push_str(&format!(
                                "已检查 {total} 条到期内容预约，发布结果请查看审核记录\n"
                            ));
                            Ok(())
                        })
                    })
                    .name("cms.publish")
                    .every_minute();
                if services.config().get("cms.web") == Some(serde_json::Value::Bool(true)) {
                    services
                        .views()
                        .namespace("cms", openrust::embed!("resources/views"));
                    services
                        .routing()
                        .assets("cms", openrust::embed!("resources/assets"))
                        .web(crate::routes::web)
                        .api(crate::routes::preview);
                }
                if services.config().get("cms.public_api") == Some(serde_json::Value::Bool(true)) {
                    services.routing().api(crate::routes::api);
                }
            })
            .await
        })
    }
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.publishes(
                app,
                &[("config/cms.rs", include_bytes!("../../config/cms.rs"))],
                "cms-config",
            )?;
            self.load_bundled_translations_from(
                app,
                &[
                    ("en/admin.json", include_str!("../../lang/en/admin.json")),
                    (
                        "zh-Hans/admin.json",
                        include_str!("../../lang/zh-Hans/admin.json"),
                    ),
                    (
                        "zh-Hant/admin.json",
                        include_str!("../../lang/zh-Hant/admin.json"),
                    ),
                ],
                "cms",
            )
            .await?;
            self.load_migrations_from(app, migrations()).await
        })
    }
}
