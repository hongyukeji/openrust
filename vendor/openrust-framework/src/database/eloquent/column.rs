use std::marker::PhantomData;

use crate::{
    database::{
        DatabaseError, DatabaseResult, Json, JsonElement, QueryDecode, Value,
        query::{
            Builder as QueryBuilder, Column as Expression, ColumnBinding, Conditions,
            InOrderOfColumn, ValueOperand, col,
        },
    },
    encryption::{Encryptable, Encrypted},
};

use super::{
    Model, QueryTable,
    casts::{self, AttributeCast, EncryptedCast, TypedEncryptedCast},
};

/// 声明模型列的名称和值类型，供类型化条件和数据库规则使用。
pub struct Column<M, T> {
    name: &'static str,
    table: Option<&'static str>,
    read: Option<fn(&M) -> &T>,
    marker: PhantomData<fn() -> (M, T)>,
}

/// 支持模式匹配的文本列类型，包含文本 Newtype 和可空文本列。
#[doc(hidden)]
pub trait __Text {}

impl __Text for String {}

impl<T: __Text> __Text for Option<T> {}

impl<M, T: __Text> Column<M, T> {
    /// 匹配含 `%` 和 `_` 通配符的文本模式。
    pub fn like(self, pattern: impl AsRef<str>) -> Conditions {
        self.expr().like(pattern.as_ref())
    }

    /// 匹配区分大小写的文本模式。
    pub fn like_case_sensitive(self, pattern: impl AsRef<str>) -> Conditions {
        self.expr().like_case_sensitive(pattern.as_ref())
    }

    /// 匹配字面前缀。
    pub fn starts_with(self, text: impl AsRef<str>) -> Conditions {
        self.expr().starts_with(text)
    }

    /// 匹配字面后缀。
    pub fn ends_with(self, text: impl AsRef<str>) -> Conditions {
        self.expr().ends_with(text)
    }

    /// 匹配包含指定字面文本的值。
    pub fn contains(self, text: impl AsRef<str>) -> Conditions {
        self.expr().contains(text)
    }
}

/// 可从声明列提取日期的模型字段类型。
#[doc(hidden)]
pub trait __Date {}

/// 可从声明列提取时间的模型字段类型。
#[doc(hidden)]
pub trait __Time {}

/// 可与应用时钟比较的声明式时间戳字段类型。
#[doc(hidden)]
pub trait __Timestamp {}

/// 可用于余弦距离表达式的声明式向量列类型。
#[doc(hidden)]
pub trait __Vector {}

impl __Vector for crate::database::Vector {}

impl<T: __Vector> __Vector for Option<T> {}

impl<M, T: __Vector> Column<M, T> {
    /// 计算声明列与给定嵌入之间的余弦距离。
    #[must_use]
    pub fn cosine_distance(self, embedding: &[f32]) -> Expression {
        self.expr().cosine_distance(embedding)
    }
}

macro_rules! temporal_column_types {
    ($capability:ident: $($ty:ty),+ $(,)?) => {
        $(impl $capability for $ty {})+
        impl<T: $capability> $capability for Option<T> {}
    };
}

temporal_column_types!(__Date: jiff::Timestamp, jiff::Zoned, jiff::civil::Date, jiff::civil::DateTime);
temporal_column_types!(__Time: jiff::Timestamp, jiff::Zoned, jiff::civil::Time, jiff::civil::DateTime);
temporal_column_types!(__Timestamp: jiff::Timestamp, jiff::Zoned);

impl<M, T: __Date> Column<M, T> {
    /// 提取日期部分。
    #[must_use]
    pub fn date(self) -> Expression {
        self.expr().date()
    }

    /// 提取年份，返回整数。
    #[must_use]
    pub fn year(self) -> Expression {
        self.expr().year()
    }

    /// 提取月份，返回 1 到 12 的整数。
    #[must_use]
    pub fn month(self) -> Expression {
        self.expr().month()
    }

    /// 提取月内日，返回 1 到 31 的整数。
    #[must_use]
    pub fn day(self) -> Expression {
        self.expr().day()
    }
}

impl<M, T: __Time> Column<M, T> {
    /// 提取时间部分。
    #[must_use]
    pub fn time(self) -> Expression {
        self.expr().time()
    }
}

