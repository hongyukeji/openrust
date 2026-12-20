use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

openrust::db::migrations!(fn migrations = "database/migrations", prefix = "modules/forum");

struct ForumServiceProvider;

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(ForumServiceProvider)]
}

impl ServiceProvider for ForumServiceProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(app.register_services(|services| {
            services
                .views()
                .namespace("forum", openrust::embed!("resources/views"));
            services.routing().web(crate::routes::web);
        }))
    }
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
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
                "forum",
            )
            .await?;
            self.load_migrations_from(app, migrations()).await
        })
    }
}
