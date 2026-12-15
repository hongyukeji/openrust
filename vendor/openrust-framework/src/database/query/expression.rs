use std::borrow::Cow;

use crate::database::{
    DatabaseError, DatabaseResult, QueryParameter, QueryValue, Value,
    bindings::escape_postgres_questions,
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
    pub fn __verbatim(sql: impl crate::database::SqlSafeStr) -> Self {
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
        let value = parameter.query_value();
        let vector = matches!(&value, QueryValue::Vector(Some(_)));
        let Ok(argument) = value.into_positional() else {
            self.fragment = Fragment::InvalidParameter;
            return;
        };
        if vector {
            self.vector_offsets
                .get_or_insert_with(Box::default)
                .0
                .push(self.sql.len());
        }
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