impl<M, T: __Timestamp> Column<M, T> {
    /// 匹配早于构造条件时的应用时钟的值。必须在应用作用域内调用。
    #[track_caller]
    pub fn is_past(self) -> Conditions {
        self.expr().is_past()
    }

    /// 匹配晚于构造条件时的应用时钟的值。必须在应用作用域内调用。
    #[track_caller]
    pub fn is_future(self) -> Conditions {
        self.expr().is_future()
    }

    /// 匹配应用时钟当时的 UTC 日期。必须在应用作用域内调用。
    #[track_caller]
    pub fn is_today(self) -> Conditions {
        self.expr().is_today()
    }

    /// 匹配早于应用时钟当时 UTC 日期的值。必须在应用作用域内调用。
    #[track_caller]
    pub fn is_before_today(self) -> Conditions {
        self.expr().is_before_today()
    }

    /// 匹配晚于应用时钟当时 UTC 日期的值。必须在应用作用域内调用。
    #[track_caller]
    pub fn is_after_today(self) -> Conditions {
        self.expr().is_after_today()
    }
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
            read: None,
            marker: PhantomData,
        }
    }

    #[doc(hidden)]
    pub const fn __join_column(table: &'static str, name: &'static str) -> Self {
        Self {
            name,
            table: Some(table),
            read: None,
            marker: PhantomData,
        }
    }

    #[doc(hidden)]
    pub const fn __model(table: &'static str, name: &'static str) -> Self {
        Self::__join_column(table, name)
    }

    #[doc(hidden)]
    pub const fn __declared(table: &'static str, name: &'static str, read: fn(&M) -> &T) -> Self {
        Self {
            name,
            table: Some(table),
            read: Some(read),
            marker: PhantomData,
        }
    }

    #[track_caller]
    pub(super) fn read_field(self, model: &M) -> &T {
        self.read.expect("请使用模型声明的列读取类型化变更")(model)
    }

    pub const fn name(self) -> &'static str {
        self.name
    }

    /// 返回可用于底层查询的限定列表达式。
    pub fn expr(self) -> Expression {
        match self.table {
            Some(table) => col(format!("{table}.{}", self.name)),
            None => col(self.name),
        }
    }

    /// 统计列中的非空值。
    pub fn count(self) -> Expression {
        self.expr().count()
    }

    /// 统计列中不同的非空值。
    pub fn count_distinct(self) -> Expression {
        self.expr().count_distinct()
    }

    /// 对列值求和。
    pub fn sum(self) -> Expression {
        self.expr().sum()
    }

    /// 对列值求平均值。
    pub fn avg(self) -> Expression {
        self.expr().avg()
    }

    /// 返回列中的最小值。
    pub fn min(self) -> Expression {
        self.expr().min()
    }

    /// 返回列中的最大值。
    pub fn max(self) -> Expression {
        self.expr().max()
    }

    /// 匹配与指定值、兼容列或标量子查询相等的行。传入空值时匹配 SQL NULL。
    pub fn eq<K>(self, value: impl IntoColumnOperand<T, K>) -> Conditions {
        self.compare("=", value)
    }

    /// 匹配不等于指定值的行。传入空值时匹配非 NULL 行。
    pub fn ne<K>(self, value: impl IntoColumnOperand<T, K>) -> Conditions {
        self.compare("!=", value)
    }

    /// 比较两个值是否不同。两个值都为 NULL 时视为相同。
    pub fn is_distinct_from<K>(self, value: impl IntoColumnOperand<T, K>) -> Conditions {
        value
            .into_operand()
            .map_or_else(Conditions::failed_binding, |value| {
                !Conditions::default().where_null_safe_equals_operands(
                    Expression::from(self),
                    value,
                    false,
                )
            })
    }

    /// 匹配小于指定值的行。
    pub fn lt<K>(self, value: impl IntoColumnOperand<T, K>) -> Conditions {
        self.compare("<", value)
    }

    /// 匹配小于或等于指定值的行。
    pub fn le<K>(self, value: impl IntoColumnOperand<T, K>) -> Conditions {
        self.compare("<=", value)
    }

    /// 匹配大于指定值的行。
    pub fn gt<K>(self, value: impl IntoColumnOperand<T, K>) -> Conditions {
        self.compare(">", value)
    }

    /// 匹配大于或等于指定值的行。
    pub fn ge<K>(self, value: impl IntoColumnOperand<T, K>) -> Conditions {
        self.compare(">=", value)
    }

    /// 匹配落在两个界限之内的行，包含界限值。
    pub fn between<L, H>(
        self,
        low: impl IntoColumnOperand<T, L>,
        high: impl IntoColumnOperand<T, H>,
    ) -> Conditions {
        let bounds = low
            .into_operand()
            .and_then(|low| Ok([low, high.into_operand()?]));
        bounds.map_or_else(Conditions::failed_binding, |bounds| {
            Conditions::between_operands(self.into(), bounds)
        })
    }

    /// 匹配值列表或单列子查询中的值。空列表不匹配任何行。
    pub fn is_in<K>(self, values: impl IntoColumnList<T, K>) -> Conditions {
        let column = self.into();
        values
            .into_membership(column)
            .unwrap_or_else(Conditions::failed_binding)
    }

    /// 匹配值列表或单列子查询之外的值。空列表匹配所有行。
    pub fn is_not_in<K>(self, values: impl IntoColumnList<T, K>) -> Conditions {
        !self.is_in(values)
    }

    fn compare<K>(self, operator: &'static str, value: impl IntoColumnOperand<T, K>) -> Conditions {
        value
            .into_operand()
            .map_or_else(Conditions::failed_binding, |value| {
                match (operator, value) {
                    ("=", ValueOperand::Value(value)) => self.equal(value),
                    ("!=", ValueOperand::Value(value)) => self.expr().ne(value),
                    (operator, value) => Conditions::compare_operands(self.expr(), operator, value),
                }
            })
    }

    fn equal(self, value: Value) -> Conditions {
        match self.expr() {
            Expression::Identifier(column) => Conditions::typed_equality(column, value),
            expression => expression.eq(value),
        }
    }

    /// 按声明列升序排列。
    pub fn asc(self) -> crate::database::query::Order
    where
        T: QueryDecode,
    {
        self.order(crate::database::Direction::Asc)
    }

    /// 按声明列降序排列。
    pub fn desc(self) -> crate::database::query::Order
    where
        T: QueryDecode,
    {
        self.order(crate::database::Direction::Desc)
    }

    pub fn order(self, direction: crate::database::Direction) -> crate::database::query::Order
    where
        T: QueryDecode,
    {
        crate::database::query::Order::column(self.expr(), direction.as_str(), T::NULLABLE)
    }
}

