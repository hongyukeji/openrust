use super::{Builder, DatePart};
use crate::{
    database::{DatabaseError, DatabaseResult, query::Conditions},
    support::facades::Date,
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
