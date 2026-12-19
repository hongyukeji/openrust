//! OpenRust 官方后台产品：业务页面、管理路由、迁移和嵌入资产。
use openrust::{
    foundation::Application,
    http::HttpFuture,
    routing::{Router, RoutingError},
    support::{ProviderResult, ServiceProvider},
};
use openrust_admin::panel;
#[cfg(feature = "settings")]
mod brand;
#[cfg(feature = "settings")]
mod mail;
#[cfg(feature = "settings")]
pub use mail::send_admin_mail;
#[cfg(feature = "settings")]
mod website;
#[cfg(feature = "settings")]
pub use website::Website;
mod catalog;
#[path = "../database/migrations/2026_12_19_000018_default_admin_organization.rs"]
mod default_organization_migration;
#[path = "../database/migrations/2026_12_19_000015_add_admin_department_management.rs"]
mod department_management_migration;
#[path = "../database/migrations/2026_12_19_000010_add_admin_department_parent.rs"]
mod department_parent_migration;
#[path = "../database/migrations/2026_12_19_000016_add_admin_department_status.rs"]
mod department_status_migration;
mod dictionaries;
#[path = "../database/migrations/2026_12_19_000009_create_admin_dictionaries.rs"]
mod dictionaries_migration;
mod groups;
#[path = "../database/migrations/2026_12_19_000007_create_admin_user_groups.rs"]
mod groups_migration;
mod heartbeat;
mod history;
mod inspection;
mod jobs;
mod media;
#[path = "../database/migrations/2026_12_19_000013_create_admin_media_cleanup.rs"]
mod media_cleanup_migration;
mod media_folders;
#[path = "../database/migrations/2026_12_19_000012_create_admin_media_folders.rs"]
mod media_folders_migration;
#[path = "../database/migrations/2026_12_19_000014_add_admin_media_metadata.rs"]
mod media_metadata_migration;
#[path = "../database/migrations/2026_12_18_000001_create_admin_media.rs"]
mod media_migration;
#[path = "../database/migrations/2026_12_19_000011_create_admin_media_references.rs"]
mod media_references_migration;
mod menus;
#[path = "../database/migrations/2026_12_18_000000_create_admin_tables.rs"]
mod migration;
mod operations;
mod organization;
#[path = "../database/migrations/2026_12_18_000002_create_admin_organization.rs"]
mod organization_migration;
#[path = "../database/migrations/2026_12_19_000017_add_admin_organization_position_status.rs"]
mod organization_position_status_migration;
#[path = "../database/migrations/2026_12_18_000005_create_admin_organizations.rs"]
mod organizations_migration;
mod role_api;
#[path = "../database/migrations/2026_12_18_000006_create_admin_schedule_runs.rs"]
mod runs_migration;
mod scopes;
#[path = "../database/migrations/2026_12_19_000008_create_admin_data_scopes.rs"]
mod scopes_migration;
#[path = "../database/migrations/2026_12_18_000003_create_admin_suspensions.rs"]
mod suspension_migration;
#[path = "../database/migrations/2026_12_18_000004_create_admin_todos.rs"]
mod todos_migration;
#[cfg(feature = "ui")]
mod ui;
mod uploads;
pub struct AdminModuleProvider;

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    let mut providers = openrust_admin::package_providers();
    providers.push(Box::new(AdminModuleProvider));
    providers
}

impl ServiceProvider for AdminModuleProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            heartbeat::register(app).await?;
            self.load_migrations_from(app, dictionaries_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, scopes_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, groups_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, runs_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, migration::ENTRIES).await?;
            self.load_migrations_from(app, media_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, media_references_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, media_folders_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, media_cleanup_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, media_metadata_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, organization_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, suspension_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, todos_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, organizations_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, department_parent_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, department_management_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, department_status_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, organization_position_status_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, default_organization_migration::ENTRIES)
                .await?;
            #[cfg(feature = "settings")]
            brand::boot(app).await?;
            Ok(())
        })
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.register_services(|services| {
                services.routing().api(routes);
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
fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router
        .get("/admin/v1/branding/{record}", media::published)
        .name("admin.branding.image");
    #[cfg(feature = "settings")]
    brand::register_brand(router)?;
    panel::register_resources(router)?;
    router.group_with(panel::api_group(), |router| {
        role_api::routes(router);
        groups::routes(router);
        scopes::routes(router);
        inspection::routes(router);
        catalog::routes(router);
        dictionaries::routes(router);
        media_folders::routes(router);
        media::routes(router);
        organization::routes(router);
        router
            .get("/dashboard", panel::dashboard)
            .name("admin.api.dashboard");
        #[cfg(feature = "settings")]
        router
            .get("/settings", panel::settings_index)
            .name("admin.api.settings");
        #[cfg(feature = "activitylog")]
        router
            .get("/audit", panel::audit_index)
            .name("admin.api.audit")
            .can("admin.audit.view", &[]);
        router.get("/me", panel::me).name("admin.api.me");
        router
            .get("/me/devices", panel::devices)
            .name("admin.api.devices");
        router
            .delete("/me/other-sessions", panel::logout_others)
            .name("admin.api.other-sessions.destroy")
            .middleware_name("throttle:5,1");
        router
            .put("/me/password", panel::password)
            .name("admin.api.password.update")
            .middleware_name("throttle:5,1");
        router
            .get("/me/profile", panel::show)
            .name("admin.api.profile");
        router
            .patch("/me/profile", panel::update)
            .name("admin.api.profile.update");
        router.get("/menus", menus::index).name("admin.api.menus");
        router
            .put("/menus", menus::save)
            .name("admin.api.menus.update")
            .can("admin.menus.manage", &[]);
        Ok(())
    })
}
