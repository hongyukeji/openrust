use indexmap::IndexMap;

use super::{Builder, subqueries::SourceKind};
use crate::database::{DatabaseError, DatabaseResult, Value, query::ValueOperand};

const TYPES: &[&str] = &[
    "select",
    "from",
    "join",
    "where",
    "groupBy",
    "having",
    "order",
    "union",
    "unionOrder",
];

/// 单个绑定值或一组绑定值，保留类型化参数而不拼接 SQL。
pub enum BindingValues {
    Value(Value),
    Values(Vec<Value>),
}

/// 可在查询副本中清除的 SQL 子句与分页状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryProperty {
    Columns,
    Joins,
    Wheres,
    Groups,
    Havings,
    Orders,
    Limit,
    Offset,
    Unions,
    UnionOrders,
    UnionLimit,
    UnionOffset,
    Distinct,
    Lock,
    GroupLimit,
    IndexHint,
}

impl QueryProperty {
    fn binding_kind(self) -> Option<&'static str> {
        match self {
            Self::Columns => Some("select"),
            Self::Joins => Some("join"),
            Self::Wheres => Some("where"),
            Self::Groups => Some("groupBy"),
            Self::Havings => Some("having"),
            Self::Orders => Some("order"),
            Self::Unions => Some("union"),
            Self::UnionOrders => Some("unionOrder"),
            _ => None,
        }
    }

    fn clear(self, query: &mut Builder<'_>) {
        match self {
            Self::Columns => query.columns.clear(),
            Self::Joins => query.joins.clear(),
            Self::Wheres => query.predicates = Default::default(),
            Self::Groups => query.groups.clear(),
            Self::Havings => query.havings = Default::default(),
            Self::Orders => query.orders.clear(),
            Self::Limit => query.limit = None,
            Self::Offset => query.offset = None,
            Self::Unions => query.unions.clear(),
            Self::UnionOrders => query.union_orders.clear(),
            Self::UnionLimit => query.union_limit = None,
            Self::UnionOffset => query.union_offset = None,
            Self::Distinct => query.distinct = Default::default(),
            Self::Lock => query.lock = None,
            Self::GroupLimit => query.group_limit = None,
            Self::IndexHint => query.index_hint = None,
        }
    }
}
impl<T: Into<Value>> From<T> for BindingValues {
    fn from(value: T) -> Self {
        Self::Value(value.into())
    }
}
impl<T: Into<Value>> From<Vec<T>> for BindingValues {
    fn from(values: Vec<T>) -> Self {
        Self::Values(values.into_iter().map(Into::into).collect())
    }
}
impl<T: Into<Value>, const N: usize> From<[T; N]> for BindingValues {
    fn from(values: [T; N]) -> Self {
        Self::Values(values.into_iter().map(Into::into).collect())
    }
}

#[derive(Clone)]
pub(in crate::database::query) struct Change {
    values: Vec<Value>,
    // 手动修改时已有的自动绑定前缀；之后新增的条件继续追加自己的绑定。
    prefix: usize,
}
impl Change {
    pub(in crate::database::query) fn apply(&self, values: &mut Vec<Value>, start: usize) {
        let suffix = values.split_off((start + self.prefix).min(values.len()));
        values.truncate(start);
        values.extend_from_slice(&self.values);
        values.extend(suffix);
    }
}
pub(super) type Changes = [Option<Change>; TYPES.len()];

#[derive(Clone)]
pub(super) struct RetainedSource {
    source: SourceKind,
    change: Option<Change>,
}

fn index(kind: Option<&str>) -> DatabaseResult<usize> {
    TYPES
        .iter()
        .position(|name| *name == kind.unwrap_or("where"))
        .ok_or(DatabaseError::InvalidQuery("绑定类别无效"))
}

