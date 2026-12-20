use super::{Field, FieldType, Operation, Resource, invalid, scoped};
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
}

impl Tree {
    pub const fn new(table: &'static str, parent: &'static str, label: &'static str) -> Self {
        Self {
            table,
            parent,
            label,
        }
    }

    pub(super) fn valid<R: Resource>(
        self,
        grid: &[&Field],
        form: &[&Field],
        detail: &[&Field],
    ) -> bool {
        let keys = [self.parent, self.label];
        !self.table.is_empty()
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
