//! OpenRust Admin：声明式业务资源、管理 API、后台页面和安装迁移。

use openrust::{
    database::migrations::Migrator,
    foundation::Application,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteGroup, Router, RoutingError},
    support::{ProviderResult, ServiceProvider},
};
use serde_json::json;

#[cfg(feature = "activitylog")]
mod audit;
mod categories;
pub mod dictionary;
mod generator;
mod login_code;
pub use categories::Categories;
#[cfg(any(feature = "pulse", feature = "horizon", feature = "telescope"))]
mod monitoring;
mod notifications;
#[path = "../database/migrations/2026_12_19_000019_ensure_admin_notifications.rs"]
mod notifications_migration;
pub use notifications::{AdminRecipient, register_notifications};
mod openapi;
mod page;
mod permissions;
pub use page::{Block, Page, register_page};
pub mod organization;
mod profile;
mod relation;
pub use relation::BelongsTo;
mod resource;
mod roles;
pub mod security;
mod session;
#[cfg(feature = "settings")]
mod settings;
#[cfg(feature = "settings")]
pub use settings::{SettingsPage, register_settings};

pub use resource::{Action, Field, FieldType, Operation, Resource, register};
#[cfg(feature = "settings")]
mod maintenance;
mod todos;
pub use todos::PersonalTodos;

/// 管理面板装配接口。业务资源只需使用包根的 Resource 和注册宏。
pub mod panel {
    #[cfg(feature = "activitylog")]
    pub use super::audit::{
        ActionInfo, OperationResults, ScopeInfo, index as audit_index, latest_logins,
    };
    pub use super::profile::{
        devices, editable, logout_others, password, password_path, show, update,
    };
    #[cfg(feature = "excel")]
    pub use super::resource::excel::download;
    pub use super::resource::{
        Registry, abilities, bulk_ids, dashboard, pagination, valid_path, visible,
    };
    pub use super::roles::new_user_values;
    pub use super::session::{allowed, login_fields};
    #[cfg(feature = "settings")]
    pub use super::settings::index as settings_index;
    pub use super::{api_group, me, register_resources};
}

#[doc(hidden)]
pub use openrust::foundation::starter::__inventory;
#[doc(hidden)]
pub struct Registration(
    pub &'static str,
    pub fn(&mut Router) -> Result<(), RoutingError>,
);
__inventory::collect!(Registration);

/// 将应用资源交给后台 Provider 在登记 API 路由时装配。
#[macro_export]
macro_rules! register_resource {
    ($resource:ty) => {
        $crate::__inventory::submit! {
            $crate::Registration(<$resource as $crate::Resource>::PATH, $crate::register::<$resource>)
        }
    };
}