impl Builder<'_> {
    /// 复制查询并清除指定属性，原有绑定可通过 `clone_without_bindings` 独立清除。
    pub fn clone_without(&mut self, properties: &[QueryProperty]) -> DatabaseResult<Builder<'_>> {
        let mut query = self.clone_query();
        for &property in properties {
            if let Some(kind) = property.binding_kind() {
                let kind_index = index(Some(kind))?;
                let mut values = query.natural_bindings(kind_index)?;
                query.change_bindings(kind_index, &mut values, 0);
                property.clear(&mut query);
                query = query.set_bindings(values, Some(kind))?;
            } else {
                property.clear(&mut query);
            }
        }
        Ok(query)
    }

    pub fn get_raw_bindings(&self) -> DatabaseResult<IndexMap<&'static str, Vec<Value>>> {
        self.preview(|query| {
            TYPES
                .iter()
                .enumerate()
                .map(|(kind, name)| {
                    let mut values = query.compile_natural_bindings(kind)?;
                    query.change_bindings(kind, &mut values, 0);
                    Ok((*name, values))
                })
                .collect()
        })
    }

    pub fn set_bindings(mut self, values: Vec<Value>, kind: Option<&str>) -> DatabaseResult<Self> {
        let kind = index(kind)?;
        let prefix = self.natural_bindings(kind)?.len();
        self.binding_changes.get_or_insert_default()[kind] = Some(Change { values, prefix });
        Ok(self)
    }

    pub fn add_binding(
        mut self,
        values: impl Into<BindingValues>,
        kind: Option<&str>,
    ) -> DatabaseResult<Self> {
        let kind_index = index(kind)?;
        let mut bindings = self.natural_bindings(kind_index)?;
        let prefix = bindings.len();
        self.change_bindings(kind_index, &mut bindings, 0);
        match values.into() {
            BindingValues::Value(value) => bindings.push(value),
            BindingValues::Values(values) => bindings.extend(values),
        }
        self.binding_changes.get_or_insert_default()[kind_index] = Some(Change {
            values: bindings,
            prefix,
        });
        Ok(self)
    }

    pub fn merge_bindings(mut self, query: &Builder<'_>) -> DatabaseResult<Self> {
        let incoming = query.get_raw_bindings()?;
        for (kind, values) in incoming {
            self = self.add_binding(values, Some(kind))?;
        }
        Ok(self)
    }

    /// 追加查询的 WHERE 条件和绑定，保留原有的 AND／OR 顺序。
    pub fn merge_wheres(mut self, query: &Builder<'_>) -> DatabaseResult<Self> {
        let kind = index(Some("where"))?;
        let mut values = self.natural_bindings(kind)?;
        self.change_bindings(kind, &mut values, 0);
        let mut incoming = query.natural_bindings(kind)?;
        query.change_bindings(kind, &mut incoming, 0);
        values.extend(incoming);
        self.predicates.extend(query.predicates.clone());
        self.set_bindings(values, Some("where"))
    }

    /// 从操作数中提取直接绑定的值。表达式的参数由编译该表达式的子句负责。
    pub fn clean_bindings(&self, operands: impl IntoIterator<Item = ValueOperand>) -> Vec<Value> {
        operands
            .into_iter()
            .filter_map(|operand| match operand {
                ValueOperand::Value(value) => Some(value),
                ValueOperand::Expression(_) | ValueOperand::Column(_) => None,
            })
            .collect()
    }

    /// 复制查询并清空指定类别的参数，保留其他类别及查询结构。
    pub fn clone_without_bindings(&mut self, kinds: &[&str]) -> DatabaseResult<Builder<'_>> {
        let mut query = self.clone_query();
        for kind in kinds {
            query = query.set_bindings(Vec::new(), Some(kind))?;
        }
        Ok(query)
    }

    pub(super) fn natural_bindings(&self, kind: usize) -> DatabaseResult<Vec<Value>> {
        self.preview(|query| query.compile_natural_bindings(kind))
    }

    fn compile_natural_bindings(&self, kind: usize) -> DatabaseResult<Vec<Value>> {
        let mut sql = String::new();
        let mut values = Vec::new();
        match kind {
            0 => {
                self.compile_distinct(&mut sql, &mut values)?;
                self.compile_columns(&self.columns, &mut sql, &mut values, true)?;
            }
            1 => {
                self.compile_retained_from(&mut values)?;
                self.source
                    .append_bindings(self.executor.compiler()?, &mut values)?;
            }
            2 => {
                for join in &self.joins {
                    join.compile(
                        self.executor.compiler()?,
                        self.source_qualifier(),
                        &mut sql,
                        &mut values,
                    )?;
                }
            }
            3 => self.predicates.compile(
                self.executor.compiler()?,
                self.source_qualifier(),
                &mut sql,
                &mut values,
            )?,
            4 => self.compile_columns(&self.groups, &mut sql, &mut values, false)?,
            5 => self.havings.compile(
                self.executor.compiler()?,
                self.source_qualifier(),
                &mut sql,
                &mut values,
            )?,
            6 => self.compile_orders(&self.orders, &mut sql, &mut values)?,
            7 => {
                for (_, query) in &self.unions {
                    values.extend(query.compile(self.executor.compiler()?)?.1);
                }
            }
            8 => self.compile_orders(&self.union_orders, &mut sql, &mut values)?,
            _ => unreachable!("内部绑定类别"),
        }
        Ok(values)
    }

    pub(super) fn change_bindings(&self, kind: usize, values: &mut Vec<Value>, start: usize) {
        if let Some(change) = self
            .binding_changes
            .as_ref()
            .and_then(|changes| changes[kind].as_ref())
        {
            change.apply(values, start);
        }
    }

    pub(super) fn compile_bound_orders(
        &self,
        sql: &mut String,
        values: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        let start = values.len();
        self.compile_orders(&self.orders, sql, values)?;
        self.change_bindings(6, values, start);
        Ok(())
    }

    pub(super) fn clear_binding_changes(&mut self, kind: usize) {
        if let Some(changes) = &mut self.binding_changes {
            changes[kind] = None;
        }
    }

    // 替换 FROM 后仍保留原有绑定，新来源的绑定接在其后。
    pub(super) fn replace_source(&mut self, source: SourceKind) {
        let previous = std::mem::replace(&mut self.source, source);
        let change = self
            .binding_changes
            .as_mut()
            .and_then(|changes| changes[1].take());
        if !matches!(previous, SourceKind::Table(_)) || change.is_some() {
            self.retained_from.push(RetainedSource {
                source: previous,
                change,
            });
        }
    }

    pub(super) fn compile_retained_from(&self, bindings: &mut Vec<Value>) -> DatabaseResult<()> {
        let start = bindings.len();
        for retained in &self.retained_from {
            retained
                .source
                .append_bindings(self.executor.compiler()?, bindings)?;
            if let Some(change) = &retained.change {
                change.apply(bindings, start);
            }
        }
        Ok(())
    }
}
