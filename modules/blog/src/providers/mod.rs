use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

openrust::db::migrations!(fn migrations = "database/migrations", prefix = "modules/blog");

struct BlogServiceProvider;

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(BlogServiceProvider)]
}

impl ServiceProvider for BlogServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        self.merge_startup_config(config, crate::configuration::load(env)?, "blog")?;
        crate::services::links::validate(
            &config.get("blog.aliases").unwrap_or_default(),
            &config.get("blog.translations").unwrap_or_default(),
        )?;
        Ok(())
    }

    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.register_services(|services| {
                services
                    .schedule()
                    .call_with_output(|_, output| {
                        Box::pin(async move {
                            let count = crate::services::reviews::publish_due().await?;
                            output
                                .stdout
                                .push_str(&format!("已发布 {count} 篇预约文章\n"));
                            Ok(())
                        })
                    })
                    .name("blog.publish")
                    .every_minute();
                services
                    .views()
                    .namespace("blog", openrust::embed!("resources/views"));
                services.routing().web(crate::routes::web);
                if services.config().get("blog.public_api") == Some(serde_json::Value::Bool(true)) {
                    services.routing().api(crate::routes::api);
                }
            })
            .await
        })
    }
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.make::<openrust_admin::PublicContentSources>()
                .await?
                .register("blog", crate::public_content::SOURCE)?;
            self.publishes(
                app,
                &[("config/blog.rs", include_bytes!("../../config/blog.rs"))],
                "blog-config",
            )?;
            self.load_bundled_translations_from(
                app,
                &[
                    ("en/public.json", include_str!("../../lang/en/public.json")),
                    (
                        "zh-Hans/public.json",
                        include_str!("../../lang/zh-Hans/public.json"),
                    ),
                    (
                        "zh-Hant/public.json",
                        include_str!("../../lang/zh-Hant/public.json"),
                    ),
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
                "blog",
            )
            .await?;
            self.commands(app, crate::console::commands);
            self.load_migrations_from(app, migrations()).await
        })
    }
}
