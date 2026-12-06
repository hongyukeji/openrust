use std::{any::Any, collections::BTreeMap, fmt, future::Future, marker::PhantomData};

use crate::database::{DatabaseResult, QueryDecode, Value};

use super::{Assignments, Attributes, Column, FillValue, Model};

/// 声明式模型在数据库写入前执行的钩子。
#[diagnostic::on_unimplemented(
    message = "模型 `{Self}` 声明了 `#[model(hooks)]`，需要实现 `Hooks`"
)]
pub trait Hooks: Sized + Send + Sync + 'static {
    /// 创建记录前读取或补齐待写列。返回错误可阻止本次创建。
    fn creating(_draft: &mut Draft<Self>) -> impl Future<Output = DatabaseResult<()>> + Send {
        async { Ok(()) }
    }

    /// 删除模型对应的记录前执行。返回错误可终止本次删除。
    fn deleting(&self) -> impl Future<Output = DatabaseResult<()>> + Send {
        async { Ok(()) }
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
        match assignments.__set(column, value.clone()) {
            Ok(()) => {
                self.fields.insert(column.name(), Box::new(value));
                self.changes.extend(assignments.__attributes());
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
