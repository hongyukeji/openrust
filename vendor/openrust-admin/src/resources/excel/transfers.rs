//! 导入回执和业务写入共用事务。队列只携带一次尝试的标识，原文件只进私有盘。
use super::{Resource, actor, invalid};
use crate::resources::{
    FieldAccess, Operation, actions::queued, bad_record, record, scoped, write,
};
use openrust::{
    database::{
        Row, Value as DbValue,
        query::{Builder, Values},
    },
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Router, RoutingError},
    support::{
        Str,
        facades::{Bus, Db, Queue},
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{marker::PhantomData, sync::Arc};
mod exports;
pub(crate) mod prune;
mod worker;
fn checksum(bytes: &[u8]) -> String {
    use aws_lc_rs::digest::{SHA256, digest};
    let hash = digest(&SHA256, bytes);
    let mut result = String::with_capacity(64);
    for byte in hash.as_ref() {
        use std::fmt::Write;
        write!(&mut result, "{byte:02x}").expect("写入字符串");
    }
    result
}

const TABLE: &str = "admin_transfers";
const RETENTION: i64 = 24 * 60 * 60;
fn now() -> i64 {
    openrust::now().timestamp().as_second()
}
fn handler<R: Resource>(export: bool) -> String {
    format!("admin.{}.{}", direction(export), R::PATH)
}
fn direction(export: bool) -> &'static str {
    if export { "export" } else { "import" }
}
fn conflict() -> HttpError {
    openrust::abort(409).into()
}
fn storage_error() -> HttpError {
    openrust::abort_with(503, "请检查后台任务文件的私有存储").into()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Work {
    export: bool,
    actor: i64,
    transfer: i64,
    attempt: i64,
}

impl Work {
    fn name<R: Resource>(&self) -> String {
        format!(
            "admin:{}:{}:{}:{}:{}",
            R::PATH,
            direction(self.export),
            self.actor,
            self.transfer,
            self.attempt
        )
    }
    fn query<R: Resource>(&self) -> Result<Builder<'static>, HttpError> {
        Ok(owned::<R>(self.actor, self.export)?
            .r#where("id", "=", self.transfer)
            .r#where("attempt", "=", self.attempt))
    }
    async fn transition<R: Resource>(&self, from: &str, to: &str) -> Result<bool, HttpError> {
        Ok(self
            .query::<R>()?
            .r#where("status", "=", from)
            .update(Values::new().set("status", to))
            .await?
            == 1)
    }
}

pub(in crate::resources) fn register<R: Resource>(router: &mut Router) -> Result<(), RoutingError> {
    for export in [false, true] {
        if !(if export { R::EXPORT } else { R::QUEUED_IMPORT }) {
            continue;
        }
        Bus::register_batch_callback(handler::<R>(export), worker::finished::<R>)
            .map_err(|e| RoutingError::ExtensionRegistration { source: e.into() })?;
        Queue::register(
            &handler::<R>(export),
            Arc::new(worker::Worker::<R>(PhantomData)),
        )
        .map_err(|e| RoutingError::ExtensionRegistration { source: e.into() })?;
    }
    if R::EXPORT {
        exports::routes::<R>(router);
    }
    if !R::QUEUED_IMPORT {
        return Ok(());
    }
    let path = format!("/{}", R::PATH);
    let item = format!("{path}/transfers/{{record}}");
    let name = |op: &str| format!("admin.api.{}.transfers.{op}", R::PATH);
    let ability = |op: &str| format!("{}.{op}", R::ABILITY);
    router
        .post(&format!("{path}/import/queue"), start::<R>)
        .name(&name("store"))
        .can(&ability("view_any"), &[])
        .can(&ability("create"), &[])
        .can(&ability("import"), &[]);
    router
        .get(&format!("{path}/transfers"), index::<R>)
        .name(&name("index"))
        .can(&ability("view_any"), &[])
        .can(&ability("import"), &[]);
    router
        .post(&format!("{item}/cancel"), cancel::<R, false>)
        .name(&name("cancel"))
        .can(&ability("view_any"), &[])
        .can(&ability("import"), &[]);
    router
        .post(&format!("{item}/retry"), retry::<R, false>)
        .name(&name("retry"))
        .can(&ability("view_any"), &[])
        .can(&ability("create"), &[])
        .can(&ability("import"), &[]);
    Ok(())
}

fn owned<R: Resource>(user: i64, export: bool) -> Result<Builder<'static>, HttpError> {
    Ok(Db::table(TABLE)?
        .use_write_pdo()
        .r#where("owner_id", "=", user)
        .r#where("resource", "=", R::PATH)
        .r#where("direction", "=", direction(export)))
}

fn path(key: &str) -> Result<String, HttpError> {
    if key.len() != 40 || !key.bytes().all(|v| v.is_ascii_alphanumeric()) {
        return Err(storage_error());
    }
    Ok(format!("admin-transfers/{key}"))
}

async fn remove_source(row: &Row) -> Result<(), HttpError> {
    let Some(key) = row.try_get::<Option<String>>("file_key")? else {
        return Ok(());
    };
    let disk = crate::uploads::private_disk(&row.try_get::<String>("disk")?)?;
    let file = path(&key)?;
    if !disk.delete(&file).await.unwrap_or(false) && disk.exists(&file).await.unwrap_or(true) {
        return Err(storage_error());
    }
    Db::table(TABLE)?
        .r#where("id", "=", row.try_get::<i64>("id")?)
        .r#where("file_key", "=", key)
        .update(Values::new().set("file_key", DbValue::Null))
        .await?;
    Ok(())
}

async fn receipt<R: Resource>(work: &Work) -> Result<Response, HttpError> {
    let batch = worker::dispatch::<R>(work).await;
    let id = match batch {
        Ok(id) => id,
        Err(e) => {
            work.transition::<R>("queued", "failed").await?;
            return Err(e);
        }
    };
    work.query::<R>()?
        .update(Values::new().set("batch_id", id.clone()))
        .await?;
    Response::json(
        StatusCode::ACCEPTED,
        ApiResult::success(json!({"id":work.transfer,"attempt":work.attempt,"batch":id})),
    )
    .map(|r| r.with_header("cache-control", "private, no-store"))
}

fn start<R: Resource>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = actor(request).await?;
        let actor = queued::account(&user)?;
        let (guard, provider) = queued::queue_identity(request)?;
        let connection = scoped::<R>(&user, Operation::Create)?.get_connection()?;
        let (csv, bytes) = super::upload(request).await?;
        let rows = super::parse::<R>(csv, bytes.clone()).await?;
        let total = rows.len() as i64;
        let access = FieldAccess::for_request::<R>(request, true).await?;
        for input in rows {
            access.check(&input, false)?;
            super::super::prepare::<R>(&user, input, false).await?;
        }
        let disk = crate::uploads::current().await?.disk;
        let store = crate::uploads::private_disk(&disk)?;
        let key = Str::random(40);
        let created = now();
        let mut tx = Db::table(TABLE)?.get_connection()?.begin().await?;
        if !tx.belongs_to(&connection) {
            tx.rollback().await?;
            return Err(invalid("connection"));
        }
        let transfer = tx
            .table(TABLE)
            .insert_get_id(
                Values::new()
                    .set("owner_id", actor)
                    .set("resource", R::PATH)
                    .set("direction", "import")
                    .set("guard", guard)
                    .set("provider", provider)
                    .set("status", "preparing")
                    .set("format", if csv { "csv" } else { "xlsx" })
                    .set("disk", disk)
                    .set("file_key", key.clone())
                    .set("checksum", checksum(&bytes))
                    .set("total", total)
                    .set("created_at", created)
                    .set("expires_at", created + RETENTION),
                "id",
            )
            .await?;
        tx.commit().await?;
        let work = Work {
            export: false,
            actor,
            transfer,
            attempt: 1,
        };
        if !store.put(&path(&key)?, bytes).await.unwrap_or(false) {
            work.transition::<R>("preparing", "cancelled").await?;
            return Err(storage_error());
        }
        if !work.transition::<R>("preparing", "queued").await? {
            return Err(conflict());
        }
        receipt::<R>(&work).await
    })
}

