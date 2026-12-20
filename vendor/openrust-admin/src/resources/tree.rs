use super::{
    Field, FieldType, Operation, Resource, Values, actor, ids_from, invalid, scoped, version, write,
};
use openrust::http::{ApiResult, HttpFuture, Request, Response, StatusCode};
use openrust::{database::Transaction, http::HttpError};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// 以正整数 id 为主键，父键为 0 时表示顶层。表名仅在服务端用于完整性检查。
#[derive(Clone, Copy, Serialize)]
pub struct Tree {
    #[serde(skip)]
    table: &'static str,
    pub(super) parent: &'static str,
    label: &'static str,
    #[serde(skip)]
    pub(crate) position: Option<&'static str>,
}

impl Tree {
    pub const fn new(table: &'static str, parent: &'static str, label: &'static str) -> Self {
        Self {
            table,
            parent,
            label,
            position: None,
        }
    }

    /// 允许对同一上级下可见的全部节点排序。顺序列只能由框架写入。
    pub const fn sortable(mut self, column: &'static str) -> Self {
        self.position = Some(column);
        self
    }

    pub(super) fn valid<R: Resource>(
        self,
        grid: &[&Field],
        form: &[&Field],
        detail: &[&Field],
    ) -> bool {
        let keys = [self.parent, self.label];
        self.position.is_none_or(|column| {
            R::VERSION_COLUMN.is_some()
                && column.starts_with(|c: char| c.is_ascii_alphabetic())
                && column
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && !R::FIELDS
                    .iter()
                    .any(|f| f.name.eq_ignore_ascii_case(column))
                && !R::OWNER_COLUMN.is_some_and(|c| c.eq_ignore_ascii_case(column))
                && !R::SELECTS
                    .iter()
                    .any(|s| s.name.eq_ignore_ascii_case(column))
                && !R::BELONGS_TO
                    .iter()
                    .any(|r| r.foreign_key.eq_ignore_ascii_case(column))
                && !R::VERSION_COLUMN.is_some_and(|key| key.eq_ignore_ascii_case(column))
                && !R::ACTIONS.iter().any(|a| a.name == "reorder")
        }) && !self.table.is_empty()
            && self
                .table
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && self.parent != self.label
            && !keys.contains(&"id")
            && R::SEARCH.iter().all(|&key| key == self.label)
            && keys.iter().all(|key| {
                !R::PROTECTED_FIELDS.contains(key)
                    && [grid, detail]
                        .iter()
                        .all(|fields| fields.iter().any(|f| f.name == *key))
            })
            && grid.iter().any(|f| {
                f.name == self.label && f.kind == FieldType::Text && f.collection_limit().is_none()
            })
            && form
                .iter()
                .any(|f| f.name == self.parent && f.kind == FieldType::Integer && !f.allows_null())
    }

    /// 保持固定的父子锁顺序。不可见的子节点也必须能阻止删除，不能把它们返回给调用方。
    pub(super) async fn lock(self, tx: &mut Transaction) -> Result<Directory, HttpError> {
        let mut parents = BTreeMap::new();
        for row in tx
            .table(self.table)
            .select(["id", self.parent])
            .order_by_column("id", "asc")
            .lock_for_update()
            .get_rows()
            .await?
        {
            parents.insert(row.try_get::<i64>("id")?, row.try_get::<i64>(self.parent)?);
        }
        Ok(Directory {
            tree: self,
            parents,
        })
    }
}

pub(super) struct Directory {
    tree: Tree,
    parents: BTreeMap<i64, i64>,
}

impl Directory {
    pub(super) fn check_delete(&self, id: i64) -> Result<(), HttpError> {
        if self.parents.values().any(|parent| *parent == id) {
            return Err(openrust::abort_with(409, "请先移动或删除下级节点").into());
        }
        Ok(())
    }

