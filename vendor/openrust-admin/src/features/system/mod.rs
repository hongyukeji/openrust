pub(crate) mod announcements;
#[cfg(feature = "settings")]
pub(crate) mod brand;
pub(crate) mod dictionaries;
pub mod dictionary;
#[cfg(feature = "settings")]
pub(crate) mod mail;
#[cfg(feature = "settings")]
pub(crate) mod maintenance;
pub(crate) mod media;
pub(crate) mod media_folders;
pub(crate) mod message_templates;
pub(crate) mod notifications;
#[cfg(feature = "settings")]
pub(crate) mod settings;
#[cfg(all(feature = "sms", feature = "settings"))]
pub(crate) mod sms;
pub(crate) mod team_tasks;
pub(crate) mod todos;
pub(crate) mod uploads;
#[cfg(feature = "settings")]
pub(crate) mod website;

use openrust::{
    database::query::Builder,
    http::{HttpError, Request},
    support::facades::Db,
};

fn page_number(request: &Request) -> Result<u64, HttpError> {
    let Some(page) = request.query(Some("page"))? else {
        return Ok(1);
    };
    page.as_str()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|n| *n > 0)
        .map(u64::from)
        .ok_or_else(|| openrust::abort(422).into())
}

// 团队待办和公告共用准入条件。多角色、多任职只计一个账号。
pub(super) fn active_members() -> Result<Builder<'static>, HttpError> {
    let mut accessible = Db::table("admin_role_users")?
        .join_columns(
            "admin_role_permissions",
            "admin_role_users.role_id",
            "=",
            "admin_role_permissions.role_id",
        )
        .select(["admin_role_users.user_id"])
        .r#where("admin_role_permissions.ability", "=", "admin.access");
    let mut disabled = Db::table("admin_suspensions")?.select(["user_id"]);
    Ok(Db::table("users")?
        .where_in_sub("id", &mut accessible)?
        .where_not_in_sub("id", &mut disabled)?)
}
