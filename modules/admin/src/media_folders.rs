//! 媒体目录只组织附件元数据，移动不修改存储键、所有者或引用。
use crate::{media::owner, role_api::id};
use openrust::{
    database::{DatabaseError, Transaction, query::Values},
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{Db, Gate},
};
use serde_json::json;

const FOLDERS: &str = "admin_media_folders";
const VIEW: &str = "admin.media.view";
const UPLOAD: &str = "admin.media.upload";

pub(super) fn routes(router: &mut Router) {
    let base = "/media/folders";
    let item = "/media/folders/{record}";
    router
        .get(base, index)
        .name("admin.api.media.folders.index")
        .can(VIEW, &[]);
    router
        .post(base, save)
        .name("admin.api.media.folders.create")
        .can(VIEW, &[])
        .can(UPLOAD, &[]);
    router
        .put(item, save)
        .name("admin.api.media.folders.rename")
        .can(VIEW, &[])
        .can(UPLOAD, &[]);
    router
        .delete(item, remove)
        .name("admin.api.media.folders.delete")
        .can(VIEW, &[])
        .can("admin.media.delete", &[]);
    router
        .post("/media/folders/{destination}/move", move_files)
        .name("admin.api.media.folders.move")
        .can(VIEW, &[])
        .can(UPLOAD, &[]);
}

pub(super) fn filter(request: &Request) -> Result<Option<i64>, HttpError> {
    request
        .query(Some("folder_id"))?
        .map(|v| {
            v.as_str()
                .and_then(|s| s.parse().ok())
                .filter(|n| *n >= 0)
                .ok_or_else(|| openrust::abort(422).into())
        })
        .transpose()
}

async fn restriction(request: &mut Request) -> Result<Option<i64>, HttpError> {
    if Gate::allows(request, "admin.media.manage_all", &[]).await? {
        Ok(None)
    } else {
        Ok(Some(owner(request).await?))
    }
}

// 与删除共用目录行锁，避免空目录检查后又写入附件。
pub(super) async fn lock(
    tx: &mut Transaction,
    key: i64,
    user: Option<i64>,
) -> Result<i64, HttpError> {
    let mut query = tx.table(FOLDERS).r#where("id", "=", key);
    if let Some(user) = user {
        query = query.r#where("user_id", "=", user);
    }
    let row = query
        .lock_for_update()
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    Ok(row.try_get("user_id")?)
}

fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut folders = Db::table(FOLDERS)?;
        if let Some(user) = restriction(request).await? {
            folders = folders.r#where("user_id", "=", user);
        }
        let mut items = Vec::new();
        for row in folders
            .order_by_column("name", "asc")
            .order_by_column("id", "asc")
            .get_rows()
            .await?
        {
            items.push(json!({"id":row.try_get::<i64>("id")?,"name":row.try_get::<String>("name")?,"user_id":row.try_get::<i64>("user_id")?}));
        }
        Response::json(StatusCode::OK, ApiResult::success(items))
    })
}

fn conflict(error: DatabaseError) -> HttpError {
    if error.is_unique_violation() {
        openrust::abort_with(409, "目录名称已存在").into()
    } else {
        error.into()
    }
}

fn save(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let body = request.json_field(None).await?.unwrap_or_default();
        let name = body
            .as_object()
            .filter(|v| v.len() == 1)
            .and_then(|v| v.get("name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| {
                !s.is_empty()
                    && s.chars().count() <= 80
                    && !matches!(*s, "." | "..")
                    && !s.contains(['/', '\\'])
                    && !s.chars().any(char::is_control)
            })
            .ok_or_else(|| openrust::abort(422))?;
        let values = Values::new().set("name", name);
        let actor = owner(request).await?;
        let allowed = restriction(request).await?;
        let mut tx = Db::begin_transaction().await?;
        let (status, key) = if request.route("record").is_some() {
            let key = id(request, "record")?;
            lock(&mut tx, key, allowed).await?;
            tx.table(FOLDERS)
                .r#where("id", "=", key)
                .update(values)
                .await
                .map_err(conflict)?;
            (StatusCode::OK, key)
        } else {
            let key = tx
                .table(FOLDERS)
                .insert_get_id(values.set("user_id", actor), "id")
                .await
                .map_err(conflict)?;
            (StatusCode::CREATED, key)
        };
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(openrust_admin::panel::ActionInfo("folder", vec![key]));
        Response::json(status, ApiResult::success(json!({"id":key})))
    })
}

fn remove(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let key = id(request, "record")?;
        let user = restriction(request).await?;
        let mut tx = Db::begin_transaction().await?;
        lock(&mut tx, key, user).await?;
        if tx
            .table("admin_media")
            .r#where("folder_id", "=", key)
            .lock_for_update()
            .first_row()
            .await?
            .is_some()
        {
            return Err(openrust::abort_with(409, "请先移出目录中的附件").into());
        }
        tx.table(FOLDERS).r#where("id", "=", key).delete().await?;
        tx.commit().await?;
        Ok(Response::no_content())
    })
}

fn move_files(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let destination = if request.route("destination") == Some("0") {
            0
        } else {
            id(request, "destination")?
        };
        let ids = openrust_admin::panel::bulk_ids(request).await?;
        let mut user = restriction(request).await?;
        let mut tx = Db::begin_transaction().await?;
        if destination != 0 {
            user = Some(lock(&mut tx, destination, user).await?);
        }
        let mut files = tx
            .table("admin_media")
            .where_in("id", ids.iter().copied().map(Into::into).collect());
        if let Some(user) = user {
            files = files.r#where("user_id", "=", user);
        }
        let rows = files
            .select(["id"])
            .order_by_column("id", "asc")
            .lock_for_update()
            .get_rows()
            .await?;
        if rows.len() != ids.len() {
            return Err(HttpError::NotFound);
        }
        tx.table("admin_media")
            .where_in("id", ids.iter().copied().map(Into::into).collect())
            .update(Values::new().set("folder_id", destination))
            .await?;
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(openrust_admin::panel::ActionInfo(
                "move",
                ids.into_iter().collect(),
            ));
        Ok(Response::no_content())
    })
}
