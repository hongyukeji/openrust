use std::fmt::Write as _;

use jiff::{Timestamp, civil};

use crate::database::{DatabaseResult, Value};

use super::{DatePart, Dialect, Grammar};

impl DatePart {
    pub fn name(self) -> &'static str {
        match self {
            Self::Date => "date",
            Self::Time => "time",
            Self::Day => "day",
            Self::Month => "month",
            Self::Year => "year",
        }
    }

    pub(super) fn sqlite_format(self) -> &'static str {
        match self {
            Self::Date => "%Y-%m-%d",
            Self::Time => "%H:%M:%S",
            Self::Day => "%d",
            Self::Month => "%m",
            Self::Year => "%Y",
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::database::query) enum TemporalValue {
    Date(civil::Date),
    Time(civil::Time),
    DateTime(civil::DateTime),
    Timestamp(Timestamp),
}

impl Grammar {
    pub(in crate::database::query) fn compile_date_expression(
        &self,
        part: DatePart,
        sql: &mut String,
        compile_operand: impl FnOnce(&mut String) -> DatabaseResult<()>,
    ) -> DatabaseResult<()> {
        let name = part.name();
        let calendar = matches!(part, DatePart::Date | DatePart::Time);
        let suffix = match self.dialect {
            Dialect::MySql => {
                let _ = write!(sql, "{name}(");
                ")"
            }
            Dialect::Sqlite => {
                if !calendar {
                    sql.push_str("cast(");
                }
                let _ = write!(sql, "strftime('{}', ", part.sqlite_format());
                if calendar { ")" } else { ") as integer)" }
            }
            Dialect::Postgres if !calendar => {
                let _ = write!(sql, "cast(extract({name} from ");
                ") as integer)"
            }
            Dialect::SqlServer if !calendar => {
                let _ = write!(sql, "datepart({name}, ");
                ")"
            }
            Dialect::Postgres | Dialect::SqlServer => {
                sql.push_str("cast(");
                compile_operand(sql)?;
                let _ = write!(sql, " as {name})");
                return Ok(());
            }
        };
        compile_operand(sql)?;
        sql.push_str(suffix);
        Ok(())
    }

    pub(in crate::database::query) fn bind_temporal(
        &self,
        value: TemporalValue,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) {
        let (pg, sql_server, text) = match value {
            TemporalValue::Date(date) => ("date", "date", date.to_string()),
            TemporalValue::Time(time) => ("time", "time", time.to_string()),
            TemporalValue::DateTime(date) => (
                "timestamp",
                "datetime2",
                format!("{} {}", date.date(), date.time()),
            ),
            TemporalValue::Timestamp(timestamp) => {
                let utc = jiff::tz::Offset::UTC.to_datetime(timestamp);
                let text = match self.dialect {
                    Dialect::Postgres | Dialect::SqlServer => timestamp.to_string(),
                    Dialect::MySql => format!("{} {}", utc.date(), utc.time()),
                    Dialect::Sqlite => utc.strftime("%Y-%m-%dT%H:%M:%S%.9f+00:00").to_string(),
                };
                ("timestamptz", "datetimeoffset", text)
            }
        };
        match self.dialect {
            Dialect::Postgres => {
                let _ = write!(sql, "cast(? as {pg})");
            }
            Dialect::SqlServer => {
                let _ = write!(sql, "cast(? as {sql_server})");
            }
            Dialect::MySql | Dialect::Sqlite => sql.push('?'),
        }
        bindings.push(text.into());
    }

    pub(in crate::database::query) fn compile_clock_operand(
        &self,
        sql: &mut String,
        compile_operand: impl FnOnce(&mut String) -> DatabaseResult<()>,
    ) -> DatabaseResult<()> {
        if self.dialect != Dialect::Sqlite {
            return compile_operand(sql);
        }
        // 先转换整秒和时区，再保留原文小数，避免 SQLite 时间函数舍入亚毫秒。
        sql.push_str(concat!(
            "(select strftime('%Y-%m-%dT%H:%M:%S', substr(moment, 1, 19) || ",
            "case when length(moment) >= 25 and substr(moment, -6, 1) in ('+', '-') ",
            "then substr(moment, -6) else '' end)",
            " || '.' || substr(case when substr(moment, 20, 1) = '.' then ",
            "rtrim(substr(moment, 21, length(moment) - 20 - case ",
            "when substr(moment, -6, 1) in ('+', '-') then 6 else 0 end), 'Zz') ",
            "else '' end || '000000000', 1, 9) || '+00:00' from (select "
        ));
        compile_operand(sql)?;
        sql.push_str(" as moment))");
        Ok(())
    }
}
