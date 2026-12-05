use std::fmt;

use crate::database::{
    Value,
    query::{Column, Conditions, Expression, Order, ValueOperand},
};

use super::{
    Model, NamedRelations,
    exists::related_query,
    relations::{ExistenceRelation, NestedRelation},
};

/// 关联记录数的相关子查询表达式。
#[derive(Clone)]
#[must_use]
pub struct RelationCount(Column);

impl RelationCount {
    pub fn eq(self, count: impl CountOperand) -> Conditions {
        self.compare("=", count)
    }

    pub fn ne(self, count: impl CountOperand) -> Conditions {
        self.compare("!=", count)
    }

    pub fn lt(self, count: impl CountOperand) -> Conditions {
        self.compare("<", count)
    }

    pub fn le(self, count: impl CountOperand) -> Conditions {
        self.compare("<=", count)
    }

    pub fn gt(self, count: impl CountOperand) -> Conditions {
        self.compare(">", count)
    }

    pub fn ge(self, count: impl CountOperand) -> Conditions {
        self.compare(">=", count)
    }

    pub fn between(self, low: impl CountOperand, high: impl CountOperand) -> Conditions {
        Conditions::between_operands(
            self.0,
            [low.into_count_operand(), high.into_count_operand()],
        )
    }

    pub fn asc(self) -> Order {
        self.0.asc()
    }

    pub fn desc(self) -> Order {
        self.0.desc()
    }

    fn compare(self, operator: &'static str, count: impl CountOperand) -> Conditions {
        Conditions::compare_operands(self.0, operator, count.into_count_operand())
    }
}

impl fmt::Debug for RelationCount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RelationCount")
            .finish_non_exhaustive()
    }
}

impl From<RelationCount> for Column {
    fn from(count: RelationCount) -> Self {
        count.0
    }
}

impl From<RelationCount> for ValueOperand {
    fn from(count: RelationCount) -> Self {
        count.0.into()
    }
}

/// 可与关联记录数比较的整数、类型化列或 SQL 表达式。
pub trait CountOperand {
    #[doc(hidden)]
    fn into_count_operand(self) -> ValueOperand;
}

macro_rules! integer_count_operands {
    ($($value:ty),+ $(,)?) => {$ (
        impl CountOperand for $value {
            fn into_count_operand(self) -> ValueOperand {
                Value::Integer(i64::from(self)).into()
            }
        }

        impl CountOperand for &$value {
            fn into_count_operand(self) -> ValueOperand {
                (*self).into_count_operand()
            }
        }
    )+};
}

integer_count_operands!(i8, i16, i32, i64, u8, u16, u32);

impl CountOperand for u64 {
    fn into_count_operand(self) -> ValueOperand {
        i64::try_from(self)
            .map_or(Value::Unsigned(self), Value::Integer)
            .into()
    }
}

impl CountOperand for &u64 {
    fn into_count_operand(self) -> ValueOperand {
        (*self).into_count_operand()
    }
}

impl CountOperand for RelationCount {
    fn into_count_operand(self) -> ValueOperand {
        self.into()
    }
}

impl CountOperand for Column {
    fn into_count_operand(self) -> ValueOperand {
        self.into()
    }
}

impl CountOperand for Expression {
    fn into_count_operand(self) -> ValueOperand {
        self.into()
    }
}

impl<M> CountOperand for super::Column<M, u64> {
    fn into_count_operand(self) -> ValueOperand {
        Column::from(self).into()
    }
}

impl<M> CountOperand for super::Column<M, Option<u64>> {
    fn into_count_operand(self) -> ValueOperand {
        Column::from(self).into()
    }
}

/// 可创建计数表达式的已注册关系方法。
#[doc(hidden)]
pub trait RelationCountSource<M: Model> {
    fn __count(self, condition: Option<Conditions>) -> RelationCount;
}

impl<M, R, F> RelationCountSource<M> for F
where
    M: Model,
    R: NestedRelation<Parent = M> + ExistenceRelation,
    F: Fn(&M) -> R + Copy + Send + Sync + 'static,
{
    #[track_caller]
    fn __count(self, condition: Option<Conditions>) -> RelationCount {
        let (_, descriptor) = NamedRelations::<M>::method_descriptor::<F>();
        RelationCount(Column::correlated(move |connection, parent| {
            related_query::<R>(descriptor.as_ref(), connection, parent, condition.as_ref())?
                .select_related_aggregate("count", "*")?
                .scalar_subquery()
        }))
    }
}
