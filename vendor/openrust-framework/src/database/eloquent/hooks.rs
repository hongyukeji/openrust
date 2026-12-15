use std::{any::Any, collections::BTreeMap, fmt, future::Future, marker::PhantomData};

use crate::{
    contracts::events::Event,
    database::{DatabaseResult, QueryDecode, Value},
    events::{EventError, EventResult, QueueableEvent},
    queue::{QueueError, QueueResult},
};

use super::{Assignments, Attributes, Column, FillValue, Model, ModelIdentifier};

/// 声明式模型在数据库写入前执行的钩子。
#[diagnostic::on_unimplemented(
    message = "模型 `{Self}` 声明了 `#[model(hooks)]`，需要实现 `Hooks`"
)]
pub trait Hooks: Sized + Send + Sync + 'static {
    /// 创建记录前读取或补齐待写列。返回错误可阻止本次创建。
    fn creating(_draft: &mut Draft<Self>) -> impl Future<Output = DatabaseResult<()>> + Send {
        async { Ok(()) }
    }

    /// 更新记录前读取变更并修改待写模型。返回错误会阻止写入并保留实例原有值。
    fn updating(
        &mut self,
        _changes: &Changes<Self>,
    ) -> impl Future<Output = DatabaseResult<()>> + Send {
        async { Ok(()) }
    }

    /// 删除模型对应的记录前执行。返回错误可终止本次删除。
    fn deleting(&self) -> impl Future<Output = DatabaseResult<()>> + Send {
        async { Ok(()) }
    }
}

/// 更新前后的类型化模型快照及发生变更的列。
#[derive(Clone)]
pub struct Changes<M>(Recorded<M>);

#[derive(Clone)]
enum Recorded<M> {
    Values {
        before: M,
        after: M,
        changes: Vec<Change>,
    },
    Columns(Vec<&'static str>),
}

/// 一个数据库列的旧值和新值。
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub column: &'static str,
    pub old: Value,
    pub new: Value,
}

impl<M: Model> Changes<M> {
    #[doc(hidden)]
    pub fn between(before: M, after: M) -> DatabaseResult<Self> {
        let changes = Self::differences(&before, &after)?;
        Ok(Self(Recorded::Values {
            before,
            after,
            changes,
        }))
    }

    pub(super) fn remains_changed(&self, model: &M) -> DatabaseResult<bool> {
        let Recorded::Values { before, .. } = &self.0 else {
            names_only()
        };
        Ok(!Self::differences(before, model)?.is_empty())
    }

    pub(super) fn into_before(self) -> M {
        let Recorded::Values { before, .. } = self.0 else {
            names_only()
        };
        before
    }

    pub(super) fn differences(before: &M, after: &M) -> DatabaseResult<Vec<Change>> {
        let old_fields = before.__declared_column_changes()?;
        let new_fields = after.__declared_column_changes()?;
        let mut changes = Vec::new();
        let state = after.state();
        for &column in M::__declared_columns() {
            let old = old_fields
                .get(column)
                .or_else(|| before.state().get_attribute(column));
            let new = new_fields
                .get(column)
                .or_else(|| state.get_attribute(column));
            let old = old.unwrap_or(&Value::Null);
            let new = new.unwrap_or(&Value::Null);
            if !super::casts::equivalent::<M>(
                column,
                new,
                old,
                state.connection.as_ref(),
                &state.casts,
            )? {
                changes.push(Change {
                    column,
                    old: old.clone(),
                    new: new.clone(),
                });
            }
        }
        Ok(changes)
    }
}

impl<M> Changes<M> {
    #[doc(hidden)]
    pub const fn columns_only(columns: Vec<&'static str>) -> Self {
        Self(Recorded::Columns(columns))
    }

    /// 判断声明列是否发生变更。
    pub fn has<T>(&self, column: Column<M, T>) -> bool {
        self.columns().any(|name| name == column.name())
    }

