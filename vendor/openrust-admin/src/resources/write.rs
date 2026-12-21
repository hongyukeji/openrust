use super::{
    Builder, Operation, Prepared, Resource, Values, actor, bad_record, creating, input, invalid,
    record, scoped, version,
};
use openrust::{
    database::Transaction,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
};
use serde_json::{Value, json};

/// 已写入的资源标识。回调不持有请求、连接或可能含敏感字段的原始输入。
#[derive(Clone)]
pub struct Change {
    pub actor: Value,
    pub id: i64,
    pub operation: Operation,
}

/// 资源事务提交并完成本地钩子后，向其他模块通知本次写入。
#[derive(Clone)]
pub struct ResourceChanged {
    pub resource: &'static str,
    pub change: Change,
}

impl ResourceChanged {
    pub const NAME: &'static str = "openrust_admin::ResourceChanged";
}

impl openrust::contracts::events::Event for ResourceChanged {
    fn name(&self) -> &str {
        Self::NAME
    }
}

pub(super) async fn written<R: Resource>(
    tx: &mut Transaction,
    actor: &Value,
    id: i64,
    operation: Operation,
) -> Result<(), HttpError> {
    let change = Change {
        actor: actor.clone(),
        id,
        operation,
    };
    R::after_write(&change, tx).await?;
    tx.after_commit(move || async move {
        R::after_commit(change.clone()).await;
        // 事务已经提交。观察者失败不能把成功写入变成客户端可重试的请求。
        if let Err(error) = openrust::support::facades::Event::dispatch(ResourceChanged {
            resource: R::PATH,
            change,
        })
        .await
        {
            openrust::report(error);
        }
        Ok(())
    })
    .await?;
    Ok(())
}

/// SQLite 的延迟事务不支持行锁。与角色变更相同，先取得写锁，再读范围和版本。
/// 资源可以使用具名连接，不能依赖默认库的后台表或假设开发者的查询只有 AND。
pub(super) async fn reserve(tx: &Transaction, query: &mut Builder<'_>) -> Result<(), HttpError> {
    let connection = query.get_connection()?;
    if !tx.belongs_to(&connection) {
        return Err(invalid("connection"));
    }
    if connection.get_driver_name() == "sqlite" {
        query
            .clone_query()
            .group_predicates()
            .where_raw("1 = 0", vec![])
            .update(Values::new().set("id", 0_i64))
            .await?;
    }
    Ok(())
}

pub(super) async fn finish<T>(
    mut tx: Transaction,
    result: Result<T, HttpError>,
) -> Result<T, HttpError> {
    match result {
        Ok(value) => {
            tx.commit().await?;
            Ok(value)
        }
        Err(error) => {
            tx.rollback().await?;
            Err(error)
        }
    }
}

/// 单条创建和整批 Excel 导入使用相同的事务边界。
pub(super) async fn create<R: Resource>(
    user: &Value,
    rows: Vec<Prepared>,
) -> Result<Vec<i64>, HttpError> {
    let mut tx = scoped::<R>(user, Operation::Create)?
        .get_connection()?
        .begin()
        .await?;
    let result = tx
        .scope(async |tx| Ok(insert::<R>(tx, user, rows).await))
        .await?;
    finish(tx, result).await
}

pub(super) async fn insert<R: Resource>(
    tx: &mut Transaction,
    user: &Value,
    rows: Vec<Prepared>,
) -> Result<Vec<i64>, HttpError> {
    let mut query = scoped::<R>(user, Operation::Create)?;
    reserve(tx, &mut query).await?;
    let directory = match R::TREE {
        Some(tree) => Some(tree.lock(tx).await?),
        None => None,
    };
    let mut ids = Vec::with_capacity(rows.len());
    for row in rows {
        let mut values = creating::<R>(user, row.values).await?;
        if let (Some(tree), Some(dir)) = (R::TREE, &directory) {
            // 只保存通过结构检查的父键，模块设置的默认值不得绕过目录范围。
            let parent = dir.check_parent::<R>(tx, user, None, &row.input).await?;
            values = values.set(tree.parent, parent);
        }
        if let Some(column) = R::VERSION_COLUMN {
            values = values.set(column, 1_i64);
        }
        let (values, links) =
            super::select::prepare::<R>(tx, user, None, &row.input, values).await?;
        R::before_save(user, None, &row.input).await?;
        let id = query
            .insert_get_id(values, "id")
            .await
            .map_err(R::insert_error)?;
        super::children::save::<R>(tx.get_connection(), id, Some(&row.input)).await?;
        super::select::save(tx.get_connection(), id, links).await?;
        written::<R>(tx, user, id, Operation::Create).await?;
        ids.push(id);
    }
    Ok(ids)
}

