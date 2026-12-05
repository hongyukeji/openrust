use std::marker::PhantomData;

use crate::{
    database::{
        DatabaseError, DatabaseResult, Json, JsonElement, Value,
        query::{Column as Expression, ColumnBinding, Conditions, col},
    },
    encryption::{Encryptable, Encrypted},
};

use super::{
    Model,
    casts::{self, AttributeCast, EncryptedCast, TypedEncryptedCast},
};

/// 声明模型列的名称和值类型，供类型化条件和数据库规则使用。
pub struct Column<M, T> {
    name: &'static str,
    table: Option<&'static str>,
    marker: PhantomData<fn() -> (M, T)>,
}

/// 批量写入接受的模型列，支持同类型数组或最多六列的异类型元组。
pub trait Columns<M> {
    fn names(self) -> Vec<&'static str>;
}

impl<M, T, const N: usize> Columns<M> for [Column<M, T>; N] {
    fn names(self) -> Vec<&'static str> {
        self.into_iter().map(Column::name).collect()
    }
}

macro_rules! column_tuples {
    ($(($($ty:ident $index:tt),+)),+ $(,)?) => {$(
        impl<M, $($ty),+> Columns<M> for ($(Column<M, $ty>,)+) {
            fn names(self) -> Vec<&'static str> {
                vec![$(self.$index.name()),+]
            }
        }
    )+};
}

column_tuples!(
    (A 0),
    (A 0, B 1),
    (A 0, B 1, C 2),
    (A 0, B 1, C 2, D 3),
    (A 0, B 1, C 2, D 3, E 4),
    (A 0, B 1, C 2, D 3, E 4, F 5),
);

impl<M, T> Column<M, T> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            table: None,
            marker: PhantomData,
        }
    }

    #[doc(hidden)]
    pub const fn __join_column(table: &'static str, name: &'static str) -> Self {
        Self {
            name,
            table: Some(table),
            marker: PhantomData,
        }
    }

    #[doc(hidden)]
    pub const fn __model(table: &'static str, name: &'static str) -> Self {
        Self {
            name,
            table: Some(table),
            marker: PhantomData,
        }
    }

    pub const fn name(self) -> &'static str {
        self.name
    }

    /// 将列与兼容的值比较，并把值作为查询参数绑定。
    pub fn eq(self, value: impl IntoColumnValue<T>) -> Conditions {
        match value.into_binding() {
            Ok(value) => Expression::from(self).eq(value),
            Err(error) => Conditions::failed_binding(error),
        }
    }

    /// 按声明列升序排列。
    pub fn asc(self) -> crate::database::query::Order {
        Expression::from(self).asc()
    }

    /// 按声明列降序排列。
    pub fn desc(self) -> crate::database::query::Order {
        Expression::from(self).desc()
    }
}

impl<M, T> Column<M, Option<T>> {
    pub fn is_null(self) -> Conditions {
        Expression::from(self).is_null()
    }
}

impl<M: Model, T: Encryptable> Column<M, Encrypted<T>> {
    /// 用于模型 `casts()` 的加密声明。
    pub const fn encrypted_cast(self) -> (&'static str, AttributeCast) {
        (
            self.name,
            AttributeCast::Encrypted(EncryptedCast::Typed(TypedEncryptedCast::new::<T>(false))),
        )
    }

    /// 显式读取加密列的明文及密钥状态。
    pub fn read(self, model: &M) -> DatabaseResult<Encrypted<T>> {
        casts::read_encrypted(model, self.name, false)?
            .ok_or(DatabaseError::InvalidQuery("非空加密列缺少值"))
    }
}

impl<M: Model, T: Encryptable> Column<M, Option<Encrypted<T>>> {
    /// 用于模型 `casts()` 的可空加密声明。
    pub const fn encrypted_cast(self) -> (&'static str, AttributeCast) {
        (
            self.name,
            AttributeCast::Encrypted(EncryptedCast::Typed(TypedEncryptedCast::new::<T>(true))),
        )
    }