    /// 按模型声明顺序返回变更列名。
    pub fn columns(&self) -> impl Iterator<Item = &'static str> + '_ {
        let (changes, columns): (&[Change], &[&'static str]) = match &self.0 {
            Recorded::Values { changes, .. } => (changes, &[]),
            Recorded::Columns(columns) => (&[], columns),
        };
        changes
            .iter()
            .map(|change| change.column)
            .chain(columns.iter().copied())
    }

    /// 读取声明列在更新前的值。
    ///
    /// # Panics
    ///
    /// 只有列名的快照或没有字段访问器的列不可读取值。
    #[track_caller]
    pub fn old<T>(&self, column: Column<M, T>) -> &T {
        match &self.0 {
            Recorded::Values { before, .. } => column.read_field(before),
            Recorded::Columns(_) => names_only(),
        }
    }

    /// 读取声明列在更新后的值。
    ///
    /// # Panics
    ///
    /// 只有列名的快照或没有字段访问器的列不可读取值。
    #[expect(clippy::new_ret_no_self, reason = "读取新值，与 old 对应")]
    #[track_caller]
    pub fn new<T>(&self, column: Column<M, T>) -> &T {
        match &self.0 {
            Recorded::Values { after, .. } => column.read_field(after),
            Recorded::Columns(_) => names_only(),
        }
    }

    /// 判断快照中是否有变更。
    pub fn is_empty(&self) -> bool {
        self.columns().next().is_none()
    }

    /// 按模型声明顺序遍历变更及其数据库值。
    ///
    /// # Panics
    ///
    /// 只有列名的快照无法遍历值。
    #[track_caller]
    pub fn iter(&self) -> std::slice::Iter<'_, Change> {
        match &self.0 {
            Recorded::Values { changes, .. } => changes.iter(),
            Recorded::Columns(_) => names_only(),
        }
    }
}

#[track_caller]
fn names_only() -> ! {
    panic!("更新快照只有列名，无法读取字段值")
}

impl<'a, M> IntoIterator for &'a Changes<M> {
    type Item = &'a Change;
    type IntoIter = std::slice::Iter<'a, Change>;

    #[track_caller]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<M> fmt::Debug for Changes<M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(self.columns()).finish()
    }
}

/// 声明式模型插入成功后的快照。
#[derive(Clone, Debug)]
pub struct Created<M> {
    pub model: M,
}

/// 声明式模型删除时的快照。删除后无法按主键恢复，因此不支持入队。
///
/// ```compile_fail,E0277
/// use openrust::{model::{Deleted, Model}, queue::Queueable};
///
/// fn require_queued<T: Queueable>() {}
/// fn register<M: Model + Clone>() {
///     require_queued::<Deleted<M>>();
/// }
/// ```
#[derive(Clone, Debug)]
pub struct Deleted<M> {
    pub model: M,
}

/// 声明式模型实例写入变更后发出的类型化事件。
#[derive(Clone, Debug)]
pub struct Updated<M> {
    /// 更新后的模型。队列 Worker 从数据库重新读取模型。
    pub model: M,
    /// 实际变更的列。队列 Worker 的快照仅含列名。
    pub changes: Changes<M>,
}

impl<M: Model> Created<M> {
    /// 本模型创建事件的注册名称。
    pub fn event_name() -> &'static str {
        std::any::type_name::<Self>()
    }
}

impl<M: Model> Event for Created<M> {
    fn name(&self) -> &str {
        Self::event_name()
    }
}

impl<M: Model> QueueableEvent for Created<M> {
    const AFTER_COMMIT: Option<bool> = Some(true);

    fn encode_queued(&self) -> EventResult<serde_json::Value> {
        let model = ModelIdentifier::capture(&self.model)
            .map_err(|_| EventError::InvalidPayload)?
            .without_relations();
        serde_json::to_value(QueuedCreation { model }).map_err(|_| EventError::InvalidPayload)
    }