impl<M, T> Column<M, Option<T>> {
    pub fn is_null(self) -> Conditions {
        self.equal(Value::Null)
    }

    /// 匹配非 NULL 行。
    pub fn is_not_null(self) -> Conditions {
        !self.is_null()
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

/// 可用于模型时间排序的声明列，或应用显式提供的可选表达式。
pub trait OrderColumn<M: Model> {
    #[doc(hidden)]
    fn into_order_column(self) -> Option<Expression>;
}

impl<M: Model> OrderColumn<M> for Option<Expression> {
    fn into_order_column(self) -> Option<Expression> {
        self
    }
}

impl<M: Model, C: QueryTable<M>, T> OrderColumn<M> for Column<C, T> {
    fn into_order_column(self) -> Option<Expression> {
        Some(self.expr())
    }
}

impl<M, T, V: IntoColumnValue<T>> InOrderOfColumn<V> for Column<M, T> {
    fn order_matches(self, values: impl IntoIterator<Item = V>) -> Vec<Conditions> {
        values.into_iter().map(|value| self.eq(value)).collect()
    }
}

impl<M, T> From<Column<M, T>> for Expression {
    fn from(column: Column<M, T>) -> Self {
        column.expr()
    }
}

impl<M, T> From<&Column<M, T>> for Expression {
    fn from(column: &Column<M, T>) -> Self {
        column.expr()
    }
}

impl<M, T: QueryDecode> From<Column<M, T>> for crate::database::query::Order {
    fn from(column: Column<M, T>) -> Self {
        column.asc()
    }
}

impl<M, T: QueryDecode> From<&Column<M, T>> for crate::database::query::Order {
    fn from(column: &Column<M, T>) -> Self {
        column.asc()
    }
}

/// 声明式模型查询可读取的类型化列或普通查询列。
pub trait DeclaredProjection<M: Model>: Into<Expression> {
    type Item;
    type First;

    #[doc(hidden)]
    const TYPED: bool;

    #[doc(hidden)]
    fn decode(value: Value) -> DatabaseResult<Self::Item>;

    #[doc(hidden)]
    fn decode_first(value: Option<Value>) -> DatabaseResult<Self::First>;
}

impl<M: Model, C: QueryTable<M>, T: QueryDecode> DeclaredProjection<M> for Column<C, T> {
    type Item = T;
    type First = Option<T>;

    const TYPED: bool = true;

    fn decode(value: Value) -> DatabaseResult<T> {
        T::decode_query_value(value)
    }

    fn decode_first(value: Option<Value>) -> DatabaseResult<Option<T>> {
        value.map(T::decode_query_value).transpose()
    }
}

macro_rules! raw_projections {
    ($($column:ty),+ $(,)?) => {$(
        impl<M: Model> DeclaredProjection<M> for $column {
            type Item = Value;
            type First = Value;

            const TYPED: bool = false;

            fn decode(value: Value) -> DatabaseResult<Value> {
                Ok(value)
            }

            fn decode_first(value: Option<Value>) -> DatabaseResult<Value> {
                Ok(value.unwrap_or(Value::Null))
            }
        }
    )+};
}

raw_projections!(
    &str,
    String,
    &String,
    Expression,
    crate::database::query::Expression
);

#[doc(hidden)]
pub trait IntoColumnValue<T> {
    fn into_binding(self) -> DatabaseResult<Value>;
}

#[doc(hidden)]
pub struct BoundColumnValue;

#[doc(hidden)]
pub struct ColumnExpression;

/// 可与声明列比较的值、兼容列或标量子查询。
pub trait IntoColumnOperand<T, Kind> {
    #[doc(hidden)]
    fn into_operand(self) -> DatabaseResult<ValueOperand>;
}

impl<T, V: IntoColumnValue<T>> IntoColumnOperand<T, BoundColumnValue> for V {
    fn into_operand(self) -> DatabaseResult<ValueOperand> {
        self.into_binding().map(ValueOperand::Value)
    }
}

impl<M, T> IntoColumnOperand<T, ColumnExpression> for Column<M, T> {
    fn into_operand(self) -> DatabaseResult<ValueOperand> {
        Ok(ValueOperand::Column(self.into()))
    }
}

impl<M, T> IntoColumnOperand<Option<T>, ColumnExpression> for Column<M, T> {
    fn into_operand(self) -> DatabaseResult<ValueOperand> {
        Ok(ValueOperand::Column(self.into()))
    }
}

impl<M, T> IntoColumnOperand<T, ColumnExpression> for Column<M, Option<T>> {
    fn into_operand(self) -> DatabaseResult<ValueOperand> {
        Ok(ValueOperand::Column(self.into()))
    }
}

impl<T> IntoColumnOperand<T, ColumnExpression> for QueryBuilder<'_> {
    fn into_operand(mut self) -> DatabaseResult<ValueOperand> {
        self.scalar_subquery().map(ValueOperand::Column)
    }
}

/// 声明列的成员来源，包括可比较值的迭代器和单列查询。
pub trait IntoColumnList<T, Kind> {
    #[doc(hidden)]
    fn into_membership(self, column: Expression) -> DatabaseResult<Conditions>;
}

impl<T, K, I: IntoIterator<Item: IntoColumnOperand<T, K>>> IntoColumnList<T, K> for I {
    fn into_membership(self, column: Expression) -> DatabaseResult<Conditions> {
        let values = self
            .into_iter()
            .map(IntoColumnOperand::into_operand)
            .collect::<DatabaseResult<_>>()?;
        Ok(Conditions::in_operands(column, values))
    }
}

impl<T> IntoColumnList<T, ColumnExpression> for QueryBuilder<'_> {
    fn into_membership(mut self, column: Expression) -> DatabaseResult<Conditions> {
        let outer = self.subquery("");
        outer.in_sub_conditions(column, &mut self, false, false)
    }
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
impl<T> ColumnInput<T> for &T {}
impl<T> ColumnInput<Option<T>> for &T {}

macro_rules! numeric_column_inputs {
    ($($column:ty: $($value:ty),*;)*) => {$(
        impl ColumnInput<$column> for Option<$column> {}
        $(
            impl ColumnInput<$column> for $value {}
            impl ColumnInput<Option<$column>> for $value {}
            impl ColumnInput<$column> for Option<$value> {}
            impl ColumnInput<Option<$column>> for Option<$value> {}
        )*
    )*};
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