pub(super) fn store<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = actor(request).await?;
        let data = request
            .json_field(None)
            .await?
            .ok_or_else(|| invalid("body"))?;
        let row = input::<R>(request, &user, data, false).await?;
        let ids = create::<R>(&user, vec![row]).await?;
        #[cfg(feature = "activitylog")]
        crate::audit::targets::<R>(request, ids.iter().copied());
        Response::json(
            StatusCode::CREATED,
            ApiResult::success(json!({"id":ids[0]})),
        )
    })
}

pub(super) fn update<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(modify::<R>(request, Operation::Update))
}

pub(super) fn destroy<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(modify::<R>(request, deletion::<R>()))
}

/// 与单条删除共用范围、版本检查、资源钩子和关联维护。只在整批提交后派发通知。
pub(super) fn destroy_many<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = actor(request).await?;
        let mut body = request
            .json_field(None)
            .await?
            .ok_or_else(|| invalid("body"))?;
        let ids = super::ids_from(body.as_object_mut().and_then(|o| o.remove("ids")).as_ref())?;
        let versions = version::take::<R>(&mut body, ids.iter().copied())?;
        if body != json!({}) {
            return Err(invalid("body"));
        }
        let operation = deletion::<R>();
        let mut tx = scoped::<R>(&user, operation)?
            .get_connection()?
            .begin()
            .await?;
        // ids_from 已按主键排序，反向勾选也按相同顺序取得行锁。
        let result = tx
            .scope(async |tx| {
                for &id in &ids {
                    if let Err(error) =
                        apply::<R>(tx, &user, id, operation, None, versions.get(&id).copied()).await
                    {
                        return Ok(Err(error));
                    }
                }
                Ok(Ok(()))
            })
            .await?;
        finish(tx, result).await?;
        #[cfg(feature = "activitylog")]
        crate::audit::targets::<R>(request, ids.iter().copied());
        Response::json(StatusCode::OK, ApiResult::success(json!({"ids":ids})))
    })
}

fn deletion<R: Resource>() -> Operation {
    if R::DELETED_AT.is_some() {
        Operation::MoveToTrash
    } else {
        Operation::Delete
    }
}

pub(super) fn restore<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(modify::<R>(request, Operation::RestoreDeleted))
}
pub(super) fn force<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(modify::<R>(request, Operation::ForceDelete))
}

async fn modify<R: Resource>(
    request: &mut Request,
    operation: Operation,
) -> Result<Response, HttpError> {
    let id = record(request)?;
    let user = actor(request).await?;
    let query = scoped::<R>(&user, operation)?.r#where("id", "=", id);
    let connection = query.get_connection()?;
    // 读取请求正文不占用事务。范围外的记录不能触发输入钩子。
    if operation == Operation::Update && !query.exists().await? {
        return Err(bad_record());
    }
    let mut data = if operation == Operation::Update || R::VERSION_COLUMN.is_some() {
        request
            .json_field(None)
            .await?
            .ok_or_else(|| invalid("body"))?
    } else {
        json!({})
    };
    let expected = version::take::<R>(&mut data, [id])?.remove(&id);
    let changes = if operation == Operation::Update {
        Some(input::<R>(request, &user, data, true).await?)
    } else {
        if data != json!({}) {
            return Err(invalid("body"));
        }
        None
    };
    // 成功提交后才附加可核实的版本差异。记录涉及的表单字段，不复制用户输入或凭据。
    #[cfg(feature = "activitylog")]
    let audit = if R::VERSION_COLUMN.is_some() || changes.is_some() {
        let mut old = json!({});
        let mut attributes = json!({});
        if let Some(n) = expected {
            old["revision"] = json!(n);
            if operation != Operation::ForceDelete && operation != Operation::Delete {
                attributes["revision"] = json!(n.saturating_add(1));
            }
        }
        if matches!(
            operation,
            Operation::MoveToTrash | Operation::RestoreDeleted
        ) {
            old["deleted"] = json!(operation == Operation::RestoreDeleted);
            attributes["deleted"] = json!(operation == Operation::MoveToTrash);
        }
        if let Some(row) = &changes {
            let fields = R::grid()
                .iter()
                .filter(|field| {
                    !field.hidden_input()
                        && !R::PROTECTED_FIELDS.contains(&field.name)
                        && row.input.get(field.name).is_some()
                })
                .map(|field| field.name)
                .collect::<Vec<_>>();
            if !fields.is_empty() {
                attributes["redacted"] = json!(fields);
            }
        }
        Some(crate::audit::ChangeSet(
            json!({"old":old,"attributes":attributes}),
        ))
    } else {
        None
    };
    let mut tx = connection.begin().await?;
    let result = tx
        .scope(async |tx| Ok(apply::<R>(tx, &user, id, operation, changes, expected).await))
        .await?;
    finish(tx, result).await?;
    #[cfg(feature = "activitylog")]
    {
        crate::audit::targets::<R>(request, [id]);
        if let Some(audit) = audit {
            request.parts_mut().extensions.insert(audit);
        }
    }
    Response::json(StatusCode::OK, ApiResult::success(json!({"id":id})))
}

