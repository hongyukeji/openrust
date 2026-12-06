use std::borrow::Cow;

use crate::database::{
    DatabaseError, DatabaseResult, QueryParameter, QueryValue, Value,
    bindings::escape_postgres_questions, value,
};

use super::{Column, grammars::Grammar};

/// 保留 SQL 文本及独立绑定值的查询表达式。
#[derive(Clone, Debug)]
pub struct Expression {
    pub(super) sql: String,
    pub(super) bindings: Vec<Value>,
    fragment: Fragment,
    vector_offsets: Option<Box<VectorOffsets>>,
}

// 普通表达式只保留指针空间，向量参数出现时才分配偏移表。
#[derive(Clone, Debug, Default)]
struct VectorOffsets(Vec<usize>);

#[derive(Clone, Copy, Debug)]
enum Fragment {
    Positional,
    Verbatim,
    InvalidParameter,
    EmptyList,
}

impl Expression {
    pub fn new(sql: impl Into<String>) -> Self {
        Self {
            sql: sql.into(),
            bindings: Vec::new(),
            fragment: Fragment::Positional,
            vector_offsets: None,
        }
    }

    pub(in crate::database) fn unbound_sql(&self) -> Option<&str> {
        (self.bindings.is_empty() && self.validate().is_ok()).then_some(&self.sql)
    }

    pub fn with_bindings(mut self, bindings: Vec<Value>) -> Self {
        self.bindings = bindings;
        self
    }

    /// 将表达式作为具名投影。
    pub fn alias(self, name: impl Into<String>) -> Column {
        Column::from(self).alias(name)
    }

    pub(super) fn parenthesized(mut self) -> Self {
        self.sql = format!("({})", self.sql);
        if let Some(offsets) = &mut self.vector_offsets {
            for offset in &mut offsets.0 {
                *offset += 1;
            }
        }
        self
    }

    pub(super) fn fragment_sql(&self, grammar: &Grammar) -> DatabaseResult<Cow<'_, str>> {
        self.validate()?;
        if grammar.is_postgres() && matches!(self.fragment, Fragment::Verbatim) {
            return Ok(escape_postgres_questions(&self.sql));
        }
        if let Some(offsets) = &self.vector_offsets {
            let vector = grammar.vector_literal()?;
            let mut sql = String::new();
            let mut start = 0;
            for &offset in &offsets.0 {
                sql.push_str(&self.sql[start..offset]);
                sql.push_str(vector);
                start = offset + 1;
            }
            sql.push_str(&self.sql[start..]);
            return Ok(Cow::Owned(sql));
        }
        Ok(Cow::Borrowed(&self.sql))
    }

    pub(super) fn validate(&self) -> DatabaseResult<()> {
        match self.fragment {
            Fragment::Positional | Fragment::Verbatim => Ok(()),
            Fragment::InvalidParameter => {
                Err(DatabaseError::InvalidQuery("SQL 表达式参数编码失败"))
            }
            Fragment::EmptyList => Err(DatabaseError::InvalidQuery("SQL 表达式列表至少需要一个值")),
        }
    }

    pub(super) fn append(
        &self,
        grammar: &Grammar,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        sql.push_str(&self.fragment_sql(grammar)?);
        bindings.extend_from_slice(&self.bindings);
        Ok(())
    }

    #[doc(hidden)]
    pub fn __template() -> Self {
        Self::new(String::new())
    }

    #[doc(hidden)]
    pub fn __verbatim(sql: impl sqlx::SqlSafeStr) -> Self {
        let mut expression = Self::new(sql.into_sql_str().as_str());
        expression.fragment = Fragment::Verbatim;
        expression
    }

    #[doc(hidden)]
    pub fn __sql(&mut self, text: &'static str) {
        self.sql.push_str(text);
    }

    #[doc(hidden)]
    pub fn __value(&mut self, parameter: impl QueryParameter) {
        macro_rules! optional {
            ($value:expr, $map:expr) => {
                $value.map_or(Value::Null, $map)
            };
        }
        let argument = match parameter.query_value() {
            QueryValue::Bool(value) => optional!(value, Value::Bool),
            QueryValue::SmallInteger(value) => {
                optional!(value, |value| Value::from(i64::from(value)))
            }
            QueryValue::Integer(value) => optional!(value, |value| Value::from(i64::from(value))),
            QueryValue::BigInteger(value) => optional!(value, Value::Integer),
            QueryValue::Unsigned(value) => optional!(value, Value::Unsigned),
            QueryValue::Float(value) => optional!(value, |value| Value::Real(f64::from(value))),
            QueryValue::Double(value) => optional!(value, Value::Real),
            QueryValue::Text(value) => optional!(value, Value::from),
            QueryValue::OwnedText(value) => optional!(value, Value::Text),
            QueryValue::Bytes(value) => optional!(value, |value| Value::Bytes(value.to_vec())),
            QueryValue::Json(value) => optional!(value, |value| Value::Json(value.into_owned())),
            QueryValue::Decimal(value) => optional!(value, |value| Value::Text(value.to_string())),
            QueryValue::Date(value) => optional!(value, |value| Value::Text(value.to_string())),
            QueryValue::Time(value) => optional!(value, |time| Value::Text(value::time_text(time))),
            QueryValue::DateTime(value) => {
                optional!(value, |time| Value::Text(value::timestamp_text(time)))
            }
            QueryValue::Timestamp(value) => optional!(value, |time| Value::Text(time.to_string())),
            QueryValue::Uuid(value) => optional!(value, |uuid| Value::Text(uuid.to_string())),
            QueryValue::Vector(None) => Value::Null,
            QueryValue::Vector(Some(components)) => {
                let Ok(encoded) = super::vector::vector_text(components) else {
                    self.fragment = Fragment::InvalidParameter;
                    return;
                };
                self.vector_offsets
                    .get_or_insert_with(Box::default)
                    .0
                    .push(self.sql.len());
                Value::Text(encoded)
            }
            QueryValue::Invalid(_) => {
                self.fragment = Fragment::InvalidParameter;
                return;
            }
        };
        self.sql.push('?');
        self.bindings.push(argument);
    }

    #[doc(hidden)]
    pub fn __end_list(&mut self, empty: bool) {
        if empty {
            self.fragment = Fragment::EmptyList;
        }
    }
}
