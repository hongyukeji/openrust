//! 公告只在工作台按有效期读取。发布保存接收快照，撤回不删除正文和历史。
use super::{active_members, page_number};
use crate::role_api::{actor_id, begin_access_change, id};
use openrust::{
    database::query::{Builder, Values},
    http::{ApiResult, HttpError, HttpFuture, PageMeta, Request, Response, StatusCode},
    routing::Router,
    support::facades::Db,
    time::Timestamp,
};
use serde::Deserialize;
use serde_json::json;
const TABLE: &str = "admin_announcements";
const READERS: &str = "admin_announcement_recipients";
const MANAGE: &str = "admin.announcements.manage";

pub(crate) fn routes(router: &mut Router) {
    router
        .get("/announcements", history)
        .name("admin.api.announcements.history")
        .can(MANAGE, &[]);
    router
        .get("/announcements/departments", departments)
        .name("admin.api.announcements.departments")
        .can(MANAGE, &[]);
    router
        .post("/announcements", create)
        .name("admin.api.announcements.create")
        .can(MANAGE, &[]);
    router
        .get("/announcements/{announcement}/audience", preview)
        .name("admin.api.announcements.preview")
        .can(MANAGE, &[]);
    router
        .patch("/announcements/{announcement}", update)
        .name("admin.api.announcements.change")
        .can(MANAGE, &[]);
    router
        .get("/me/announcements", feed)
        .name("admin.api.announcements.feed");
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    title: String,
    content: String,
    department_id: i64,
    pinned: bool,
    starts_at: i64,
    expires_at: i64,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Edit { revision: i64, draft: Draft },
    Publish { revision: i64, count: i64 },
    Withdraw { revision: i64 },
}
fn invalid() -> HttpError {
    openrust::abort(422).into()
}
fn conflict() -> HttpError {
    openrust::abort(409).into()
}

fn assignments(actor: i64) -> Result<Builder<'static>, HttpError> {
    Ok(Db::table("admin_assignments")?
        .select(["department_id"])
        .r#where("user_id", "=", actor))
}
async fn global(request: &mut Request) -> Result<bool, HttpError> {
    Ok(crate::panel::abilities(request)
        .await?
        .iter()
        .any(|k| k == "admin.announcements.all"))
}
fn options(q: Builder<'_>, actor: i64, all: bool) -> Result<Builder<'_>, HttpError> {
    let q = q.r#where("enabled", "=", 1_i64);
    if all {
        Ok(q)
    } else {
        Ok(q.where_in_sub("id", &mut assignments(actor)?)?)
    }
}

fn departments(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let all = global(request).await?;
        let mut items = Vec::new();
        if all {
            items.push(json!({"id":0,"name":""}));
        }
        for row in options(Db::table("admin_departments")?, actor, all)?
            .order_by("id")
            .get_rows()
            .await?
        {
            items.push(
                json!({"id":row.try_get::<i64>("id")?,"name":row.try_get::<String>("name")?}),
            );
        }
        Response::json(StatusCode::OK, ApiResult::success(items))
    })
}

async fn target(
    q: Builder<'_>,
    actor: i64,
    all: bool,
    department: i64,
) -> Result<String, HttpError> {
    if department == 0 && all {
        return Ok(String::new());
    }
    let row = options(q, actor, all)?
        .r#where("id", "=", department)
        .first_row()
        .await?
        .ok_or_else(|| openrust::abort(403))?;
    Ok(row.try_get("name")?)
}
fn audience(department: i64) -> Result<Builder<'static>, HttpError> {
    let users = active_members()?;
    if department == 0 {
        return Ok(users);
    }
    let mut peers = Db::table("admin_assignments")?.select(["user_id"]).r#where(
        "department_id",
        "=",
        department,
    );
    Ok(users.where_in_sub("id", &mut peers)?)
}

