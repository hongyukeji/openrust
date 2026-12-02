use std::{any::TypeId, borrow::Cow, sync::Arc};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value as InputValue;

use crate::database::{
    Value,
    eloquent::Model,
    query::{Builder, Conditions},
};

use crate::validation::{ValidationError, ValidationResult, typed_values::normalize_value};

type Callback = Arc<dyn Fn(Conditions) -> Conditions + Send + Sync>;
type ScalarDecoder = fn(&InputValue) -> Result<InputValue, &'static str>;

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

/// 数据库字段或嵌套查询回调；显式区分Rust不能重载的参数形态。
#[derive(Clone)]
pub struct DatabaseWhere(WhereInput);
#[derive(Clone)]
enum WhereInput {
    Column(String),
    Callback(Callback),
}
impl DatabaseWhere {
    pub fn callback(callback: impl Fn(Conditions) -> Conditions + Send + Sync + 'static) -> Self {
        Self(WhereInput::Callback(Arc::new(callback)))
    }
}
impl From<&str> for DatabaseWhere {
    fn from(column: &str) -> Self {
        Self(WhereInput::Column(column.to_owned()))
    }
}
impl From<String> for DatabaseWhere {
    fn from(column: String) -> Self {
        Self(WhereInput::Column(column))
    }
}

#[derive(Clone)]
enum Condition {
    Compare(String, &'static str, Value),
    In(String, Vec<Value>, bool),
    Callback(Callback),
}

#[derive(Clone)]
pub(in crate::validation) struct DatabaseRule {
    pub connection: Option<String>,
    pub table: String,
    pub column: Option<String>,
    conditions: Vec<Condition>,
    decoder: Option<ScalarDecoder>,
}

impl DatabaseRule {
    pub(super) fn new(table: &str, column: Option<&str>) -> Self {
        let (connection, table) = table
            .split_once('.')
            .map_or((None, table), |(connection, table)| {
                (Some(connection.to_owned()), table)
            });
        Self {
            connection,
            table: table.to_owned(),
            column: column.filter(|column| *column != "NULL").map(str::to_owned),
            conditions: Vec::new(),
            decoder: None,
        }
    }

    pub(super) fn literal_table(table: &str, column: &str) -> Self {
        Self {
            connection: None,
            table: table.into(),
            column: Some(column.into()),
            conditions: Vec::new(),
            decoder: None,
        }
    }

    pub(super) fn model(model: &impl Model, column: Option<&str>) -> Self {
        Self {
            connection: model.get_connection_name().map(str::to_owned),
            table: model.get_table().to_owned(),
            column: column.map(str::to_owned),
            conditions: Vec::new(),
            decoder: None,
        }
    }

    pub(super) fn typed<T: DeserializeOwned + Serialize + 'static>(mut self) -> Self {
        self.decoder = Some(|value| {
            let scalar = |value: &InputValue| !value.is_array() && !value.is_object();
            if !scalar(value) {
                return Err(type_message::<T>());
            }
            normalize_value::<T>(value.clone())
                .filter(scalar)
                .ok_or_else(type_message::<T>)
        });
        self
    }

