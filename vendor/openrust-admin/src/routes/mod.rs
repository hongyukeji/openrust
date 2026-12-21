#[cfg(feature = "activitylog")]
use crate::audit;
use crate::{
    __inventory, Registration, Resource, dictionaries, groups, inspection, media, media_folders,
    organization, organization_api,
    panel::{self, catalog, menus},
    permissions, profile, register, register_notifications, resources, role_api, scopes, security,
    session, todos,
};
#[cfg(feature = "settings")]
use crate::{brand, maintenance};
use openrust::{
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteGroup, Router, RoutingError},
};
use serde_json::json;
pub(crate) fn api(router: &mut Router) -> Result<(), RoutingError> {
    router
        .get("/admin/v1/branding/{record}", media::published)
        .name("admin.branding.image");
    #[cfg(feature = "settings")]
    brand::register_brand(router)?;
    panel::register_resources(router)?;
    crate::message_templates::deliveries::register()?;
    router.group_with(panel::api_group(), |router| {
        role_api::routes(router);
        permissions::routes(router);
        groups::routes(router);
        scopes::routes(router);
        inspection::routes(router);
        catalog::routes(router);
        #[cfg(feature = "excel")]
        router
            .get("/transfers", crate::resources::excel::transfers::history)
            .name("admin.api.transfers.index")
            .can("admin.access", &[]);
        dictionaries::routes(router);
        media_folders::routes(router);
        media::routes(router);
        organization_api::routes(router);
        crate::team_tasks::routes(router);
        crate::announcements::routes(router);
        crate::message_templates::routes(router);
        router
            .get("/dashboard", panel::dashboard)
            .name("admin.api.dashboard");
        #[cfg(feature = "settings")]
        router
            .get("/settings", panel::settings_index)
            .name("admin.api.settings");
        #[cfg(feature = "activitylog")]
        router
            .get("/audit/risks", audit::risks::index)
            .name("admin.api.audit.risks")
            .can("admin.audit.view", &[]);
        #[cfg(feature = "activitylog")]
        router
            .post("/audit/risks/{record}", audit::risks::respond)
            .name("admin.api.audit.respond")
            .can("admin.audit.view", &[])
            .can("admin.audit.respond", &[]);
        #[cfg(feature = "activitylog")]
        router
            .get("/audit", panel::audit_index)
            .name("admin.api.audit")
            .can("admin.audit.view", &[]);
        #[cfg(all(feature = "activitylog", feature = "excel"))]
        router
            .post("/audit/export", audit::export)
            .name("admin.api.audit.export")
            .can("admin.audit.view", &[])
            .can("admin.audit.export", &[]);
        #[cfg(feature = "activitylog")]
        router
            .get("/me/activity", audit::personal)
            .name("admin.api.me.activity");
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

pub(crate) fn web_group() -> RouteGroup {
    let group = RouteGroup::new().prefix("admin/v1").middleware_name("web");
    #[cfg(feature = "activitylog")]
    let group = group.middleware(audit::Audit);
    group
}

#[cfg(feature = "sanctum")]
pub(crate) mod token;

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
    resources::register_hooks()
}

pub fn me(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let Some((id, _)) = openrust::auth::user_id(request).await? else {
            return Err(openrust::auth::unauthenticated().into());
        };
        let abilities = resources::abilities(request).await?;
        let manages_scopes = organization::manages_scopes(&id, &abilities).await?;
        let policy = security::current().await?;
        let labels = openrust::support::facades::App::make::<resources::Registry>()
            .await?
            .permission_labels(&abilities)?;
        Response::json(
            StatusCode::OK,
            ApiResult::success(
                json!({"id": id,"abilities":abilities,"permission_labels":labels,"personal_activity":cfg!(feature = "activitylog"),"manages_scopes":manages_scopes,"password_min":policy.password_min,"password_composition":policy.password_composition}),
            ),
        )
    })
}
