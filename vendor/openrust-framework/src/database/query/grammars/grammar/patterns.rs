use crate::database::{
    Connection, DatabaseError, DatabaseResult, Value,
    query::{Column, IntoExpr},
};

use super::Dialect;

#[derive(Clone)]
pub(in crate::database::query) struct TextPattern {
    expression: Column,
    pattern: Pattern,
}

#[derive(Clone)]
enum Pattern {
    Like {
        expression: Column,
        case_sensitive: bool,
    },
    Literal(String),
}

impl TextPattern {
    pub fn like(expression: Column, pattern: impl IntoExpr, case_sensitive: bool) -> Self {
        Self {
            expression,
            pattern: Pattern::Like {
                expression: pattern.into_expr(),
                case_sensitive,
            },
        }
    }

    pub fn literal(expression: Column, prefix: &str, text: &str, suffix: &str) -> Self {
        let mut pattern = String::with_capacity(prefix.len() + text.len() + suffix.len());
        pattern.push_str(prefix);
        for character in text.chars() {
            if matches!(character, '\\' | '%' | '_') {
                pattern.push('\\');
            }
            pattern.push(character);
        }
        pattern.push_str(suffix);
        Self {
            expression,
            pattern: Pattern::Literal(pattern),
        }
    }

    pub fn has_subquery(&self) -> bool {
        self.expression.has_subquery()
            || matches!(&self.pattern, Pattern::Like { expression, .. } if expression.has_subquery())
    }

    pub fn map_identifiers(&mut self, map: &impl Fn(&mut String)) {
        self.expression.map_identifiers(map);
        if let Pattern::Like { expression, .. } = &mut self.pattern {
            expression.map_identifiers(map);
        }
    }

    pub fn compile(
        &self,
        connection: &Connection,
        qualifier: Option<&str>,
        sql: &mut String,
        bindings: &mut Vec<Value>,
        negated: bool,
    ) -> DatabaseResult<()> {
        let dialect = connection.grammar.dialect;
        let case_sensitive = matches!(
            self.pattern,
            Pattern::Like {
                case_sensitive: true,
                ..
            }
        );
        let operator = match (dialect, case_sensitive) {
            (Dialect::Postgres, false) => "ilike ",
            (Dialect::Sqlite, true) => "glob ",
            _ => "like ",
        };
        match (dialect, case_sensitive) {
            (Dialect::Postgres, _) => sql.push_str("cast("),
            (Dialect::SqlServer, true) => sql.push_str("convert(nvarchar(max), "),
            _ => {}
        }
        self.expression
            .compile(connection, qualifier, sql, bindings, false)?;
        match (dialect, case_sensitive) {
            (Dialect::Postgres, _) => sql.push_str(" as text)"),
            (Dialect::MySql, false) if self.expression.json_path().is_some() => {
                sql.push_str(" collate utf8mb4_unicode_ci");
            }
            (Dialect::SqlServer, true) => sql.push_str(") collate Latin1_General_100_BIN2"),
            _ => {}
        }
        sql.push_str(if negated { " not " } else { " " });
        sql.push_str(operator);
        match &self.pattern {
            Pattern::Literal(pattern) => {
                sql.push('?');
                let value = if dialect == Dialect::SqlServer {
                    // T-SQL 还将左方括号视为通配符。
                    pattern.replace('[', r"\[")
                } else {
                    pattern.clone()
                };
                bindings.push(value.into());
                match dialect {
                    Dialect::MySql => sql.push_str(" escape 0x5c"),
                    Dialect::Sqlite | Dialect::SqlServer => sql.push_str(" escape '\\'"),
                    Dialect::Postgres => {}
                }
            }
            Pattern::Like { expression, .. } if dialect == Dialect::Sqlite && case_sensitive => {
                match expression.bound_value() {
                    Some(Value::Text(pattern)) => {
                        sql.push('?');
                        bindings.push(glob_pattern(pattern).into());
                    }
                    Some(Value::Null) => sql.push_str("null"),
                    _ => {
                        return Err(DatabaseError::InvalidQuery(
                            "SQLite 区分大小写的 LIKE 需要绑定的文本模式",
                        ));
                    }
                }
            }
            Pattern::Like { expression, .. } => {
                let mysql_case_sensitive = dialect == Dialect::MySql && case_sensitive;
                if mysql_case_sensitive {
                    // NULL 和二进制模式也需要转换为排序规则使用的字符集。
                    sql.push_str("convert(");
                }
                expression.compile(connection, qualifier, sql, bindings, false)?;
                if mysql_case_sensitive {
                    sql.push_str(" using utf8mb4) collate utf8mb4_bin");
                }
            }
        }
        Ok(())
    }
}

fn glob_pattern(pattern: &str) -> String {
    let mut glob = String::with_capacity(pattern.len());
    for character in pattern.chars() {
        match character {
            '%' => glob.push('*'),
            '_' => glob.push('?'),
            '*' => glob.push_str("[*]"),
            '?' => glob.push_str("[?]"),
            '[' => glob.push_str("[[]"),
            character => glob.push(character),
        }
    }
    glob
}
