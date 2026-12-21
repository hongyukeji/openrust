//! 私有导出文件只由创建者取回。下载时重新投影，角色、行范围、列权限或数据变化均要求重新导出。
use super::super::{attachment, csv_format, encode, project_export};
use super::*;
use openrust::support::facades::Crypt;

pub(super) fn routes<R: Resource>(router: &mut Router) {
    let resource = R::PATH;
    let path = format!("/{resource}/exports/{{record}}");
    let view = format!("{}.view_any", R::ABILITY);
    let export = format!("{}.export", R::ABILITY);
    let name = |action: &str| format!("admin.api.{resource}.exports.{action}");
    router
        .post(&format!("/{resource}/export/queue"), start::<R>)
        .name(&name("store"))
        .can(&view, &[])
        .can(&export, &[]);
    router
        .post(&format!("{path}/cancel"), cancel::<R, true>)
        .name(&name("cancel"))
        .can(&view, &[])
        .can(&export, &[]);
    router
        .post(&format!("{path}/retry"), retry::<R, true>)
        .name(&name("retry"))
        .can(&view, &[])
        .can(&export, &[]);
    router
        .post(&format!("{path}/download"), download::<R>)
        .name(&name("download"))
        .can(&view, &[])
        .can(&export, &[]);
}

fn start<R: Resource>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = actor(request).await?;
        let actor = queued::account(&user)?;
        let (guard, provider) = queued::queue_identity(request)?;
        let params = request.query(None)?.unwrap_or_default();
        let csv = csv_format(&params)?;
        let access = FieldAccess::for_request::<R>(request, false).await?;
        // 校验相同过滤规则。查询和文件编码留给 Worker。
        let fields = access.readable(R::grid());
        let _query = super::super::listing::<R>(
            scoped::<R>(&user, Operation::Index)?,
            &params,
            &fields,
            &user,
            &access,
        )?;
        let criteria =
            Crypt::encrypt_string(serde_json::to_vec(&params).map_err(|_| invalid("query"))?)
                .map_err(|_| storage_error())?;
        let disk = crate::uploads::current().await?.disk;
        crate::uploads::private_disk(&disk)?;
        let created = now();
        let transfer = Db::table(TABLE)?
            .insert_get_id(
                Values::new()
                    .set("owner_id", actor)
                    .set("resource", R::PATH)
                    .set("direction", "export")
                    .set("guard", guard)
                    .set("provider", provider)
                    .set("status", "queued")
                    .set("format", if csv { "csv" } else { "xlsx" })
                    .set("disk", disk)
                    .set("file_key", Str::random(40))
                    .set("criteria", criteria)
                    .set("checksum", "")
                    .set("total", 0_i64)
                    .set("created_at", created)
                    .set("expires_at", created + RETENTION),
                "id",
            )
            .await?;
        receipt::<R>(&Work {
            actor,
            transfer,
            attempt: 1,
            export: true,
        })
        .await
    })
}

fn params(row: &Row) -> Result<Value, HttpError> {
    let bytes =
        Crypt::decrypt_string(&row.try_get::<String>("criteria")?).map_err(|_| storage_error())?;
    serde_json::from_slice(&bytes).map_err(|_| storage_error())
}

fn projection(fields: &[&crate::Field], records: &[Value]) -> Result<String, HttpError> {
    let names = fields.iter().map(|f| f.name).collect::<Vec<_>>();
    Ok(checksum(
        &serde_json::to_vec(&(names, records)).map_err(|_| storage_error())?,
    ))
}

pub(super) async fn execute<R: Resource>(work: &Work, row: &Row) -> Result<(), HttpError> {
    let gate = queued::authorize::<R>(
        work.actor,
        &row.try_get::<String>("guard")?,
        &row.try_get::<String>("provider")?,
        "export",
    )
    .await?;
    let access = FieldAccess::for_gate::<R>(&gate, false).await?;
    let (fields, records, csv) =
        project_export::<R>(&json!(work.actor), &params(row)?, &access).await?;
    let total = records.len() as i64;
    let signature = projection(&fields, &records)?;
    let bytes = encode(fields, records, csv).await?;
    let digest = checksum(&bytes);
    let store = crate::uploads::private_disk(&row.try_get::<String>("disk")?)?;
    let file = path(&row.try_get::<String>("file_key")?)?;
    // 仅持有本条任务的写锁。文件名预先登记，进程被终止时由原任务覆盖或由过期清理回收。
    let mut tx = Db::begin_transaction().await?;
    let changed = tx
        .table(TABLE)
        .r#where("id", "=", work.transfer)
        .r#where("attempt", "=", work.attempt)
        .r#where("status", "=", "queued")
        .r#where("expires_at", ">", now())
        .update(
            Values::new()
                .set("total", total)
                .set("status", "completed")
                .set("checksum", digest)
                .set("projection", signature),
        )
        .await?;
    if changed == 0 {
        return Ok(());
    }
    if !store.put(&file, bytes).await.unwrap_or(false) {
        return Err(storage_error());
    }
    tx.commit().await?;
    Ok(())
}
fn download<R: Resource>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = actor(request).await?;
        let owner = queued::account(&user)?;
        let key = record(request)?;
        let row = owned::<R>(owner, true)?
            .r#where("id", "=", key)
            .first_row()
            .await?
            .ok_or_else(bad_record)?;
        if row.try_get::<i64>("expires_at")? <= now() {
            return Err(openrust::abort(410).into());
        }
        if row.try_get::<String>("status")? != "completed" {
            return Err(conflict());
        }
        let access = FieldAccess::for_request::<R>(request, false).await?;
        let (fields, records, csv) = project_export::<R>(&user, &params(&row)?, &access).await?;
        if projection(&fields, &records)? != row.try_get::<String>("projection")? {
            return Err(openrust::abort_with(409, "可见字段或数据已变化，请重新导出").into());
        }
        let store = crate::uploads::private_disk(&row.try_get::<String>("disk")?)?;
        let bytes = store
            .get(&path(&row.try_get::<String>("file_key")?)?)
            .await
            .map_err(|_| storage_error())?
            .ok_or_else(storage_error)?;
        if checksum(&bytes) != row.try_get::<String>("checksum")? {
            return Err(storage_error());
        }
        Ok(attachment(R::PATH, bytes, csv))
    })
}
