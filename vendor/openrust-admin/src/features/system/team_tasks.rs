//! 派发记录只保存在团队表。两个视角分别限定派发人和当前负责人，不查询私人待办。
use crate::role_api::{actor_id, begin_access_change, id};
use openrust::{
    database::{
        Transaction,
        query::{Builder, Values},
    },
    http::{ApiResult, HttpError, HttpFuture, PageMeta, Request, Response, StatusCode},
    notifications::{Notifiable, Notification, NotificationResult, messages::DatabaseMessage},
    routing::Router,
    support::facades::Db,
    time::Timestamp,
};
use serde::Deserialize;
use serde_json::json;

const TABLE: &str = "admin_team_tasks";
const MANAGE: &str = "admin.tasks.dispatch";

pub(crate) fn routes(router: &mut Router) {
    router
        .get("/team-tasks", sent)
        .name("admin.api.team_tasks.sent")
        .can(MANAGE, &[]);
    router
        .get("/team-tasks/members", members)
        .name("admin.api.team_tasks.members")
        .can(MANAGE, &[]);
    router
        .post("/team-tasks", dispatch)
        .name("admin.api.team_tasks.dispatch")
        .can(MANAGE, &[]);
    router
        .patch("/team-tasks/{task}", manage)
        .name("admin.api.team_tasks.manage")
        .can(MANAGE, &[]);
    router
        .get("/me/team-tasks", received)
        .name("admin.api.team_tasks.received");
    router
        .patch("/me/team-tasks/{task}", finish)
        .name("admin.api.team_tasks.finish");
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewTask {
    title: String,
    content: String,
    priority: String,
    assignee_id: i64,
    due_at: i64,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Reassign { revision: i64, assignee_id: i64 },
    Remind { revision: i64 },
    Revoke { revision: i64 },
    Complete { revision: i64, result: String },
}

fn invalid() -> HttpError {
    openrust::abort(422).into()
}

fn page_number(request: &Request) -> Result<u64, HttpError> {
    let Some(page) = request.query(Some("page"))? else {
        return Ok(1);
    };
    page.as_str()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|n| *n > 0)
        .map(u64::from)
        .ok_or_else(invalid)
}

// 用当前任职而不是账号角色名称决定部门边界。只向派发人列出可接收任务的同事。
fn candidates(actor: i64) -> Result<Builder<'static>, HttpError> {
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
    let users = Db::table("users")?
        .r#where("id", "<>", actor)
        .where_in_sub("id", &mut accessible)?
        .where_not_in_sub("id", &mut disabled)?;
    crate::organization::same_department(users, "id", &json!(actor))
}

fn members(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let page = page_number(request)?;
        let mut query = candidates(actor)?;
        if let Some(v) = request.query(Some("name"))?.filter(|v| !v.is_null()) {
            let name = v
                .as_str()
                .map(str::trim)
                .filter(|s| s.chars().count() <= 80)
                .ok_or_else(invalid)?;
            query = query.r#where("name", "like", format!("%{name}%"));
        }
        let total = query.clone_query().count_column("*").await?;
        let mut items = Vec::new();
        for row in query
            .select(["id", "name"])
            .order_by_column("id", "asc")
            .offset((page - 1) * 20)
            .limit(20)
            .get_rows()
            .await?
        {
            items.push(json!({"id":row.try_get::<i64>("id")?,"name":row.try_get::<Option<String>>("name")?}));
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
    })
}

fn sent(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(list(request, true))
}
fn received(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(list(request, false))
}

async fn list(request: &mut Request, outgoing: bool) -> Result<Response, HttpError> {
    let actor = actor_id(request).await?;
    let (owner, peer) = if outgoing {
        ("issuer_id", "assignee_id")
    } else {
        ("assignee_id", "issuer_id")
    };
    let now = Timestamp::now().as_second();
    let page = page_number(request)?;
    let mut query = crate::organization::same_department(
        Db::table(TABLE)?.r#where(owner, "=", actor),
        peer,
        &json!(actor),
    )?;
    if let Some(raw) = request.query(Some(peer))? {
        let value = raw
            .as_str()
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|id| *id > 0)
            .ok_or_else(invalid)?;
        query = query.r#where(peer, "=", value);
    }
    if let Some(raw) = request.query(Some("status"))? {
        query = match raw.as_str() {
            Some("overdue") => query
                .r#where("status", "=", "pending")
                .r#where("due_at", "<", now),
            Some(s @ ("pending" | "done" | "revoked")) => {
                query.r#where("status", "=", s.to_owned())
            }
            _ => return Err(invalid()),
        };
    }
    let total = query.clone_query().count_column("*").await?;
    let rows = query
        .order_by_desc("reminded_at")
        .order_by_desc("id")
        .offset((page - 1) * 20)
        .limit(20)
        .get_rows()
        .await?;
    let mut items = Vec::new();
    for row in rows {
        let status = row.try_get::<String>("status")?;
        let due = row.try_get::<i64>("due_at")?;
        items.push(json!({
            "id":row.try_get::<i64>("id")?,"issuer_id":row.try_get::<i64>("issuer_id")?,
            "assignee_id":row.try_get::<i64>("assignee_id")?,"revision":row.try_get::<i64>("revision")?,
            "title":row.try_get::<String>("title")?,"content":row.try_get::<String>("content")?,
            "priority":row.try_get::<String>("priority")?,"status":status,"due_at":due,
            "reminded_at":row.try_get::<i64>("reminded_at")?,"overdue":status=="pending" && due<now,
            "result":row.try_get::<String>("result")?
        }));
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

async fn verify_peer(tx: &mut Transaction, actor: i64, peer: i64) -> Result<(), HttpError> {
    let mut allowed = candidates(actor)?.select(["id"]);
    if tx
        .table("users")
        .r#where("id", "=", peer)
        .where_in_sub("id", &mut allowed)?
        .lock_for_update()
        .first_row()
        .await?
        .is_none()
    {
        return Err(openrust::abort(403).into());
    }
    Ok(())
}

fn dispatch(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let input: NewTask =
            serde_json::from_value(request.json_field(None).await?.unwrap_or_default())
                .map_err(|_| invalid())?;
        let title = input.title.trim();
        if title.is_empty()
            || title.chars().count() > 160
            || input.content.chars().count() > 20000
            || !matches!(input.priority.as_str(), "normal" | "urgent")
            || input.due_at <= Timestamp::now().as_second()
            || input.due_at > 253402300799
        {
            return Err(invalid());
        }
        let mut tx = begin_access_change().await?;
        verify_peer(&mut tx, actor, input.assignee_id).await?;
        let record = tx
            .table(TABLE)
            .insert_get_id(
                Values::new()
                    .set("title", title)
                    .set("content", input.content)
                    .set("issuer_id", actor)
                    .set("assignee_id", input.assignee_id)
                    .set("due_at", input.due_at)
                    .set("priority", input.priority)
                    .set("status", "pending")
                    .set("revision", 1_i64)
                    .set("result", "")
                    .set("reminded_at", 0_i64),
                "id",
            )
            .await?;
        tx.commit().await?;
        notify(input.assignee_id).await;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo("dispatch", vec![record]));
        Response::json(
            StatusCode::CREATED,
            ApiResult::success(json!({"id":record})),
        )
    })
}