impl Draft {
    async fn values(self, q: Builder<'_>, actor: i64, all: bool) -> Result<Values, HttpError> {
        let title = self.title.trim();
        let content = self.content.trim();
        if title.is_empty()
            || title.chars().count() > 160
            || content.is_empty()
            || content.chars().count() > 20000
            || self.starts_at < 0
            || self.expires_at <= self.starts_at.max(Timestamp::now().as_second())
            || self.expires_at > 253402300799
        {
            return Err(invalid());
        }
        let name = target(q, actor, all, self.department_id).await?;
        Ok(Values::new()
            .set("title", title)
            .set("content", content)
            .set("department_id", self.department_id)
            .set("department_name", name)
            .set("pinned", i64::from(self.pinned))
            .set("starts_at", self.starts_at)
            .set("expires_at", self.expires_at))
    }
}
fn create(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let draft: Draft =
            serde_json::from_value(request.json_field(None).await?.unwrap_or_default())
                .map_err(|_| invalid())?;
        let values = draft
            .values(
                Db::table("admin_departments")?,
                actor,
                global(request).await?,
            )
            .await?;
        let record = Db::table(TABLE)?
            .insert_get_id(
                values
                    .set("issuer_id", actor)
                    .set("status", "draft")
                    .set("revision", 1_i64)
                    .set("recipient_count", 0_i64)
                    .set("published_at", 0_i64)
                    .set("withdrawn_at", 0_i64),
                "id",
            )
            .await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo("create", vec![record]));
        Response::json(
            StatusCode::CREATED,
            ApiResult::success(json!({"id":record})),
        )
    })
}

fn preview(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let record = id(request, "announcement")?;
        let row = Db::table(TABLE)?
            .r#where("id", "=", record)
            .r#where("issuer_id", "=", actor)
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        if row.try_get::<String>("status")? != "draft" {
            return Err(conflict());
        }
        let department = row.try_get::<i64>("department_id")?;
        let name = target(
            Db::table("admin_departments")?,
            actor,
            global(request).await?,
            department,
        )
        .await?;
        if name != row.try_get::<String>("department_name")? {
            return Err(conflict());
        }
        let mut people = audience(department)?;
        let count = people.clone_query().count_column("*").await?;
        let mut sample = Vec::new();
        for person in people
            .select(["id", "name"])
            .order_by("id")
            .limit(10)
            .get_rows()
            .await?
        {
            sample.push(json!({"id":person.try_get::<i64>("id")?,"name":person.try_get::<Option<String>>("name")?}));
        }
        Response::json(
            StatusCode::OK,
            ApiResult::success(
                json!({"count":count,"sample":sample,"revision":row.try_get::<i64>("revision")?}),
            ),
        )
    })
}

fn update(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let record = id(request, "announcement")?;
        let action: Change =
            serde_json::from_value(request.json_field(None).await?.unwrap_or_default())
                .map_err(|_| invalid())?;
        let all = global(request).await?;
        let mut tx = begin_access_change().await?;
        let row = tx
            .table(TABLE)
            .r#where("id", "=", record)
            .r#where("issuer_id", "=", actor)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        let state = row.try_get::<String>("status")?;
        let saved = row.try_get::<i64>("revision")?;
        let now = Timestamp::now().as_second();
        let (_event, values) = match action {
            Change::Edit { revision, draft } if revision == saved && state == "draft" => (
                "edit",
                draft
                    .values(tx.table("admin_departments").lock_for_update(), actor, all)
                    .await?,
            ),
            Change::Withdraw { revision } if revision == saved && state == "published" => (
                "withdraw",
                Values::new()
                    .set("status", "withdrawn")
                    .set("withdrawn_at", now),
            ),
            Change::Publish { revision, count } if revision == saved && state == "draft" => {
                let department = row.try_get::<i64>("department_id")?;
                if target(
                    tx.table("admin_departments").lock_for_update(),
                    actor,
                    all,
                    department,
                )
                .await?
                    != row.try_get::<String>("department_name")?
                {
                    return Err(conflict());
                }
                if count <= 0 || row.try_get::<i64>("expires_at")? <= now {
                    return Err(invalid());
                }
                // 接收行和状态一起提交。人数变化需要重新预览，失败时整批回滚。
                let source = audience(department)?
                    .select(["id"])
                    .select_raw("?", vec![record.into()]);
                let inserted = tx
                    .table(READERS)
                    .insert_using(["user_id", "announcement_id"], source)
                    .await?;
                if inserted != count as u64 {
                    return Err(conflict());
                }
                (
                    "publish",
                    Values::new()
                        .set("status", "published")
                        .set("published_at", now)
                        .set("starts_at", row.try_get::<i64>("starts_at")?.max(now))
                        .set("recipient_count", count),
                )
            }
            _ => return Err(conflict()),
        };
        tx.table(TABLE)
            .r#where("id", "=", record)
            .update(values.set("revision", saved + 1))
            .await?;
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo(_event, vec![record]));
        Ok(Response::no_content())
    })
}