    pub(in crate::validation) fn input<'a>(
        &self,
        value: &'a InputValue,
    ) -> Result<Cow<'a, InputValue>, &'static str> {
        match self.decoder {
            Some(decode) => decode(value).map(Cow::Owned),
            None => Ok(Cow::Borrowed(value)),
        }
    }

    pub(in crate::validation) fn is_typed(&self) -> bool {
        self.decoder.is_some()
    }

    pub(super) fn where_constraint(
        &mut self,
        column: DatabaseWhere,
        value: crate::database::query::BindingValues,
    ) {
        match column.0 {
            WhereInput::Callback(callback) => {
                self.conditions.push(Condition::Callback(callback));
            }
            WhereInput::Column(column) => match value {
                crate::database::query::BindingValues::Values(values) => {
                    self.in_set(&column, values, false)
                }
                crate::database::query::BindingValues::Value(value) => {
                    self.compare(&column, "=", value)
                }
            },
        }
    }

    pub(super) fn compare(&mut self, column: &str, operator: &'static str, value: Value) {
        self.conditions
            .push(Condition::Compare(column.to_owned(), operator, value));
    }

    pub(super) fn in_set(&mut self, column: &str, values: Vec<Value>, negate: bool) {
        self.conditions
            .push(Condition::In(column.to_owned(), values, negate));
    }

    pub(super) fn callback(
        &mut self,
        callback: impl Fn(Conditions) -> Conditions + Send + Sync + 'static,
    ) {
        self.conditions
            .push(Condition::Callback(Arc::new(callback)));
    }

    pub(super) fn parse_conditions(&mut self, values: &[&str]) -> ValidationResult<()> {
        let pairs = values.chunks_exact(2);
        if !pairs.remainder().is_empty() {
            return Err(ValidationError::InvalidRule);
        }
        // String rules use the last value supplied for a repeated condition column.
        for (index, pair) in pairs.enumerate() {
            let [column, value] = pair else {
                unreachable!()
            };
            if column.is_empty() {
                return Err(ValidationError::InvalidRule);
            }
            if values[(index + 1) * 2..]
                .iter()
                .step_by(2)
                .any(|later| later == column)
            {
                continue;
            }
            match *value {
                "NULL" => self.compare(column, "=", Value::Null),
                "NOT_NULL" => self.compare(column, "!=", Value::Null),
                value => {
                    let (operator, value) = value
                        .strip_prefix('!')
                        .map_or(("=", value), |value| ("!=", value));
                    self.compare(column, operator, value.into());
                }
            }
        }
        Ok(())
    }

    pub(in crate::validation) fn apply(&self, query: Builder<'static>) -> Builder<'static> {
        self.conditions
            .iter()
            .fold(query, |query, condition| match condition {
                Condition::Compare(column, "=", Value::Null) => query.where_null(column),
                Condition::Compare(column, "!=", Value::Null) => query.where_not_null(column),
                Condition::Compare(column, operator, value) => {
                    query.r#where(column, operator, value.clone())
                }
                Condition::In(column, values, false) => query.where_in(column, values.clone()),
                Condition::In(column, values, true) => query.where_not_in(column, values.clone()),
                Condition::Callback(callback) => {
                    query.where_nested(|conditions| callback(conditions))
                }
            })
    }
}

fn type_message<T: 'static>() -> &'static str {
    let actual = TypeId::of::<T>();
    macro_rules! is_type {
        ($($type:ty),+) => {
            $((actual == TypeId::of::<$type>() || actual == TypeId::of::<Option<$type>>()))||+
        };
    }
    if is_type!(i8, i16, i32, i64, u8, u16, u32, u64, isize, usize) {
        "validation.integer"
    } else if is_type!(f32, f64) {
        "validation.numeric"
    } else if is_type!(bool) {
        "validation.boolean"
    } else if is_type!(String) {
        "validation.string"
    } else {
        "validation.invalid"
    }
}

macro_rules! database_conditions {
    () => {
        pub fn r#where(
            mut self,
            column: impl Into<super::database_rule::DatabaseWhere>,
            value: impl Into<crate::database::query::BindingValues>,
        ) -> Self {
            self.target.where_constraint(column.into(), value.into());
            self
        }

        pub fn where_not(
            mut self,
            column: &str,
            value: impl Into<crate::database::query::BindingValues>,
        ) -> Self {
            match value.into() {
                crate::database::query::BindingValues::Values(values) => {
                    self.target.in_set(column, values, true)
                }
                crate::database::query::BindingValues::Value(value) => {
                    self.target.compare(column, "!=", value)
                }
            }
            self
        }

        pub fn where_null(self, column: &str) -> Self {
            self.r#where(column, Value::Null)
        }

        pub fn where_not_null(self, column: &str) -> Self {
            self.where_not(column, Value::Null)
        }

        pub fn where_in(mut self, column: &str, values: Vec<Value>) -> Self {
            self.target.in_set(column, values, false);
            self
        }

        pub fn where_not_in(mut self, column: &str, values: Vec<Value>) -> Self {
            self.target.in_set(column, values, true);
            self
        }

        pub fn without_trashed(self, column: Option<&str>) -> Self {
            self.where_null(column.unwrap_or("deleted_at"))
        }

        pub fn only_trashed(self, column: Option<&str>) -> Self {
            self.where_not_null(column.unwrap_or("deleted_at"))
        }

        /// 追加查询构造器生成的过滤条件。
        pub fn filter(self, conditions: Conditions) -> Self {
            self.using(move |_| conditions.clone())
        }

        pub fn using(
            mut self,
            callback: impl Fn(Conditions) -> Conditions + Send + Sync + 'static,
        ) -> Self {
            self.target.callback(callback);
            self
        }
    };
}
pub(super) use database_conditions;