    async fn restore_queued(payload: serde_json::Value) -> QueueResult<Self> {
        let payload: QueuedCreation<M> =
            serde_json::from_value(payload).map_err(|_| QueueError::InvalidPayload)?;
        Ok(Self {
            model: payload.model.restore_for_job().await?,
        })
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(bound = "")]
struct QueuedCreation<M: Model> {
    model: ModelIdentifier<M>,
}

impl<M: Model> Event for Deleted<M> {
    fn name(&self) -> &str {
        std::any::type_name::<Self>()
    }
}

impl<M: Model> Updated<M> {
    /// 本模型更新事件的注册名称。
    pub fn event_name() -> &'static str {
        std::any::type_name::<Self>()
    }
}

impl<M: Model> Event for Updated<M> {
    fn name(&self) -> &str {
        Self::event_name()
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(bound = "")]
struct QueuedUpdate<M: Model> {
    model: ModelIdentifier<M>,
    changes: Vec<String>,
}

impl<M: Model> QueueableEvent for Updated<M> {
    const AFTER_COMMIT: Option<bool> = Some(true);

    fn encode_queued(&self) -> EventResult<serde_json::Value> {
        let payload = QueuedUpdate {
            model: ModelIdentifier::capture(&self.model)
                .map_err(|_| EventError::InvalidPayload)?
                .without_relations(),
            changes: self.changes.columns().map(str::to_owned).collect(),
        };
        serde_json::to_value(payload).map_err(|_| EventError::InvalidPayload)
    }

    async fn restore_queued(payload: serde_json::Value) -> QueueResult<Self> {
        let payload: QueuedUpdate<M> =
            serde_json::from_value(payload).map_err(|_| QueueError::InvalidPayload)?;
        let columns = M::__declared_columns();
        let changes = payload
            .changes
            .iter()
            .map(|name| {
                columns
                    .iter()
                    .copied()
                    .find(|column| *column == name)
                    .ok_or(QueueError::InvalidPayload)
            })
            .collect::<QueueResult<_>>()?;
        Ok(Self {
            model: payload.model.restore_for_job().await?,
            changes: Changes::columns_only(changes),
        })
    }
}

/// 创建钩子可读取和修改的类型化待写列。
pub struct Draft<M> {
    fields: BTreeMap<&'static str, Box<dyn Any + Send + Sync>>,
    changes: Attributes,
    error: Option<crate::database::DatabaseError>,
    model: PhantomData<fn() -> M>,
}

impl<M> Draft<M> {
    /// 返回待写列的值。可空列显式设置为 NULL 时返回 `Some(&None)`。
    pub fn get<T: 'static>(&self, column: Column<M, T>) -> Option<&T> {
        self.fields.get(column.name())?.downcast_ref()
    }

    #[doc(hidden)]
    pub fn __include<T: QueryDecode + Send + Sync + 'static>(
        &mut self,
        column: Column<M, T>,
        value: &Value,
    ) {
        if let Ok(value) = T::decode_query_value(value.clone()) {
            self.fields.insert(column.name(), Box::new(value));
        }
    }

    #[doc(hidden)]
    pub fn __changes(self) -> DatabaseResult<Attributes> {
        if let Some(error) = self.error {
            return Err(error);
        }
        Ok(self.changes)
    }
}

impl<M: Model> Draft<M> {
    /// 设置一个待写列，覆盖该列之前的值。
    pub fn set<T: FillValue<T> + Clone + Sync + 'static>(
        &mut self,
        column: Column<M, T>,
        value: T,
    ) {
        let mut assignments = Assignments::new();
        match assignments
            .__set(column, value.clone())
            .and_then(|()| assignments.__attributes())
        {
            Ok(attributes) => {
                self.fields.insert(column.name(), Box::new(value));
                self.changes.extend(attributes);
            }
            Err(error) => {
                self.error.get_or_insert(error);
            }
        }
    }
}

impl<M> Default for Draft<M> {
    fn default() -> Self {
        Self {
            fields: BTreeMap::new(),
            changes: Attributes::new(),
            error: None,
            model: PhantomData,
        }
    }
}

impl<M> fmt::Debug for Draft<M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Draft")
            .field("columns", &self.fields.keys())
            .finish()
    }
}
