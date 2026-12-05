use std::{marker::PhantomData, ops::Deref, sync::Arc};

use serde::{Deserialize, Serialize};

use crate::database::{AnyRow, DatabaseError, DatabaseResult, QueryDecode, Value};

use super::{Attributes, Column, FillValue, Model, relations::Pivot};

/// 多对多关系中连接两个模型的行。用 `#[join_row]` 声明列。
pub trait JoinRow: Clone + Serialize + Send + Sync + 'static {
    const TABLE: &'static str;

    #[doc(hidden)]
    const __COLUMNS: &'static [JoinColumn];
    #[doc(hidden)]
    const __CREATED_AT: Option<&'static str>;
    #[doc(hidden)]
    const __UPDATED_AT: Option<&'static str>;

    #[doc(hidden)]
    fn __from_row(row: &AnyRow) -> DatabaseResult<Self>;

    #[doc(hidden)]
    fn __from_pivot(pivot: &Pivot) -> DatabaseResult<Self>;
}

#[doc(hidden)]
pub struct JoinColumn {
    pub name: &'static str,
    pub selected: &'static str,
    pub required: bool,
}

/// 关联模型及连接到父模型的中间表行。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joined<N, J> {
    #[serde(flatten)]
    pub model: N,
    pub join: J,
}

impl<N, J> Deref for Joined<N, J> {
    type Target = N;

    fn deref(&self) -> &N {
        &self.model
    }
}

/// 传给中间表写入的类型化列值。
#[derive(Debug)]
#[must_use]
pub struct JoinValues<J: JoinRow> {
    attributes: Attributes,
    error: Option<Arc<DatabaseError>>,
    row: PhantomData<fn() -> J>,
}

impl<J: JoinRow> Clone for JoinValues<J> {
    fn clone(&self) -> Self {
        Self {
            attributes: self.attributes.clone(),
            error: self.error.clone(),
            row: PhantomData,
        }
    }
}

impl<J: JoinRow> Default for JoinValues<J> {
    fn default() -> Self {
        Self {
            attributes: Attributes::new(),
            error: None,
            row: PhantomData,
        }
    }
}

impl<J: JoinRow> JoinValues<J> {
    /// 设置一个中间表列。重复设置时使用最后一个值。
    pub fn set<T>(mut self, column: Column<J, T>, value: impl FillValue<T>) -> Self {
        match value.fill_value() {
            Ok(value) => {
                self.attributes.insert(column.name().to_owned(), value);
            }
            Err(error) => {
                self.error.get_or_insert_with(|| Arc::new(error));
            }
        }
        self
    }

    #[doc(hidden)]
    pub fn __extend(mut self, source: impl Into<Self>) -> Self {
        let source = source.into();
        self.attributes.extend(source.attributes);
        self.error = self.error.or(source.error);
        self
    }

    pub(super) fn attributes(self) -> DatabaseResult<Attributes> {
        match self.error {
            Some(error) => Err(DatabaseError::driver("转换中间表列值")(
                sqlx::Error::Encode(Box::new(error)),
            )),
            None => Ok(self.attributes),
        }
    }
}

#[doc(hidden)]
pub fn __decode_join_column<T: QueryDecode>(
    table: &'static str,
    pivot: &Pivot,
    name: &str,
) -> DatabaseResult<T> {
    let value =
        pivot
            .get_attribute(name)
            .cloned()
            .ok_or_else(|| DatabaseError::MissingAttribute {
                model: table,
                attribute: name.to_owned(),
            })?;
    T::decode_query_value(value)
}

pub(super) fn validate_insert(
    table: &'static str,
    columns: &[JoinColumn],
    attributes: &Attributes,
) -> DatabaseResult<()> {
    if let Some(column) = columns.iter().find(|column| {
        column.required
            && attributes
                .get(column.name)
                .is_none_or(|value| *value == Value::Null)
    }) {
        return Err(DatabaseError::MissingAttribute {
            model: table,
            attribute: column.name.to_owned(),
        });
    }
    Ok(())
}

pub(super) fn read_join_row<M: Model, J: JoinRow>(model: &M, accessor: &str) -> DatabaseResult<J> {
    let pivot = model
        .get_relation::<Pivot>(accessor)
        .ok_or(DatabaseError::InvalidQuery("模型缺少中间表记录"))?;
    if pivot.get_table() != J::TABLE {
        return Err(DatabaseError::InvalidQuery("中间表记录与声明的表名不匹配"));
    }
    J::__from_pivot(pivot)
}