#[cfg(feature = "settings")]
mod brand;
#[cfg(feature = "settings")]
mod mail;
#[cfg(all(feature = "sms", feature = "settings"))]
mod sms;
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
#[path = "../database/migrations/2026_12_19_000020_unique_admin_department_siblings.rs"]
mod department_siblings_migration;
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
#[path = "../database/migrations/2026_12_19_000025_add_admin_media_disk.rs"]
mod media_disk_migration;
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
mod organization_api;
#[path = "../database/migrations/2026_12_19_000022_add_admin_organization_leader.rs"]
mod organization_leader_migration;
#[path = "../database/migrations/2026_12_18_000002_create_admin_organization.rs"]
mod organization_migration;
#[path = "../database/migrations/2026_12_19_000017_add_admin_organization_position_status.rs"]
mod organization_position_status_migration;
#[path = "../database/migrations/2026_12_18_000005_create_admin_organizations.rs"]
mod organizations_migration;
#[path = "../database/migrations/2026_12_19_000021_add_admin_position_codes.rs"]
mod position_codes_migration;
#[path = "../database/migrations/2026_12_19_000023_add_admin_primary_assignment.rs"]
mod primary_assignment_migration;
mod role_api;
#[path = "../database/migrations/2026_12_19_000024_add_admin_role_details.rs"]
mod role_details_migration;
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
            self.commands(app, roles::commands);
            self.commands(app, openapi::commands);
            self.commands(app, generator::commands);
            roles::register(app).await?;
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
            self.load_migrations_from(app, department_siblings_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, position_codes_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, organization_leader_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, primary_assignment_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, role_details_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, media_disk_migration::ENTRIES)
                .await?;
            // 宿主已用 make:notifications-table 生成迁移时，沿用其时间戳和表定义。
            let host_notifications = app
                .make::<Migrator>()
                .await?
                .application_entries()
                .any(|entry| entry.path.ends_with("_create_notifications_table.rs"));
            self.load_conditional_package_migrations(
                app,
                notifications_migration::ENTRIES,
                !host_notifications,
            )
            .await?;
            #[cfg(feature = "settings")]
            brand::boot(app).await?;
            Ok(())
        })
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.register_services(|services| {
                services.instance(resource::Registry::default());
                services.routing().api(session::routes).api(routes);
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
        permissions::routes(router);
        groups::routes(router);
        scopes::routes(router);
        inspection::routes(router);
        catalog::routes(router);
        dictionaries::routes(router);
        media_folders::routes(router);
        media::routes(router);
        organization_api::routes(router);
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
        // 所有复核操作者密码的入口共享限额，避免切换入口绕过限制。
        let proof_limit = "throttle:5,1,admin-password-proof";
        #[cfg(feature = "settings")]
        maintenance::routes(router, proof_limit);
        router
            .get("/roles/members/{user}/password", profile::password_review)
            .name("admin.api.members.password.review")
            .can("admin.users.manage", &[])
            .can("admin.users.reset_password", &[]);
        router
            .put("/roles/members/{user}/password", profile::reset_password)
            .name("admin.api.members.password.reset")
            .can("admin.users.manage", &[])
            .can("admin.users.reset_password", &[])
            .middleware_name(proof_limit);
        router
            .get("/roles/members/{user}/devices", profile::member_devices)
            .name("admin.api.members.devices")
            .can("admin.users.manage", &[]);
        router
            .delete(
                "/roles/members/{user}/devices",
                profile::revoke_member_devices,
            )
            .name("admin.api.members.devices.destroy")
            .can("admin.users.manage", &[])
            .middleware_name(proof_limit);
        router
            .delete("/me/devices", profile::logout_device)
            .name("admin.api.devices.destroy")
            .middleware_name(proof_limit);
        router
            .delete("/me/other-sessions", panel::logout_others)
            .name("admin.api.other-sessions.destroy")
            .middleware_name(proof_limit);
        router
            .put("/me/password", panel::password)
            .name("admin.api.password.update")
            .middleware_name(proof_limit);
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

fn web_group() -> RouteGroup {
    let group = RouteGroup::new().prefix("admin/v1").middleware_name("web");
    #[cfg(feature = "activitylog")]
    let group = group.middleware(audit::Audit);
    group
}

pub fn api_group() -> RouteGroup {
    web_group()
        .middleware_name("auth")
        .middleware_name("auth.session")
        .middleware_name("can:admin.access")
        .middleware(session::CheckSuspension)
}

pub fn register_resources(router: &mut Router) -> Result<(), RoutingError> {
    let mut resources: Vec<_> = __inventory::iter::<Registration>.into_iter().collect();
    resources.sort_by_key(|entry| entry.0);
    if !resources.iter().any(|entry| entry.0 == "notifications") {
        register_notifications(router)?;
    }
    if !resources
        .iter()
        .any(|entry| entry.0 == todos::BuiltinTodos::PATH)
        && openrust::support::facades::Config::get("admin.personal_todos")? != Some(json!(false))
    {
        register::<todos::BuiltinTodos>(router)?;
    }
    for Registration(_, register) in resources {
        register(router)?;
    }
    Ok(())
}

pub fn me(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let Some((id, _)) = openrust::auth::user_id(request).await? else {
            return Err(openrust::auth::unauthenticated().into());
        };
        let abilities = resource::abilities(request).await?;
        let manages_scopes = organization::manages_scopes(&id, &abilities).await?;
        let policy = security::current().await?;
        let labels = openrust::support::facades::App::make::<resource::Registry>()
            .await?
            .permission_labels(&abilities);
        Response::json(
            StatusCode::OK,
            ApiResult::success(
                json!({"id": id,"abilities":abilities,"permission_labels":labels,"manages_scopes":manages_scopes,"password_min":policy.password_min,"password_composition":policy.password_composition}),
            ),
        )
    })
}
