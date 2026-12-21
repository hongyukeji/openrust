//! 标准页面目录只负责绑定当前会话已获准使用的入口，资源数据仍由原路由鉴权。
use crate::panel::{abilities, visible};
use openrust::{
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

#[derive(Deserialize)]
struct Group {
    name: [String; 3],
    sections: Vec<Section>,
}
#[derive(Deserialize)]
struct Section {
    name: [String; 3],
    pages: Vec<Page>,
}
#[derive(Deserialize)]
struct Page {
    id: String,
    keys: Vec<String>,
    name: [String; 3],
    kind: String,
    fields: Vec<String>,
    filters: Vec<String>,
    actions: Vec<String>,
}
static GROUPS: LazyLock<Vec<Group>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../resources/pages.json")).expect("后台页面清单无效")
});

pub(crate) fn routes(router: &mut Router) {
    router
        .get("/dashboard/pages", index)
        .name("admin.api.dashboard.pages")
        .can("admin.menus.manage", &[]);
    router
        .get("/dashboard/pages/{page}", index)
        .name("admin.api.dashboard.page")
        .can("admin.menus.manage", &[]);
}

// 菜单编辑和页面目录共用权限投影。派生页面的键和默认名称来自同一份清单。
pub(super) async fn entries(request: &mut Request) -> Result<BTreeMap<String, String>, HttpError> {
    let grants = abilities(request).await?;
    let mut items = visible(request).await?;
    let mut allowed = BTreeSet::<String>::new();
    #[cfg(feature = "excel")]
    if !crate::resources::excel::transfers::permitted(&grants)
        .await?
        .is_empty()
    {
        allowed.insert("transfers".to_owned());
    }
    if let Some((actor, _)) = openrust::auth::user_id(request).await?
        && crate::organization::manages_scopes(&actor, &grants).await?
    {
        allowed.insert("@scopes".into());
    }
    for (ability, keys) in [
        ("admin.users.manage", &["@members", "@groups"][..]),
        ("admin.roles.manage", &["@permissions"]),
        ("admin.access", &["team-tasks"]),
        ("admin.announcements.manage", &["announcements"]),
        ("admin.messages.manage", &["message-templates"]),
        ("admin.messages.dispatch", &["send-message", "deliveries"]),
        (
            "admin.dictionaries.manage",
            &["@dictionary-types", "@dictionary-items"],
        ),
        ("admin.settings.website.view", &["@website"]),
        ("admin.settings.ui_uploads.view", &["@uploads"]),
        ("admin.settings.ui_mail.view", &["@mail"]),
        ("admin.settings.ui_sms.view", &["@mail"]),
        ("admin.settings.ui_security.view", &["@security"]),
        (
            "admin.organization.manage",
            &["@companies", "@positions", "@assignments"],
        ),
        ("admin.system.view", &["@system", "@cache", "@health"]),
        ("admin.generator.view", &["@generator"]),
        ("admin.schema.view", &["@schema"]),
        ("admin.routes.view", &["@routes"]),
        ("admin.docs.view", &["@api-docs"]),
        ("admin.console.view", &["@api-console"]),
        ("admin.packages.view", &["@packages"]),
        ("admin.queue.view", &["@queue"]),
        ("admin.failures.view", &["@failures"]),
        ("admin.batches.view", &["@batches"]),
        ("admin.schedule.view", &["@schedule"]),
    ] {
        if grants.iter().any(|g| g == ability) {
            allowed.extend(keys.iter().map(|k| k.to_string()));
        }
    }
    if !grants.iter().any(|g| g == "admin.roles.manage") {
        items.remove("roles");
    }
    if items.contains_key("settings") {
        allowed.insert("@parameters".into());
        #[cfg(feature = "settings")]
        if crate::settings::visible(request)
            .await?
            .iter()
            .any(|g| g.get("switches").is_some())
        {
            allowed.insert("@features".into());
        }
    }
    if !grants.iter().any(|g| {
        g.starts_with("admin.settings.")
            && g.ends_with(".view")
            && !matches!(
                g.split('.').nth(2),
                Some("website" | "ui_security" | "ui_uploads" | "ui_mail" | "ui_sms")
            )
    }) {
        items.remove("settings");
    }
    if items.contains_key("audit") {
        allowed.extend(["@logins".into(), "@risks".into()]);
        if grants
            .iter()
            .any(|ability| ability == "admin.exceptions.view")
        {
            allowed.insert("@exceptions".into());
        }
    }
    if ["admin.users.manage", "admin.sessions.view"]
        .iter()
        .all(|name| grants.iter().any(|ability| ability == name))
    {
        allowed.insert("@member-sessions".into());
    }
    for page in GROUPS
        .iter()
        .flat_map(|g| &g.sections)
        .flat_map(|s| &s.pages)
    {
        for key in &page.keys {
            if allowed.contains(key) {
                items.insert(key.clone(), page.name[0].clone());
            }
        }
    }
    Ok(items)
}

fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut allowed: BTreeSet<_> = entries(request).await?.into_keys().collect();
        allowed.extend([String::new(), "@overview".into()]);
        let selected = request.route("page");
        let mut items = Vec::new();
        for group in GROUPS.iter() {
            for section in &group.sections {
                for page in &section.pages {
                    if selected.is_some_and(|id| id != page.id) {
                        continue;
                    }
                    let target = page.keys.iter().find(|k| allowed.contains(*k));
                    let item = json!({"id":page.id,"name":page.name,"group":group.name,"section":section.name,
                        "kind":page.kind,"fields":page.fields,"filters":page.filters,"actions":page.actions,
                        "target":target,"connected":target.is_some(),"tab":format!("page-{}",page.id)});
                    if selected.is_some() {
                        return Response::json(StatusCode::OK, ApiResult::success(item));
                    }
                    items.push(item);
                }
            }
        }
        if selected.is_some() {
            return Err(HttpError::NotFound);
        }
        Response::json(StatusCode::OK, ApiResult::success(items))
    })
}