fn index<R: Resource>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let owner = queued::account(&actor(request).await?)?;
        let params = request.query(None)?.unwrap_or_default();
        let query = owned::<R>(owner, false)?;
        page(owner, query, &params).await
    })
}
async fn page(
    owner: i64,
    mut query: Builder<'static>,
    params: &Value,
) -> Result<Response, HttpError> {
    if let Some(before) = params.get("before") {
        let id = before
            .as_str()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|i| *i > 0)
            .ok_or_else(|| invalid("before"))?;
        query = query.r#where("id", "<", id);
    }
    let mut result = Vec::new();
    for row in query.order_by_desc("id").limit(25).get_rows().await? {
        let mut status = row.try_get::<String>("status")?;
        let total = row.try_get::<i64>("total")?;
        let expires = row.try_get::<i64>("expires_at")?;
        if now() >= expires && !matches!(status.as_str(), "completed" | "cancelled") {
            status = "expired".into();
        }
        result.push(json!({"id":row.try_get::<i64>("id")?,"owner_id":owner,"direction":row.try_get::<String>("direction")?,"resource":row.try_get::<String>("resource")?,
                "format":row.try_get::<String>("format")?,"total":total,"status":status,
                "succeeded":if status=="completed"{total}else{0},"failed":if status=="failed"{total}else{0},
                "download":row.try_get::<String>("direction")?=="export"&&status=="completed"&&expires>now(),"attempt":row.try_get::<i64>("attempt")?,"batch":row.try_get::<Option<String>>("batch_id")?,
                "created_at":row.try_get::<i64>("created_at")?,"expires_at":expires}));
    }
    Response::json(StatusCode::OK, ApiResult::success(result))
        .map(|r| r.with_header("cache-control", "private, no-store"))
}