fn history(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(list(request, true))
}
fn feed(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(list(request, false))
}
async fn list(request: &mut Request, management: bool) -> Result<Response, HttpError> {
    let actor = actor_id(request).await?;
    let page = page_number(request)?;
    let now = Timestamp::now().as_second();
    let mut query = Db::table(TABLE)?;
    if management {
        query = query.r#where("issuer_id", "=", actor);
        if let Some(status) = request.query(Some("status"))? {
            let Some(s @ ("draft" | "published" | "withdrawn")) = status.as_str() else {
                return Err(invalid());
            };
            query = query.r#where("status", "=", s.to_owned());
        }
        for (key, op) in [("from", ">="), ("until", "<")] {
            if let Some(value) = request.query(Some(key))? {
                let time = value
                    .as_str()
                    .and_then(|v| v.parse::<i64>().ok())
                    .filter(|t| *t >= 0)
                    .ok_or_else(invalid)?;
                query = query.r#where("starts_at", op, time);
            }
        }
    } else {
        // 发布后新入职的人不会补收。离开部门后，旧快照不能单独授权。
        let mut received = Db::table(READERS)?
            .select(["announcement_id"])
            .r#where("user_id", "=", actor);
        let mut current = options(Db::table("admin_departments")?, actor, false)?.select(["id"]);
        let mut allowed = Db::table(TABLE)?
            .select(["id"])
            .r#where("department_id", "=", 0_i64)
            .or_where_in_sub("department_id", &mut current)?;
        query = query
            .where_in_sub("id", &mut received)?
            .where_in_sub("id", &mut allowed)?
            .r#where("status", "=", "published")
            .r#where("starts_at", "<=", now)
            .r#where("expires_at", ">", now)
            .order_by_desc("pinned");
    }
    let total = query.clone_query().count_column("*").await?;
    let mut items = Vec::new();
    for row in query
        .order_by_desc("starts_at")
        .order_by_desc("id")
        .offset((page - 1) * 20)
        .limit(20)
        .get_rows()
        .await?
    {
        let mut data = json!({"id":row.try_get::<i64>("id")?,"title":row.try_get::<String>("title")?,"content":row.try_get::<String>("content")?,
            "pinned":row.try_get::<i64>("pinned")?!=0,"starts_at":row.try_get::<i64>("starts_at")?,"expires_at":row.try_get::<i64>("expires_at")?,
            "published_at":row.try_get::<i64>("published_at")?});
        if management {
            data["department_id"] = json!(row.try_get::<i64>("department_id")?);
            data["department_name"] = json!(row.try_get::<String>("department_name")?);
            data["status"] = json!(row.try_get::<String>("status")?);
            data["revision"] = json!(row.try_get::<i64>("revision")?);
            data["withdrawn_at"] = json!(row.try_get::<i64>("withdrawn_at")?);
            data["recipient_count"] = json!(row.try_get::<i64>("recipient_count")?);
        }
        items.push(data);
    }
    Response::json(
        StatusCode::OK,
        ApiResult::success(items).with_meta(PageMeta {
            page,
            per_page: 20,
            total,
            total_pages: total.div_ceil(20),
        }),
    )
}
