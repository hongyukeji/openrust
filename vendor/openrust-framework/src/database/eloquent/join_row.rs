use std::{fmt, marker::PhantomData, ops::Deref, sync::Arc};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::database::{DatabaseError, DatabaseResult, QueryDecode, Row, Value};

use super::{Attributes, Column, FillValue, Model, Morph, MorphType, relations::Pivot};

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
    fn __from_row(row: &Row) -> DatabaseResult<Self>;

    #[doc(hidden)]
    fn __from_pivot(pivot: &Pivot) -> DatabaseResult<Self>;
}

#[doc(hidden)]
pub struct JoinColumn {
    pub name: &'static str,
    pub selected: &'static str,
    pub required: bool,
}

/// 由中间表的类型列与主键列共同标识的多态模型。
pub struct MorphKey<E: Morph> {
    morph: MorphType<E>,
    key: E::Key,
}

impl<E: Morph> MorphKey<E> {
    #[must_use]
    pub const fn morph(&self) -> MorphType<E> {
        self.morph
    }

    #[must_use]
    pub const fn key(&self) -> &E::Key {
        &self.key
    }
}

impl<E: Morph<Key: QueryDecode>> MorphKey<E> {
    #[doc(hidden)]
    pub fn __decode(row: &Row, kind: &str, key: &str) -> DatabaseResult<Self> {
        Ok(Self {
            morph: row.try_get(kind)?,
            key: row.try_get(key)?,
        })
    }

    #[doc(hidden)]
    pub fn __from_pivot(
        table: &'static str,
        pivot: &Pivot,
        kind: &str,
        key: &str,
    ) -> DatabaseResult<Self> {
        Ok(Self {
            morph: __decode_join_column(table, pivot, kind)?,
            key: __decode_join_column(table, pivot, key)?,
        })
    }
}

impl<E: Morph<Key: Clone>> Clone for MorphKey<E> {
    fn clone(&self) -> Self {
        Self {
            morph: self.morph,
            key: self.key.clone(),
        }
    }
}

impl<E: Morph<Key: PartialEq>> PartialEq for MorphKey<E> {
    fn eq(&self, other: &Self) -> bool {
        self.morph == other.morph && self.key == other.key
    }
}

impl<E: Morph<Key: fmt::Debug>> fmt::Debug for MorphKey<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MorphKey")
            .field("type", &self.morph)
            .field("id", &self.key)
            .finish()
    }
}

#[derive(Serialize, Deserialize)]
struct MorphKeyJson<T, K> {
    #[serde(rename = "type")]
    morph: T,
    id: K,
}

impl<E: Morph> Serialize for MorphKey<E> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        MorphKeyJson {
            morph: self.morph,
            id: &self.key,
        }
        .serialize(serializer)
    }
}

impl<'de, E: Morph<Key: Deserialize<'de>>> Deserialize<'de> for MorphKey<E> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let MorphKeyJson { morph, id } = Deserialize::deserialize(deserializer)?;
        Ok(Self { morph, key: id })
    }
}

#[doc(hidden)]
pub trait JoinMorphField: 'static {
    type Row: JoinRow;
    type Enum: Morph;
    const TYPE: &'static str;
    const ID: &'static str;
}

/// 由 `#[join_row]` 公开的多态中间表字段，例如 `Tagging::taggable`。
pub struct JoinMorphColumns<F>(PhantomData<fn() -> F>);

impl<F> JoinMorphColumns<F> {
    #[doc(hidden)]
    #[must_use]
    pub const fn __new() -> Self {
        Self(PhantomData)
    }
}

impl<F> Clone for JoinMorphColumns<F> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<F> Copy for JoinMorphColumns<F> {}

impl<F: JoinMorphField> fmt::Debug for JoinMorphColumns<F> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("JoinMorphColumns")
            .field("table", &F::Row::TABLE)
            .field("type_column", &F::TYPE)
            .field("id_column", &F::ID)
            .finish()
    }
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
            Some(error) => Err(DatabaseError::Encode {
                operation: "转换中间表列值",
                source: Box::new(error),
                query: None,
            }),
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
    validate_insert_fields(table, columns, |name| {
        attributes
            .get(name)
            .is_some_and(|value| *value != Value::Null)
    })
}

pub(super) fn validate_insert_fields(
    table: &'static str,
    columns: &[JoinColumn],
    present: impl Fn(&str) -> bool,
) -> DatabaseResult<()> {
    if let Some(column) = columns
        .iter()
        .find(|column| column.required && !present(column.name))
    {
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
