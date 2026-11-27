use super::{Builder, DatePart};
use crate::{
    database::{DatabaseError, DatabaseResult},
    support::facades::Date,
};

macro_rules! today_methods {
    ($(($and:ident, $or:ident, $operator:literal, $description:literal)),+ $(,)?) => {
        $(
            #[doc = $description]
            pub fn $and(self, columns: impl IntoIterator<Item = impl AsRef<str>>) -> DatabaseResult<Self> {
                self.compare_with_today(columns, $operator, false)
            }

            #[doc = concat!("使用 OR。", $description)]
            pub fn $or(self, columns: impl IntoIterator<Item = impl AsRef<str>>) -> DatabaseResult<Self> {
                self.compare_with_today(columns, $operator, true)
            }
        )+
    };
}

impl Builder<'_> {
    today_methods!(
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
