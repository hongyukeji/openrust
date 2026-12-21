#[cfg(feature = "settings")]
use crate::brand;
#[cfg(feature = "ui")]
use crate::panel::ui;
use crate::{
    console::{generator, openapi},
    heartbeat, resources, roles, routes, session,
};
use openrust::{
    contracts::foundation::Application as _,
    database::migrations::Migrator,
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
#[cfg(feature = "telescope")]
use serde_json::json;

openrust::db::migrations!(fn migrations = "database/migrations", prefix = "vendor/openrust-admin");

pub struct AdminServiceProvider;

#[cfg(feature = "ui")]
const VIEWS: openrust::embed::Embedded = openrust::embed!("resources/views");
#[cfg(feature = "ui")]
const ASSETS: openrust::embed::Embedded = openrust::embed!("resources/assets");
const TRANSLATIONS: &[(&str, &str)] = &[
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
];

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(AdminServiceProvider)]
}

impl AdminServiceProvider {
    fn publish_group(
        &self,
        app: &Application,
        tag: &str,
        prefix: &str,
        files: impl Iterator<Item = (&'static str, &'static [u8])>,
    ) -> ProviderResult {
        let files: Vec<_> = files
            .map(|(name, bytes)| (format!("{prefix}/{name}"), bytes))
            .collect();
        let entries: Vec<_> = files
            .iter()
            .map(|(name, bytes)| (name.as_str(), *bytes))
            .collect();
        self.publishes(app, &entries, tag)
    }
}

impl ServiceProvider for AdminServiceProvider {
    #[cfg(any(feature = "settings", feature = "telescope"))]
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        #[cfg(feature = "settings")]
        if config.get("admin.mailer").is_none()
            && let Some(name) = env.get_utf8("ADMIN_MAILER")?
        {
            config.set("admin.mailer", serde_json::json!(name))?;
        }
        // 安装后台会编译 Telescope，但不应自动记录请求或向业务队列派发诊断任务。
        #[cfg(feature = "telescope")]
        if env.get_utf8("TELESCOPE_ENABLED")?.is_none() && config.get("telescope.enabled").is_none()
        {
            self.merge_startup_config(config, json!({"enabled": false}), "telescope")?;
        }
        Ok(())
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.load_bundled_translations_from(app, TRANSLATIONS, "admin")
                .await?;
            self.publishes(
                app,
                &[("config/admin.rs", include_bytes!("../../config/admin.rs"))],
                "admin-config",
            )?;
            if let Ok(lang) = app.lang_path("vendor/admin").strip_prefix(app.base_path())
                && let Some(prefix) = lang.to_str()
            {
                self.publish_group(
                    app,
                    "admin-lang",
                    prefix,
                    TRANSLATIONS
                        .iter()
                        .map(|&(name, text)| (name, text.as_bytes())),
                )?;
            }
            #[cfg(feature = "ui")]
            {
                self.publish_group(
                    app,
                    "admin-views",
                    "resources/views/vendor/admin",
                    VIEWS.files(),
                )?;
                self.publish_group(app, "admin-assets", "public/vendor/admin", ASSETS.files())?;
            }
            self.commands(app, roles::commands);
            self.commands(app, openapi::commands);
            #[cfg(feature = "excel")]
            self.commands(app, resources::excel::transfers::prune::commands);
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
                if entry.path.ends_with("_create_admin_transfers.rs") {
                    self.load_conditional_package_migrations(app, entries, cfg!(feature = "excel"))
                        .await?;
                } else if entry.path.ends_with("_ensure_admin_notifications.rs") {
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
                services.instance(crate::PublicContentSources::default());
                services.routing().api(session::routes).api(routes::api);
                #[cfg(feature = "ui")]
                {
                    services.views().namespace("admin", VIEWS);
                    services.routing().assets("admin", ASSETS).web(ui::routes);
                }
            })
            .await
        })
    }
}
