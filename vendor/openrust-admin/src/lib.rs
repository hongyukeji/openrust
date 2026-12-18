//! OpenRust 管理资源与可选管理界面。

use openrust::{
    foundation::Application,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteGroup, Router, RoutingError},
    support::{ProviderResult, ServiceProvider},
};
use serde_json::json;

#[cfg(feature = "activitylog")]
mod audit;
mod categories;
mod generator;
pub use categories::Categories;
mod inspection;
mod media;
#[path = "../database/migrations/2026_12_18_000001_create_admin_media.rs"]
mod media_migration;
mod menus;
#[cfg(any(feature = "pulse", feature = "horizon", feature = "telescope"))]
mod monitoring;
mod notifications;
mod operations;
pub use notifications::{AdminRecipient, register_notifications};
#[path = "../database/migrations/2026_12_18_000000_create_admin_tables.rs"]
mod migration;
mod openapi;
mod page;
pub use page::{Block, Page, register_page};
pub mod organization;
#[path = "../database/migrations/2026_12_18_000002_create_admin_organization.rs"]
mod organization_migration;
#[path = "../database/migrations/2026_12_18_000005_create_admin_organizations.rs"]
mod organizations_migration;
mod profile;
mod relation;
pub use relation::BelongsTo;
mod resource;
mod role_api;
mod roles;
mod session;
#[cfg(feature = "settings")]
mod settings;
#[path = "../database/migrations/2026_12_18_000003_create_admin_suspensions.rs"]
mod suspension_migration;
#[cfg(feature = "settings")]
pub use settings::{SettingsPage, register_settings};
#[cfg(feature = "ui")]
mod ui;
pub use resource::{Action, Field, FieldType, Operation, Resource, register};
mod todos;
pub use todos::PersonalTodos;
#[path = "../database/migrations/2026_12_18_000004_create_admin_todos.rs"]
mod todos_migration;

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

pub struct AdminServiceProvider;

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(AdminServiceProvider)]
}

impl ServiceProvider for AdminServiceProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.load_migrations_from(app, migration::ENTRIES).await?;
            self.load_migrations_from(app, media_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, organization_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, suspension_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, todos_migration::ENTRIES)
                .await?;
            self.load_migrations_from(app, organizations_migration::ENTRIES)
                .await?;
            #[cfg(feature = "settings")]
            settings::boot(app).await?;
            self.commands(app, roles::commands);
            self.commands(app, openapi::commands);
            self.commands(app, generator::commands);
            roles::register(app).await
        })
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.register_services(|services| {
                services.instance(resource::Registry::default());
                services.routing().api(routes).api(session::routes);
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

fn web_group() -> RouteGroup {
    let group = RouteGroup::new().prefix("admin/v1").middleware_name("web");
    #[cfg(feature = "activitylog")]
    let group = group.middleware(audit::Audit);
    group
}

fn api_group() -> RouteGroup {
    web_group()
        .middleware_name("auth")
        .middleware_name("auth.session")
        .middleware_name("can:admin.access")
        .middleware(session::CheckSuspension)
}

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    #[cfg(feature = "settings")]
    settings::register_brand(router)?;
    let mut resources: Vec<_> = __inventory::iter::<Registration>.into_iter().collect();
    resources.sort_by_key(|entry| entry.0);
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
    router.group_with(api_group(), |router| {
        role_api::routes(router);
        inspection::routes(router);
        media::routes(router);
        organization::routes(router);
        router
            .get("/dashboard", resource::dashboard)
            .name("admin.api.dashboard");
        #[cfg(feature = "settings")]
        router
            .get("/settings", settings::index)
            .name("admin.api.settings");
        #[cfg(feature = "activitylog")]
        router
            .get("/audit", audit::index)
            .name("admin.api.audit")
            .can("admin.audit.view", &[]);
        router.get("/me", me).name("admin.api.me");
        router
            .delete("/me/other-sessions", profile::logout_others)
            .name("admin.api.other-sessions.destroy")
            .middleware_name("throttle:5,1");
        router
            .put("/me/password", profile::password)
            .name("admin.api.password.update")
            .middleware_name("throttle:5,1");
        router
            .get("/me/profile", profile::show)
            .name("admin.api.profile");
        router
            .patch("/me/profile", profile::update)
            .name("admin.api.profile.update");
        router.get("/menus", menus::index).name("admin.api.menus");
        router
            .put("/menus", menus::save)
            .name("admin.api.menus.update")
            .can("admin.menus.manage", &[]);
        Ok(())
    })
}

fn me(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let Some((id, _)) = openrust::auth::user_id(request).await? else {
            return Err(openrust::auth::unauthenticated().into());
        };
        let abilities = resource::abilities(request).await?;
        let labels = openrust::support::facades::App::make::<resource::Registry>()
            .await?
            .permission_labels(&abilities);
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"id": id,"abilities":abilities,"permission_labels":labels})),
        )
    })
}
