use crate::{Field, FieldType, Operation, Resource};
use openrust::{
    database::query::{Builder, Values},
    http::{ApiResult, HttpError, Request, Response, StatusCode},
    support::facades::Db,
};
use serde_json::{Value, json};
use std::{any::TypeId, collections::BTreeMap};

/// 宿主 categories 表上的共享多级分类，parent_id 为 0 表示顶级。
pub struct Categories;

pub(crate) fn enabled<R: Resource>() -> bool {
    TypeId::of::<R>() == TypeId::of::<Categories>()
}

impl Resource for Categories {
    const PATH: &'static str = "categories";
    const ABILITY: &'static str = "category";
    const LABEL: &'static str = "分类管理";
    const SEARCH: Option<&'static str> = Some("name");
    const FIELDS: &'static [Field] = &[
        Field::new("name", "分类名称")
            .writable("required|string|max:80")
            .sortable(),
        Field::new("parent_id", "上级分类")
            .kind(FieldType::Integer)
            .writable("sometimes|integer|min:0"),
        Field::new("description", "说明").writable("required|string|max:500"),
        Field::new("status", "状态")
            .writable("required|string")
            .filterable()
            .options(&[("disabled", "停用"), ("enabled", "启用")]),
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
    ];
    fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(Db::table(Self::PATH)?)
    }
    fn creating(_: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values)
    }
}

pub(crate) async fn write(
    request: &mut Request,
    id: Option<i64>,
    delete: bool,
) -> Result<Response, HttpError> {
    let mut parent = None;
    let changes = if delete {
        None
    } else {
        let data = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        if let Some(value) = data.get("parent_id") {
            parent = Some(
                value
                    .as_i64()
                    .filter(|n| *n >= 0)
                    .ok_or_else(|| openrust::abort(422))?,
            );
        }
        Some(
            super::prepare::<Categories>(&super::actor(request).await?, data, id.is_some())
                .await?
                .values,
        )
    };
    let mut tx = Db::begin_transaction().await?;
    // 固定顺序锁定分类目录，避免两个并发移动分别通过检查后互为上级。
    let mut parents = BTreeMap::new();
    for row in tx
        .table(Categories::PATH)
        .select(["id", "parent_id"])
        .order_by_column("id", "asc")
        .lock_for_update()
        .get_rows()
        .await?
    {
        parents.insert(row.try_get::<i64>("id")?, row.try_get::<i64>("parent_id")?);
    }
    if id.is_some_and(|key| !parents.contains_key(&key)) {
        return Err(HttpError::NotFound);
    }
    let mut cursor = parent.unwrap_or(0);
    let mut seen = std::collections::BTreeSet::new();
    while cursor != 0 {
        if Some(cursor) == id || !seen.insert(cursor) {
            return Err(openrust::abort_with(422, "不能选择自己或下级分类作为上级").into());
        }
        cursor = *parents
            .get(&cursor)
            .ok_or_else(|| openrust::abort_with(422, "上级分类不存在"))?;
    }
    let table = tx.table(Categories::PATH);
    let (status, id) = match (id, changes) {
        (Some(key), None) => {
            if parents.values().any(|p| *p == key) {
                return Err(openrust::abort_with(409, "请先移动或删除下级分类").into());
            }
            table.r#where("id", "=", key).delete().await?;
            (StatusCode::OK, key)
        }
        (Some(key), Some(values)) => {
            table.r#where("id", "=", key).update(values).await?;
            (StatusCode::OK, key)
        }
        (None, Some(values)) => (
            StatusCode::CREATED,
            table.insert_get_id(values, "id").await?,
        ),
        _ => return Err(HttpError::NotFound),
    };
    tx.commit().await?;
    Response::json(status, ApiResult::success(json!({"id":id})))
}
