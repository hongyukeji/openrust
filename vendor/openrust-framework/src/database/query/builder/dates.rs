use super::{Builder, Column, ColumnOperation, ComputedColumn, DatePart, TemporalValue};
use crate::{
    database::{DatabaseError, DatabaseResult, query::Conditions},
    support::{
        DateTimezone,
        facades::{Date, current_container},
    },
};

macro_rules! relative_date_methods {
    ([$($modifier:tt)*] $receiver:ident => $result:ty) => {
        $crate::database::query::relative_date_methods!(@declare [$($modifier)*] $receiver => $result, compare_with_today;
            (where_today, or_where_today, "=", "检查每列的日期是否为今天。"),
            (where_before_today, or_where_before_today, "<", "检查每列的日期是否早于今天。"),
            (where_today_or_before, or_where_today_or_before, "<=", "检查每列的日期是否为今天或更早。"),
            (where_after_today, or_where_after_today, ">", "检查每列的日期是否晚于今天。"),
            (where_today_or_after, or_where_today_or_after, ">=", "检查每列的日期是否为今天或更晚。"),
        );
        $crate::database::query::relative_date_methods!(@declare [$($modifier)*] $receiver => $result, compare_with_now;
            (where_past, or_where_past, "<", "检查每列是否早于当前时刻。"),
            (where_now_or_past, or_where_now_or_past, "<=", "检查每列是否为当前时刻或更早。"),
            (where_future, or_where_future, ">", "检查每列是否晚于当前时刻。"),
            (where_now_or_future, or_where_now_or_future, ">=", "检查每列是否为当前时刻或更晚。"),
        );
    };
    (@declare $modifier:tt $receiver:ident => $result:ty, $compare:ident;
        $(($and:ident, $or:ident, $operator:literal, $description:literal)),+ $(,)?
    ) => {
        $(
            $crate::database::query::relative_date_methods!(@method $modifier $receiver => $result, $compare, $and, $operator, false, $description);
            $crate::database::query::relative_date_methods!(@method $modifier $receiver => $result, $compare, $or, $operator, true, concat!("使用 OR。", $description));
        )+
    };
    (@method [$($modifier:tt)*] $receiver:ident => $result:ty, $compare:ident,
        $name:ident, $operator:literal, $or:literal, $description:expr
    ) => {
        #[doc = $description]
        pub fn $name($($modifier)* $receiver, columns: impl IntoIterator<Item = impl AsRef<str>>) -> DatabaseResult<$result> {
            $receiver.predicates.$compare(columns, $operator, $or)?;
            Ok($receiver)
        }
    };
}

pub(in crate::database) use relative_date_methods;

impl Builder<'_> {
    relative_date_methods!([mut] self => Self);
}

impl Column {
    /// 提取日期部分。
    #[must_use]
    pub fn date(self) -> Self {
        self.date_expression(DatePart::Date)
    }

    /// 提取时间部分。
    #[must_use]
    pub fn time(self) -> Self {
        self.date_expression(DatePart::Time)
    }

    /// 提取年份，返回整数。
    #[must_use]
    pub fn year(self) -> Self {
        self.date_expression(DatePart::Year)
    }

    /// 提取月份，返回 1 到 12 的整数。
    #[must_use]
    pub fn month(self) -> Self {
        self.date_expression(DatePart::Month)
    }

    /// 提取月内日，返回 1 到 31 的整数。
    #[must_use]
    pub fn day(self) -> Self {
        self.date_expression(DatePart::Day)
    }

    fn date_expression(self, part: DatePart) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::DatePart(
            part, self,
        ))))
    }

    pub(in crate::database::query) fn temporal_value(value: TemporalValue) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::TemporalValue(
            value,
        ))))
    }

    fn clock_operand(self) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::ClockOperand(
            self,
        ))))
    }

    /// 匹配早于构造条件时的应用时钟的值。必须在应用作用域内调用。
    #[track_caller]
    pub fn is_past(self) -> Conditions {
        self.clock_operand().lt(clock_now().timestamp())
    }

    /// 匹配晚于构造条件时的应用时钟的值。必须在应用作用域内调用。
    #[track_caller]
    pub fn is_future(self) -> Conditions {
        self.clock_operand().gt(clock_now().timestamp())
    }

    /// 匹配应用时钟当时的 UTC 日期。必须在应用作用域内调用。
    #[track_caller]
    pub fn is_today(self) -> Conditions {
        self.date().eq(clock_now().date())
    }

    /// 匹配早于应用时钟当时 UTC 日期的值。必须在应用作用域内调用。
    #[track_caller]
    pub fn is_before_today(self) -> Conditions {
        self.date().lt(clock_now().date())
    }

    /// 匹配晚于应用时钟当时 UTC 日期的值。必须在应用作用域内调用。
    #[track_caller]
    pub fn is_after_today(self) -> Conditions {
        self.date().gt(clock_now().date())
    }
}

#[track_caller]
fn clock_now() -> jiff::Zoned {
    assert!(
        current_container().is_some(),
        "日期表达式的相对条件需要在应用作用域内构造"
    );
    Date::now(Some(DateTimezone::UTC))
        .expect("无法读取应用的 UTC 时钟")
        .as_date_time()
        .clone()
}

impl Conditions {
    pub(in crate::database) fn compare_with_now(
        &mut self,
        columns: impl IntoIterator<Item = impl AsRef<str>>,
        operator: &str,
        or: bool,
    ) -> DatabaseResult<()> {
        let now = Date::now(None).map_err(DatabaseError::QueryDate)?;
        let binding = now.as_date_time().strftime("%Y-%m-%d %H:%M:%S").to_string();
        for column in columns {
            self.compare(or, column.as_ref(), operator, binding.clone().into());
        }
        Ok(())
    }

    pub(in crate::database) fn compare_with_today(
        &mut self,
        columns: impl IntoIterator<Item = impl AsRef<str>>,
        operator: &str,
        or: bool,
    ) -> DatabaseResult<()> {
        let today = Date::now(None).map_err(DatabaseError::QueryDate)?;
        let binding = today.as_date_time().date().to_string();
        for column in columns {
            self.date(
                or,
                DatePart::Date,
                column.as_ref(),
                operator,
                binding.clone(),
            );
        }
        Ok(())
    }
}