async fn selected<R: Resource>(
    request: &mut Request,
    export: bool,
) -> Result<(Work, Row), HttpError> {
    let actor = queued::account(&actor(request).await?)?;
    let transfer = record(request)?;
    let row = owned::<R>(actor, export)?
        .r#where("id", "=", transfer)
        .first_row()
        .await?
        .ok_or_else(bad_record)?;
    let attempt = row.try_get::<i64>("attempt")?;
    let values = request.json_field(None).await?.unwrap_or_default();
    if values.as_object().is_none_or(|v| v.len() != 1) {
        return Err(invalid("attempt"));
    }
    if values.get("attempt").and_then(Value::as_i64) != Some(attempt) {
        return Err(conflict());
    }
    Ok((
        Work {
            export,
            actor,
            transfer,
            attempt,
        },
        row,
    ))
}

fn cancel<R: Resource, const EXPORT: bool>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let (work, row) = selected::<R>(request, EXPORT).await?;
        let status = row.try_get::<String>("status")?;
        if !matches!(status.as_str(), "queued" | "failed")
            || !work.transition::<R>(&status, "cancelled").await?
        {
            return Err(conflict());
        }
        if status == "queued"
            && let Some(batch) = row.try_get::<Option<String>>("batch_id")?
        {
            Bus::cancel_batch(&batch)
                .await
                .map_err(queued::unavailable)?;
        }
        remove_source(&row).await?;
        Ok(Response::no_content())
    })
}

fn retry<R: Resource, const EXPORT: bool>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let (mut work, row) = selected::<R>(request, EXPORT).await?;
        let (guard, provider) = queued::queue_identity(request)?;
        if row.try_get::<String>("guard")? != guard
            || row.try_get::<String>("provider")? != provider
        {
            return Err(bad_record());
        }
        let changed = work
            .query::<R>()?
            .r#where("status", "=", "failed")
            .r#where("expires_at", ">", now())
            .update(
                Values::new()
                    .set("attempt", work.attempt + 1)
                    .set("status", "queued")
                    .set("batch_id", DbValue::Null),
            )
            .await?;
        if changed != 1 {
            return Err(conflict());
        }
        work.attempt += 1;
        receipt::<R>(&work).await
    })
}

pub(crate) async fn permitted(
    grants: &[String],
) -> Result<Vec<(&'static str, &'static str)>, HttpError> {
    let mut result = Vec::new();
    let registry = openrust::support::facades::App::make::<crate::resources::Registry>().await?;
    for (path, entry) in registry.entries() {
        let allows = |op: &str| grants.contains(&format!("{}.{op}", entry.ability));
        if !allows("view_any") {
            continue;
        }
        if entry.export && allows("export") {
            result.push((path, "export"));
        }
        if entry.queued_import && allows("import") {
            result.push((path, "import"));
        }
    }
    Ok(result)
}

pub(crate) fn history(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let owner = queued::account(&actor(request).await?)?;
        let grants = crate::panel::abilities(request).await?;
        let allowed = permitted(&grants).await?;
        if allowed.is_empty() {
            return Err(openrust::abort(403).into());
        }
        let params = request.query(None)?.unwrap_or_default();
        let mut query = Db::table(TABLE)?
            .use_write_pdo()
            .r#where("owner_id", "=", owner);
        query = query.where_nested(|group| {
            allowed.iter().fold(group, |q, (path, kind)| {
                q.or_where_nested(|g| {
                    g.r#where("resource", "=", *path)
                        .r#where("direction", "=", *kind)
                })
            })
        });
        for key in ["resource", "direction", "status", "from", "until"] {
            if let Some(raw) = params.get(key) {
                let value = raw.as_str().ok_or_else(|| invalid(key))?;
                query = match key {
                    "resource" if !value.is_empty() && value.len() <= 100 => {
                        query.r#where(key, "=", value.to_owned())
                    }
                    "direction" if matches!(value, "import" | "export") => {
                        query.r#where(key, "=", value.to_owned())
                    }
                    "status" if value == "expired" => query
                        .where_not_in("status", vec!["completed".into(), "cancelled".into()])
                        .where_nested(|q| {
                            q.r#where("status", "=", "expired")
                                .or_where("expires_at", "<=", now())
                        }),
                    "status" if matches!(value, "failed" | "queued" | "preparing") => query
                        .r#where(key, "=", value.to_owned())
                        .r#where("expires_at", ">", now()),
                    "status" if matches!(value, "completed" | "cancelled") => {
                        query.r#where(key, "=", value.to_owned())
                    }
                    "from" | "until" => query.r#where(
                        "created_at",
                        if key == "from" { ">=" } else { "<=" },
                        value
                            .parse::<i64>()
                            .ok()
                            .filter(|v| *v > 0)
                            .ok_or_else(|| invalid(key))?,
                    ),
                    _ => return Err(invalid(key)),
                }
            }
        }
        page(owner, query, &params).await
    })
}
