use super::{Builder, DatePart};
use crate::{
    database::{DatabaseError, DatabaseResult},
    support::facades::Date,
};

macro_rules! date_comparison_methods {
    ($compare:ident; $(($and:ident, $or:ident, $operator:literal, $description:literal)),+ $(,)?) => {
        $(
            #[doc = $description]
            pub fn $and(self, columns: impl IntoIterator<Item = impl AsRef<str>>) -> DatabaseResult<Self> {
                self.$compare(columns, $operator, false)
            }

            #[doc = concat!("使用 OR。", $description)]
            pub fn $or(self, columns: impl IntoIterator<Item = impl AsRef<str>>) -> DatabaseResult<Self> {
                self.$compare(columns, $operator, true)
            }
        )+
    };
}

impl Builder<'_> {
    date_comparison_methods!(compare_with_today;
        (
            where_today,
            or_where_today,
            "=",
            "检查每列的日期是否为今天。"
        ),
        (
            where_before_today,
            or_where_before_today,
            "<",
            "检查每列的日期是否早于今天。"
        ),
        (
            where_today_or_before,
            or_where_today_or_before,
            "<=",
            "检查每列的日期是否为今天或更早。"
        ),
        (
            where_after_today,
            or_where_after_today,
            ">",
            "检查每列的日期是否晚于今天。"
        ),
        (
            where_today_or_after,
            or_where_today_or_after,
            ">=",
            "检查每列的日期是否为今天或更晚。"
        ),
    );

    date_comparison_methods!(compare_with_now;
        (where_past, or_where_past, "<", "检查每列是否早于当前时刻。"),
        (where_now_or_past, or_where_now_or_past, "<=", "检查每列是否为当前时刻或更早。"),
        (where_future, or_where_future, ">", "检查每列是否晚于当前时刻。"),
        (where_now_or_future, or_where_now_or_future, ">=", "检查每列是否为当前时刻或更晚。"),
    );

    fn compare_with_now(
        mut self,
        columns: impl IntoIterator<Item = impl AsRef<str>>,
        operator: &str,
        or: bool,
    ) -> DatabaseResult<Self> {
        let now = Date::now(None).map_err(DatabaseError::QueryDate)?;
        let binding = now.as_date_time().strftime("%Y-%m-%d %H:%M:%S").to_string();
        for column in columns {
            self.predicates
                .compare(or, column.as_ref(), operator, binding.clone().into());
        }
        Ok(self)
    }

    fn compare_with_today(
        mut self,
        columns: impl IntoIterator<Item = impl AsRef<str>>,
        operator: &str,
        or: bool,
    ) -> DatabaseResult<Self> {
        let today = Date::now(None).map_err(DatabaseError::QueryDate)?;
        let binding = today.as_date_time().date().to_string();
        for column in columns {
            self.predicates.date(
                or,
                DatePart::Date,
                column.as_ref(),
                operator,
                binding.clone(),
            );
        }
        Ok(self)
    }
}
