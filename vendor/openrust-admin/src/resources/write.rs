use super::{
    Operation, Prepared, Resource, actor, bad_record, creating, input, invalid, record, scoped,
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

async fn written<R: Resource>(
    tx: &Transaction,
    actor: &Value,
    id: i64,
    operation: Operation,
) -> Result<(), HttpError> {
    let change = Change {
        actor: actor.clone(),
        id,
        operation,
    };
    R::after_write(&change).await?;
    tx.after_commit(move || async move {
        R::after_commit(change).await;
        Ok(())
    })
    .await?;
    Ok(())
}

async fn finish<T>(mut tx: Transaction, result: Result<T, HttpError>) -> Result<T, HttpError> {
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

async fn insert<R: Resource>(
    tx: &Transaction,
    user: &Value,
    rows: Vec<Prepared>,
) -> Result<Vec<i64>, HttpError> {
    let query = scoped::<R>(user, Operation::Create)?;
    if !tx.belongs_to(&query.get_connection()?) {
        return Err(invalid("connection"));
    }
    let mut ids = Vec::with_capacity(rows.len());
    for row in rows {
        let values = creating::<R>(user, row.values).await?;
        R::before_save(user, None, &row.input).await?;
        let id = query.insert_get_id(values, "id").await?;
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
        if crate::categories::enabled::<R>() {
            return crate::categories::write(request, None, false).await;
        }
        let row = input::<R>(request, &user, false).await?;
        let ids = create::<R>(&user, vec![row]).await?;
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
    Box::pin(modify::<R>(request, Operation::Delete))
}

async fn modify<R: Resource>(
    request: &mut Request,
    operation: Operation,
) -> Result<Response, HttpError> {
    let id = record(request)?;
    let user = actor(request).await?;
    if crate::categories::enabled::<R>() {
        return crate::categories::write(request, Some(id), operation == Operation::Delete).await;
    }
    let query = scoped::<R>(&user, operation)?.r#where("id", "=", id);
    let connection = query.get_connection()?;
    // 读取请求正文不占用事务。范围外的记录不能触发输入钩子。
    let changes = if operation == Operation::Update {
        if !query.exists().await? {
            return Err(bad_record());
        }
        Some(input::<R>(request, &user, true).await?)
    } else {
        None
    };
    let mut tx = connection.begin().await?;
    let result = tx
        .scope(async |tx| Ok(apply::<R>(tx, &user, id, operation, changes).await))
        .await?;
    finish(tx, result).await?;
    Response::json(StatusCode::OK, ApiResult::success(json!({"id":id})))
}

async fn apply<R: Resource>(
    tx: &Transaction,
    user: &Value,
    id: i64,
    operation: Operation,
    changes: Option<Prepared>,
) -> Result<(), HttpError> {
    let mut query = scoped::<R>(user, operation)?.r#where("id", "=", id);
    if !tx.belongs_to(&query.get_connection()?) {
        return Err(invalid("connection"));
    }
    if query
        .clone_query()
        .select(["id"])
        .lock_for_update()
        .first_row()
        .await?
        .is_none()
    {
        return Err(bad_record());
    }
    if let Some(row) = changes {
        R::before_save(user, Some(id), &row.input).await?;
        if query.update(row.values).await? == 0 && !query.exists().await? {
            return Err(bad_record());
        }
    } else {
        R::before_delete(user, id).await?;
        if query.delete().await? == 0 {
            return Err(bad_record());
        }
    }
    written::<R>(tx, user, id, operation).await
}