    /// 显式读取可空加密列。
    pub fn read(self, model: &M) -> DatabaseResult<Option<Encrypted<T>>> {
        casts::read_encrypted(model, self.name, true)
    }
}

/// 声明按 JSON 存储并支持路径查询的模型字段类型。
#[doc(hidden)]
pub trait JsonColumnType {}

impl JsonColumnType for serde_json::Value {}
impl JsonColumnType for serde_json::Map<String, serde_json::Value> {}
impl<T> JsonColumnType for Json<T> {}
impl<T: JsonElement> JsonColumnType for Vec<T> {}
impl<T: JsonColumnType> JsonColumnType for Option<T> {}

impl<M: Model, T: JsonColumnType> Column<M, T> {
    /// 读取 JSON 路径。用 `->` 分隔键，用 `[n]` 指定数组位置。
    #[must_use]
    pub fn path(self, path: impl AsRef<str>) -> Expression {
        let path = path.as_ref().trim_start_matches("->");
        col(format!("{}.{}->{path}", M::metadata().table, self.name))
    }

    /// 判断模型 JSON 列是否包含指定内容。
    pub fn json_contains(self, value: impl serde::Serialize) -> Conditions {
        self.qualified().json_contains(value)
    }

    /// 读取模型 JSON 数组长度。
    #[must_use]
    pub fn json_length(self) -> Expression {
        self.qualified().json_length()
    }

    fn qualified(self) -> Expression {
        col(format!("{}.{}", M::metadata().table, self.name))
    }
}

impl<M, T> Clone for Column<M, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<M, T> Copy for Column<M, T> {}

impl<M, T> From<Column<M, T>> for Expression {
    fn from(column: Column<M, T>) -> Self {
        match column.table {
            Some(table) => col(format!("{table}.{}", column.name)),
            None => col(column.name),
        }
    }
}

#[doc(hidden)]
pub trait IntoColumnValue<T> {
    fn into_binding(self) -> DatabaseResult<Value>;
}

impl<T, V: ColumnInput<T> + TryInto<Value>> IntoColumnValue<T> for V
where
    V::Error: Into<DatabaseError>,
{
    fn into_binding(self) -> DatabaseResult<Value> {
        self.try_into().map_err(Into::into)
    }
}

impl<T> IntoColumnValue<T> for ColumnBinding {
    fn into_binding(self) -> DatabaseResult<Value> {
        Ok(self.0)
    }
}

/// 声明字段可以与模型列比较的 Rust 类型组合。
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "输入字段类型 `{Self}` 无法与模型列类型 `{T}` 比较",
    note = "请使用相同或兼容的字段类型，或指定明确的表名及列名"
)]
pub trait ColumnInput<T> {}

impl<T> ColumnInput<T> for T {}
impl<T> ColumnInput<Option<T>> for T {}
impl<T> ColumnInput<T> for Option<T> {}
impl<T> ColumnInput<T> for &T {}
impl<T> ColumnInput<Option<T>> for &T {}

macro_rules! numeric_column_inputs {
    ($($column:ty: $($value:ty),*;)*) => {$($(
        impl ColumnInput<$column> for $value {}
        impl ColumnInput<Option<$column>> for $value {}
        impl ColumnInput<$column> for Option<$value> {}
        impl ColumnInput<Option<$column>> for Option<$value> {}
    )*)*};
}

numeric_column_inputs! {
    i16: i8, i32, i64, u8, u16, u32, u64;
    i32: i8, i16, i64, u8, u16, u32, u64;
    i64: i8, i16, i32, u8, u16, u32, u64;
    u16: i8, i16, i32, i64, u8, u32, u64;
    u32: i8, i16, i32, i64, u8, u16, u64;
    u64: i8, i16, i32, i64, u8, u16, u32;
    f32: f64;
    f64: f32;
}

impl ColumnInput<String> for &str {}
impl ColumnInput<Option<String>> for &str {}
