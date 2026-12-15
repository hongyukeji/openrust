use std::{fmt, ops::Deref, sync::Arc};

/// 静态 SQL 不分配，运行时构造的文本在查询之间共享。
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SqlStr(Text);

#[derive(Clone, PartialEq, Eq, Hash)]
enum Text {
    Literal(&'static str),
    Shared(Arc<str>),
}

impl SqlStr {
    pub const fn from_static(sql: &'static str) -> Self {
        Self(Text::Literal(sql))
    }

    pub fn as_str(&self) -> &str {
        match &self.0 {
            Text::Literal(sql) => sql,
            Text::Shared(sql) => sql,
        }
    }

    pub(super) fn for_sqlx(&self) -> sqlx::SqlStr {
        use sqlx::SqlSafeStr as _;
        match &self.0 {
            Text::Literal(sql) => sqlx::SqlSafeStr::into_sql_str(*sql),
            Text::Shared(sql) => sqlx::AssertSqlSafe(sql.clone()).into_sql_str(),
        }
    }
}

impl Deref for SqlStr {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for SqlStr {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for SqlStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for SqlStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

/// 仅用于已审查的运行时 SQL，不校验或转义内容。用户输入应通过参数绑定。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AssertSqlSafe<S>(pub S);

/// 查询入口接受的可信 SQL 文本。
pub trait SqlSafeStr {
    fn into_sql_str(self) -> SqlStr;
}

impl SqlSafeStr for &'static str {
    fn into_sql_str(self) -> SqlStr {
        SqlStr::from_static(self)
    }
}

impl SqlSafeStr for SqlStr {
    fn into_sql_str(self) -> SqlStr {
        self
    }
}

impl<S: Into<String>> SqlSafeStr for AssertSqlSafe<S> {
    fn into_sql_str(self) -> SqlStr {
        SqlStr(Text::Shared(Arc::from(self.0.into())))
    }
}