    pub(super) async fn check_parent<R: Resource>(
        &self,
        tx: &Transaction,
        user: &Value,
        id: Option<i64>,
        input: &Value,
    ) -> Result<i64, HttpError> {
        let Some(value) = input.get(self.tree.parent) else {
            return Ok(0);
        };
        let parent = value
            .as_i64()
            .filter(|n| *n >= 0)
            .ok_or_else(|| invalid(self.tree.parent))?;
        if parent == 0 {
            return Ok(0);
        }
        // 完整目录只检查结构，用户必须看得到所选的父节点。
        let visible = scoped::<R>(user, Operation::Index)?;
        if !tx.belongs_to(&visible.get_connection()?)
            || !visible.r#where("id", "=", parent).exists().await?
        {
            return Err(invalid(self.tree.parent));
        }
        let mut cursor = parent;
        let mut seen = BTreeSet::new();
        while cursor != 0 {
            if Some(cursor) == id || !seen.insert(cursor) {
                return Err(openrust::abort_with(422, "不能选择自己或下级节点作为上级").into());
            }
            cursor = *self
                .parents
                .get(&cursor)
                .ok_or_else(|| invalid(self.tree.parent))?;
        }
        Ok(parent)
    }
}

pub(super) fn reorder<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = actor(request).await?;
        let mut body = request
            .json_field(None)
            .await?
            .ok_or_else(|| invalid("body"))?;
        let ids = ids_from(body.get("ids"))?;
        let versions = version::take::<R>(&mut body, ids)?;
        let parent = body
            .get("parent")
            .and_then(Value::as_i64)
            .filter(|n| *n >= 0)
            .ok_or_else(|| invalid("parent"))?;
        if body.as_object().is_none_or(|obj| obj.len() != 2) {
            return Err(invalid("body"));
        }
        let order: Vec<_> = body["ids"]
            .as_array()
            .ok_or_else(|| invalid("ids"))?
            .iter()
            .filter_map(Value::as_i64)
            .collect();
        let mut tx = scoped::<R>(&user, Operation::Update)?
            .get_connection()?
            .begin()
            .await?;
        let result = tx
            .scope(async |tx| Ok(save::<R>(tx, &user, parent, &order, &versions).await))
            .await?;
        write::finish(tx, result).await?;
        #[cfg(feature = "activitylog")]
        crate::audit::targets::<R>(request, order.iter().copied());
        Response::json(
            StatusCode::OK,
            ApiResult::success(serde_json::json!({"ids":order})),
        )
    })
}

async fn save<R: Resource>(
    tx: &mut Transaction,
    user: &Value,
    parent: i64,
    order: &[i64],
    versions: &BTreeMap<i64, i64>,
) -> Result<(), HttpError> {
    let tree = R::TREE.ok_or_else(|| invalid("tree"))?;
    let position = tree.position.ok_or_else(|| invalid("tree"))?;
    let version = R::VERSION_COLUMN.ok_or_else(|| invalid("versions"))?;
    let mut writable = scoped::<R>(user, Operation::Update)?
        .group_predicates()
        .r#where(tree.parent, "=", parent);
    write::reserve(tx, &mut writable).await?;
    let mut visible = scoped::<R>(user, Operation::Index)?.group_predicates();
    if !tx.belongs_to(&visible.get_connection()?) {
        return Err(invalid("connection"));
    }
    if parent != 0
        && !visible
            .clone_query()
            .r#where("id", "=", parent)
            .exists()
            .await?
    {
        return Err(super::bad_record());
    }
    // 锁顺序与树的增删相同。缺项、越界、过期或部分可写均不执行排序。
    for query in [
        visible.r#where(tree.parent, "=", parent),
        writable.clone_query(),
    ] {
        let rows = query
            .select(["id", version])
            .order_by_column("id", "asc")
            .limit(101)
            .lock_for_update()
            .get_rows()
            .await?;
        if rows.len() != versions.len() {
            return Err(version::conflict());
        }
        for (row, (&id, &revision)) in rows.iter().zip(versions) {
            if row.try_get::<i64>("id")? != id || row.try_get::<i64>(version)? != revision {
                return Err(version::conflict());
            }
        }
    }
    for (index, &id) in order.iter().enumerate() {
        let n = index as i64 + 1;
        let revision = versions.get(&id).copied().ok_or_else(version::conflict)?;
        let values = serde_json::json!({(position):n});
        R::before_action(user, id, "reorder", &values).await?;
        if writable
            .clone_query()
            .r#where("id", "=", id)
            .r#where(version, "=", revision)
            .update(Values::new().set(position, n).set(
                version,
                revision.checked_add(1).ok_or_else(version::conflict)?,
            ))
            .await?
            != 1
        {
            return Err(version::conflict());
        }
        write::written::<R>(tx, user, id, Operation::Action("reorder")).await?;
    }
    Ok(())
}
