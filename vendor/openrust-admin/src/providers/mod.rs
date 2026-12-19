#[cfg(feature = "settings")]
use crate::brand;
#[cfg(feature = "ui")]
use crate::panel::ui;
use crate::{
    console::{generator, openapi},
    heartbeat, resources, roles, routes, session,
};
use openrust::{
    database::migrations::Migrator,
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
#[cfg(feature = "telescope")]
use serde_json::json;

openrust::db::migrations!(fn migrations = "database/migrations", prefix = "vendor/openrust-admin");

pub struct AdminServiceProvider;

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(AdminServiceProvider)]
}

impl ServiceProvider for AdminServiceProvider {
    #[cfg(feature = "telescope")]
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        // 安装后台会编译 Telescope，但不应自动记录请求或向业务队列派发诊断任务。
        if env.get_utf8("TELESCOPE_ENABLED")?.is_none() && config.get("telescope.enabled").is_none()
        {
            self.merge_startup_config(config, json!({"enabled": false}), "telescope")?;
        }
        Ok(())
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.load_bundled_translations_from(
                app,
                &[
                    (
                        "ar/categories.json",
                        include_str!("../../lang/ar/categories.json"),
                    ),
                    (
                        "de/categories.json",
                        include_str!("../../lang/de/categories.json"),
                    ),
                    (
                        "en/categories.json",
                        include_str!("../../lang/en/categories.json"),
                    ),
                    (
                        "es/categories.json",
                        include_str!("../../lang/es/categories.json"),
                    ),
                    (
                        "fr/categories.json",
                        include_str!("../../lang/fr/categories.json"),
                    ),
                    (
                        "hi/categories.json",
                        include_str!("../../lang/hi/categories.json"),
                    ),
                    (
                        "id/categories.json",
                        include_str!("../../lang/id/categories.json"),
                    ),
                    (
                        "it/categories.json",
                        include_str!("../../lang/it/categories.json"),
                    ),
                    (
                        "ja/categories.json",
                        include_str!("../../lang/ja/categories.json"),
                    ),
                    (
                        "ko/categories.json",
                        include_str!("../../lang/ko/categories.json"),
                    ),
                    (
                        "nl/categories.json",
                        include_str!("../../lang/nl/categories.json"),
                    ),
                    (
                        "pt/categories.json",
                        include_str!("../../lang/pt/categories.json"),
                    ),
                    (
                        "ru/categories.json",
                        include_str!("../../lang/ru/categories.json"),
                    ),
                    (
                        "th/categories.json",
                        include_str!("../../lang/th/categories.json"),
                    ),
                    (
                        "tr/categories.json",
                        include_str!("../../lang/tr/categories.json"),
                    ),
                    (
                        "vi/categories.json",
                        include_str!("../../lang/vi/categories.json"),
                    ),
                    (
                        "zh-Hans/categories.json",
                        include_str!("../../lang/zh-Hans/categories.json"),
                    ),
                    (
                        "zh-Hant/categories.json",
                        include_str!("../../lang/zh-Hant/categories.json"),
                    ),
                ],
                "admin",
            )
            .await?;
            self.commands(app, roles::commands);
            self.commands(app, openapi::commands);
            self.commands(app, generator::commands);
            roles::register(app).await?;
            heartbeat::register(app).await?;
            // 宿主已用 make:notifications-table 生成迁移时，沿用其时间戳和表定义。
            let host_notifications = app
                .make::<Migrator>()
                .await?
                .application_entries()
                .any(|entry| entry.path.ends_with("_create_notifications_table.rs"));
            for entry in migrations() {
                let entries = std::slice::from_ref(entry);
                if entry.path.ends_with("_ensure_admin_notifications.rs") {
                    self.load_conditional_package_migrations(app, entries, !host_notifications)
                        .await?;
                } else {
                    self.load_migrations_from(app, entries).await?;
                }
            }
            #[cfg(feature = "settings")]
            brand::boot(app).await?;
            Ok(())
        })
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.register_services(|services| {
                services.instance(resources::Registry::default());
                services.routing().api(session::routes).api(routes::api);
                #[cfg(feature = "ui")]
                services
                    .routing()
                    .assets("admin", openrust::embed!("resources/assets"))
                    .web(ui::routes);
            })
            .await
        })
    }
}
