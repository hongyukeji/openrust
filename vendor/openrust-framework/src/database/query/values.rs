use std::collections::BTreeMap;

use crate::database::{Connection, DatabaseError, DatabaseResult, Value};

use super::{Expression, ValueOperand, col};

pub(in crate::database) enum ArithmeticOperator {
    Add,
    Subtract,
}

pub(in crate::database) struct ColumnArithmetic {
    pub column: &'static str,
    pub operator: ArithmeticOperator,
    pub amount: Value,
}

/// 按声明顺序保存列赋值。为同一列重新赋值时保留它的位置。
#[derive(Clone, Default)]
pub struct Values(pub(super) Vec<(String, ValueOperand)>);

/// 保留记录更新与显式有序赋值各自的 JSON 路径处理顺序。
pub enum UpdateAssignments {
    Record(super::Record),
    Ordered(Values),
}

impl From<super::Record> for UpdateAssignments {
    fn from(record: super::Record) -> Self {
        Self::Record(record)
    }
}

impl From<Values> for UpdateAssignments {
    fn from(values: Values) -> Self {
        Self::Ordered(values)
    }
}

impl Values {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 为列或 JSON 路径设置绑定值或 SQL 表达式。
    #[must_use]
    pub fn set(mut self, column: impl Into<String>, value: impl Into<ValueOperand>) -> Self {
        self.assign(column.into(), value.into());
        self
    }

    fn assign(&mut self, column: String, value: ValueOperand) {
        if let Some((_, current)) = self.0.iter_mut().find(|(name, _)| *name == column) {
            *current = value;
        } else {
            self.0.push((column, value));
        }
    }

    pub(in crate::database) fn extend(&mut self, values: Values) {
        for (column, value) in values.0 {
            self.assign(column, value);
        }
    }

    pub(in crate::database) fn get(&self, column: &str) -> Option<&ValueOperand> {
        self.0
            .iter()
            .find(|(name, _)| name == column)
            .map(|(_, value)| value)
    }

    pub(in crate::database) fn retain_columns(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.0.retain(|(column, _)| keep(column));
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn columns(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(name, _)| name.as_str())
    }

    pub(in crate::database) fn assignments(&self) -> &[(String, ValueOperand)] {
        &self.0
    }

    pub(in crate::database) fn with_arithmetic(
        mut self,
        connection: &Connection,
        arithmetic: Vec<ColumnArithmetic>,
    ) -> DatabaseResult<Self> {
        for step in arithmetic {
            let mut expression = String::new();
            let mut bindings = Vec::new();
            let left = self.0.iter().find(|(name, _)| name == step.column);
            match left {
                Some((_, value)) => {
                    value.compile(connection, None, &mut expression, &mut bindings)?
                }
                None => ValueOperand::from(col(step.column)).compile(
                    connection,
                    None,
                    &mut expression,
                    &mut bindings,
                )?,
            }
            let operator = match step.operator {
                ArithmeticOperator::Add => '+',
                ArithmeticOperator::Subtract => '-',
            };
            // PostgreSQL 准备语句时无法从两个无类型参数推断算术运算符。
            let right = if connection.grammar.is_mysql() && matches!(&step.amount, Value::Text(_)) {
                if matches!(left, Some((_, ValueOperand::Value(Value::Text(_))))) {
                    expression = format!("cast({expression} as decimal(65, 30))");
                }
                "cast(? as decimal(65, 30))"
            } else if connection.grammar.is_postgres()
                && matches!(left, Some((_, ValueOperand::Value(_))))
            {
                match &step.amount {
                    Value::Integer(_) | Value::Unsigned(_) => "cast(? as bigint)",
                    Value::Real(_) => "cast(? as double precision)",
                    Value::Text(_) => "cast(? as numeric)",
                    _ => return Err(DatabaseError::InvalidQuery("算术更新需要数值参数")),
                }
            } else {
                "?"
            };
            bindings.push(step.amount);
            self = self.set(
                step.column,
                Expression::new(format!("({expression} {operator} {right})"))
                    .with_bindings(bindings),
            );
        }
        Ok(self)
    }
}

impl<V: Into<ValueOperand>> From<BTreeMap<String, V>> for Values {
    fn from(values: BTreeMap<String, V>) -> Self {
        Self(
            values
                .into_iter()
                .map(|(name, value)| (name, value.into()))
                .collect(),
        )
    }
}

/// 按声明顺序构造赋值，支持标识符和字符串列名。
#[macro_export]
macro_rules! values {
    (@key $key:ident) => { stringify!($key) };
    (@key $key:literal) => { $key };
    ($($key:tt : $value:expr),* $(,)?) => {
        $crate::database::Values::new() $(.set($crate::values!(@key $key), $value))*
    };
}
