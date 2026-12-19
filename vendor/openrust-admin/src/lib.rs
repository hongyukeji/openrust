//! OpenRust 管理资源与管理面板协议。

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
pub mod dictionary;
mod generator;
mod login_code;
pub use categories::Categories;
#[cfg(any(feature = "pulse", feature = "horizon", feature = "telescope"))]
mod monitoring;
mod notifications;
pub use notifications::{AdminRecipient, register_notifications};
mod openapi;
mod page;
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

pub struct AdminServiceProvider;

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(AdminServiceProvider)]
}

impl ServiceProvider for AdminServiceProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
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
                services.routing().api(session::routes);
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
        let labels = openrust::support::facades::App::make::<resource::Registry>()
            .await?
            .permission_labels(&abilities);
        Response::json(
            StatusCode::OK,
            ApiResult::success(
                json!({"id": id,"abilities":abilities,"permission_labels":labels,"manages_scopes":manages_scopes,"password_min":security::current().await?.password_min}),
            ),
        )
    })
}
