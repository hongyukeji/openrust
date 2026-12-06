use super::{Column, Conditions, Expression, IntoExpr};

/// 提供自定义顺序的列或表达式。声明模型列会约束排序值的类型。
pub trait InOrderOfColumn<V> {
    #[doc(hidden)]
    fn order_matches(self, values: impl IntoIterator<Item = V>) -> Vec<Conditions>;
}

macro_rules! expression_order_columns {
    ($($column:ty),+ $(,)?) => { $(
        impl<V: IntoExpr> InOrderOfColumn<V> for $column {
            fn order_matches(self, values: impl IntoIterator<Item = V>) -> Vec<Conditions> {
                let column = Column::from(self);
                values.into_iter().map(|value| column.clone().eq(value)).collect()
            }
        }
    )+ };
}

expression_order_columns!(
    &str,
    &&str,
    String,
    &String,
    Column,
    &Column,
    Expression,
    &Expression
);
