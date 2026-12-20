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
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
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
