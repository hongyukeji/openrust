use std::{borrow::Cow, fmt::Write as _};

use super::{AssertSqlSafe, Connection, DatabaseError, DatabaseResult, Driver, SqlSafeStr, SqlStr};

/// 用于不接受绑定参数的 SQL 值，不用于表名或列名。
#[derive(Clone, Debug)]
pub enum Literal<'a> {
    Null,
    Boolean(bool),
    Integer(i64),
    Unsigned(u64),
    Float(f64),
    Text(Cow<'a, str>),
    Binary(Cow<'a, [u8]>),
}

impl<'a> From<&'a str> for Literal<'a> {
    fn from(value: &'a str) -> Self {
        Self::Text(Cow::Borrowed(value))
    }
}

impl<'a> From<&'a [u8]> for Literal<'a> {
    fn from(value: &'a [u8]) -> Self {
        Self::Binary(Cow::Borrowed(value))
    }
}

impl<T: Into<Self>> From<Option<T>> for Literal<'_> {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Null, Into::into)
    }
}

macro_rules! conversions {
    ($variant:ident: $($ty:ty),+) => {
        $(impl From<$ty> for Literal<'_> {
            fn from(value: $ty) -> Self {
                Self::$variant(value.into())
            }
        })+
    };
}

conversions!(Integer: i8, i16, i32, i64);
conversions!(Unsigned: u8, u16, u32, u64);
conversions!(Float: f32, f64);
conversions!(Boolean: bool);
conversions!(Text: String);
conversions!(Binary: Vec<u8>);

impl Connection {
    /// 按连接方言生成字面量，不访问连接池。普通查询应优先绑定参数。
    pub fn escape<'a>(&self, value: impl Into<Literal<'a>>) -> DatabaseResult<SqlStr> {
        let sql = render(self.driver(), value.into())?;
        Ok(AssertSqlSafe(sql).into_sql_str())
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(output, "{byte:02x}").expect("写入字符串不会失败");
    }
    output
}

pub(super) fn render(driver: Driver, value: Literal<'_>) -> DatabaseResult<String> {
    Ok(match value {
        Literal::Null => "NULL".into(),
        Literal::Boolean(value) if driver == Driver::Postgres => {
            if value { "TRUE" } else { "FALSE" }.into()
        }
        Literal::Boolean(value) => u8::from(value).to_string(),
        // 避免减号和负数连写成为 SQL 行注释。
        Literal::Integer(value) if value < 0 => format!("({value})"),
        Literal::Integer(value) => value.to_string(),
        Literal::Unsigned(value) => value.to_string(),
        Literal::Float(value) if !value.is_finite() => {
            return Err(DatabaseError::InvalidQuery("SQL 字面量不支持非有限浮点数"));
        }
        Literal::Float(value) if value.is_sign_negative() => format!("({value})"),
        Literal::Float(value) => value.to_string(),
        Literal::Text(text) => {
            if text.contains('\0') {
                return Err(DatabaseError::InvalidQuery(
                    "文本含有 NUL，请使用二进制参数",
                ));
            }
            match driver {
                Driver::MySql | Driver::MariaDb => format!("_utf8mb4 X'{}'", hex(text.as_bytes())),
                Driver::Postgres => {
                    format!("E'{}'", text.replace('\\', "\\\\").replace('\'', "''"))
                }
                Driver::Sqlite => format!("'{}'", text.replace('\'', "''")),
                Driver::SqlServer => format!("N'{}'", text.replace('\'', "''")),
            }
        }
        Literal::Binary(bytes) => {
            let encoded = hex(&bytes);
            match driver {
                Driver::Postgres => format!("E'\\\\x{encoded}'::pg_catalog.bytea"),
                Driver::SqlServer => format!("0x{encoded}"),
                _ => format!("X'{encoded}'"),
            }
        }
    })
}
