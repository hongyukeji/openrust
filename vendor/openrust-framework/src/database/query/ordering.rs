use super::{Column, Conditions, Expression, IntoExpr};

/// 请求参数可指定的排序方向。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Asc,
    Desc,
}

impl std::str::FromStr for Direction {
    type Err = crate::Error;

    fn from_str(direction: &str) -> crate::Result<Self> {
        if direction.eq_ignore_ascii_case("asc") {
            Ok(Self::Asc)
        } else if direction.eq_ignore_ascii_case("desc") {
            Ok(Self::Desc)
        } else {
            Err(crate::abort_with(400, "排序方向必须为 asc 或 desc。"))
        }
    }
}

impl Direction {
    pub(in crate::database) fn as_str(self) -> &'static str {
        match self {
            Self::Asc => "asc",
            Self::Desc => "desc",
        }
    }
}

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