fn manage(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(change(request, true))
}
fn finish(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(change(request, false))
}

async fn change(request: &mut Request, outgoing: bool) -> Result<Response, HttpError> {
    let actor = actor_id(request).await?;
    let record = id(request, "task")?;
    let input: Action = serde_json::from_value(request.json_field(None).await?.unwrap_or_default())
        .map_err(|_| invalid())?;
    if outgoing == matches!(input, Action::Complete { .. }) {
        return Err(openrust::abort(403).into());
    }
    let (owner, peer) = if outgoing {
        ("issuer_id", "assignee_id")
    } else {
        ("assignee_id", "issuer_id")
    };
    let mut tx = begin_access_change().await?;
    let row = tx
        .table(TABLE)
        .r#where("id", "=", record)
        .r#where(owner, "=", actor)
        .lock_for_update()
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    let other = row.try_get::<i64>(peer)?;
    let mut shared = crate::organization::same_department(
        Db::table("users")?.select(["id"]),
        "id",
        &json!(actor),
    )?;
    if !tx
        .table("users")
        .r#where("id", "=", other)
        .where_in_sub("id", &mut shared)?
        .exists()
        .await?
    {
        return Err(HttpError::NotFound);
    }
    let values = Values::new();
    let (revision, action, recipient, patch) = match input {
        Action::Reassign {
            revision,
            assignee_id,
        } => {
            if assignee_id == other {
                return Err(invalid());
            }
            verify_peer(&mut tx, actor, assignee_id).await?;
            (
                revision,
                "reassign",
                Some(assignee_id),
                values
                    .set("assignee_id", assignee_id)
                    .set("reminded_at", 0_i64),
            )
        }
        Action::Revoke { revision } => (revision, "revoke", None, values.set("status", "revoked")),
        Action::Remind { revision } => {
            verify_peer(&mut tx, actor, other).await?;
            (
                revision,
                "remind",
                Some(other),
                values.set("reminded_at", Timestamp::now().as_second()),
            )
        }
        Action::Complete { revision, result } => {
            if result.trim().is_empty() || result.chars().count() > 20000 {
                return Err(invalid());
            }
            (
                revision,
                "complete",
                None,
                values.set("status", "done").set("result", result.trim()),
            )
        }
    };
    if row.try_get::<String>("status")? != "pending" || row.try_get::<i64>("revision")? != revision
    {
        return Err(openrust::abort(409).into());
    }
    tx.table(TABLE)
        .r#where("id", "=", record)
        .update(patch.set("revision", revision + 1))
        .await?;
    tx.commit().await?;
    if let Some(user) = recipient {
        notify(user).await;
    }
    #[cfg(feature = "activitylog")]
    request
        .parts_mut()
        .extensions
        .insert(crate::panel::ActionInfo(action, vec![record]));
    Ok(Response::no_content())
}

// 站内提醒只是提示。真实内容和催办时间保存在受权限保护的任务中，改派后旧消息不能泄漏正文。
struct Reminder;

impl Notification for Reminder {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["database".into()])
    }
    fn to_database(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage {
            kind: Some("admin.task.reminder".into()),
            data: json!({"title":"团队待办提醒","body":"请进入团队待办查看当前分配给你的任务。"}),
            read_at: None,
        }))
    }
}

async fn notify(member: i64) {
    if crate::AdminRecipient(member)
        .notify(&Reminder)
        .await
        .is_err()
    {
        openrust::report(std::io::Error::other(
            "团队待办已保存，附加站内提醒发送失败",
        ));
    }
}
