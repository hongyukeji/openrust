//! 供受信任的命令和作业迁移带归属的资源。账号必须来自执行方，不能从待导入记录推断。
use super::{
    FieldAccess, Link, Operation, Resource, actions::queued, bad_record, children, project, scoped,
    select, write,
};
use openrust::{database::Transaction, http::HttpError};
use serde_json::{Value, json};

async fn access<R: Resource>(actor: i64, writing: bool) -> Result<FieldAccess, HttpError> {
    let (guard, provider) = queued::identity()?;
    let (operation, ability) = if writing {
        ("import", "create")
    } else {
        ("export", "view")
    };
    let gate = queued::authorize::<R>(actor, &guard, &provider, operation).await?;
    if R::OWNER_COLUMN.is_none()
        || !gate
            .allows(&format!("{}.{ability}", R::ABILITY), &[])
            .await?
    {
        return Err(openrust::abort(403).into());
    }
    FieldAccess::for_gate::<R>(&gate, writing).await
}

/// 从本人可读详情提取可再创建的表单，不输出主键、版本、隐藏字段和子项编号。
pub async fn export_owned<R: Resource>(actor: i64, id: i64) -> Result<Value, HttpError> {
    if !R::EXPORT {
        return Err(openrust::abort(403).into());
    }
    let access = access::<R>(actor, false).await?;
    let owner = R::OWNER_COLUMN.ok_or_else(bad_record)?;
    let user = json!(actor);
    let fields = R::form();
    let detail = access.readable(R::detail());
    // 缺少完整读取范围时拒绝备份，防止以缺列数据替换完整记录。
    if fields
        .iter()
        .any(|f| f.hidden_input() || !detail.iter().any(|d| d.name == f.name))
        || R::HAS_MANY.iter().any(|r| access.hidden.contains(r.name))
        || R::SELECTS.iter().any(|s| access.hidden.contains(s.name))
    {
        return Err(openrust::abort(403).into());
    }
    let query = || {
        Ok::<_, HttpError>(
            scoped::<R>(&user, Operation::Show)?
                .use_write_connection()
                .r#where(owner, "=", actor)
                .r#where("id", "=", id),
        )
    };
    let mut columns = crate::relation::columns::<R>(&fields);
    columns.insert("id");
    if let Some(version) = R::VERSION_COLUMN {
        columns.insert(version);
    }
    columns.extend(
        R::SELECTS
            .iter()
            .filter(|s| matches!(s.link, Link::BelongsTo))
            .map(|s| s.name),
    );
    let db = query()?.get_connection()?;
    let row = query()?
        .select(columns)
        .first_row()
        .await?
        .ok_or_else(bad_record)?;
    let mut data = project::<R>(&row, &fields)?;
    data["id"] = json!(id);
    select::load::<R>(&db, &user, &access, &row, &mut data).await?;
    if R::SELECTS.iter().any(|s| data.get(s.name).is_none()) {
        return Err(openrust::abort(409).into());
    }
    children::load::<R>(&db, &access, &mut data).await?;
    if let Some(key) = R::VERSION_COLUMN
        && !query()?
            .r#where(key, "=", row.try_get::<i64>(key)?)
            .exists()
            .await?
    {
        return Err(super::version::conflict());
    }
    let object = data.as_object_mut().ok_or_else(bad_record)?;
    object.remove("id");
    for field in R::HAS_MANY {
        for item in object
            .get_mut(field.name)
            .and_then(Value::as_array_mut)
            .ok_or_else(bad_record)?
        {
            item.as_object_mut().ok_or_else(bad_record)?.remove("id");
        }
    }
    Ok(data)
}

/// 在资源连接的事务作用域内，按指定账号的权限验证并创建一条记录。调用者负责提交或回滚。
pub async fn import_owned<R: Resource>(
    tx: &mut Transaction,
    actor: i64,
    data: Value,
) -> Result<i64, HttpError> {
    if !R::IMPORT {
        return Err(openrust::abort(403).into());
    }
    let access = access::<R>(actor, true).await?;
    let user = json!(actor);
    let prepared = super::prepare_input::<R>(&access, &user, data, false).await?;
    write::insert::<R>(tx, &user, vec![prepared])
        .await?
        .into_iter()
        .next()
        .ok_or_else(bad_record)
}