async fn apply<R: Resource>(
    tx: &mut Transaction,
    user: &Value,
    id: i64,
    operation: Operation,
    changes: Option<Prepared>,
    expected: Option<i64>,
) -> Result<(), HttpError> {
    let mut query = scoped::<R>(user, operation)?.r#where("id", "=", id);
    reserve(tx, &mut query).await?;
    if let Some(row) = &changes {
        R::before_update_lock(user, &row.input).await?;
    }
    let directory = match R::TREE {
        Some(tree) => Some(tree.lock(tx).await?),
        None => None,
    };
    let version = version::lock::<R>(
        &mut query,
        expected,
        changes.as_ref().map(|row| &row.input),
        None,
    )
    .await?;
    if let Some((column, n)) = version {
        query = query.r#where(column, "=", n);
    }
    if let Some(mut row) = changes {
        if let Some((column, n)) = version {
            row.values = row.values.set(column, n + 1);
        }
        if let Some(dir) = directory {
            dir.check_parent::<R>(tx, user, Some(id), &row.input)
                .await?;
        }
        save_row::<R>(tx, user, id, query, row, version.is_some()).await?;
    } else if matches!(
        operation,
        Operation::MoveToTrash | Operation::RestoreDeleted
    ) {
        let column = R::DELETED_AT.ok_or_else(bad_record)?;
        let (revision, n) = version.ok_or_else(bad_record)?;
        let at = if operation == Operation::MoveToTrash {
            R::before_delete(user, id).await?;
            Some(
                openrust::support::Date::now(None)
                    .map_err(|_| openrust::abort(500))?
                    .as_date_time()
                    .timestamp()
                    .as_second(),
            )
        } else {
            R::before_restore(user, id).await?;
            None
        };
        if query
            .update(Values::new().set(column, at).set(revision, n + 1))
            .await?
            != 1
        {
            return Err(version::conflict());
        }
    } else {
        if let Some(dir) = directory {
            dir.check_delete(id)?;
        }
        R::before_delete(user, id).await?;
        super::children::save::<R>(tx.get_connection(), id, None).await?;
        super::select::detach::<R>(tx.get_connection(), id).await?;
        match query.delete().await {
            Ok(0) if version.is_some() => return Err(version::conflict()),
            Ok(0) => return Err(bad_record()),
            Ok(_) => {}
            // 其他模块可通过外键保护引用，无需让目标资源反向依赖调用方。
            Err(error) if error.is_foreign_key_violation() => {
                return Err(openrust::abort_with(409, "记录仍有关联，请先解除引用").into());
            }
            Err(error) => return Err(error.into()),
        }
    }
    written::<R>(tx, user, id, operation).await
}

// 编辑动作已在动作分派中预增版本，字段与原值相同时允许数据库报告零行变化。
pub(super) async fn save_row<R: Resource>(
    tx: &Transaction,
    user: &Value,
    id: i64,
    query: Builder<'_>,
    row: Prepared,
    expect_change: bool,
) -> Result<(), HttpError> {
    let (values, links) =
        super::select::prepare::<R>(tx, user, Some(id), &row.input, row.values).await?;
    R::before_save(user, Some(id), &row.input).await?;
    if query.update(values).await? == 0 {
        if expect_change {
            return Err(version::conflict());
        }
        if !query.exists().await? {
            return Err(bad_record());
        }
    }
    super::children::save::<R>(tx.get_connection(), id, Some(&row.input)).await?;
    super::select::save(tx.get_connection(), id, links).await?;
    Ok(())
}
