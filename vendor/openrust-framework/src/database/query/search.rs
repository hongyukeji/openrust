use std::{
    fmt,
    ops::{BitAnd, BitOr, Not},
};

use crate::database::{Connection, DatabaseError, DatabaseResult, Value};

use super::{Column, Conditions, FullTextOptions, Order, PostgresFullTextMode, grammars::Grammar};

/// 创建可用作条件或相关度排序的全文检索。
pub fn search(columns: impl IntoIterator<Item: Into<Column>>, terms: impl Into<String>) -> Search {
    Search {
        columns: columns.into_iter().map(Into::into).collect(),
        terms: terms.into(),
        language: None,
        mode: Mode::Natural,
    }
}

/// 原生数据库全文检索及其查询模式。
#[derive(Clone)]
#[must_use]
pub struct Search {
    columns: Vec<Column>,
    terms: String,
    language: Option<String>,
    mode: Mode,
}

#[derive(Clone, Copy, Debug)]
enum Mode {
    Natural,
    Phrase,
    WebSearch,
    Boolean,
    Expanded,
}

impl fmt::Debug for Search {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("Search")
            .field(
                "columns",
                &self.columns.iter().map(Column::label).collect::<Vec<_>>(),
            )
            .field("terms", &self.terms)
            .field("language", &self.language)
            .field("mode", &self.mode)
            .finish()
    }
}

impl Search {
    /// 指定 PostgreSQL 文本检索配置。默认使用 `english`。
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    /// 在 PostgreSQL 上按词序匹配短语。
    pub fn phrase(self) -> Self {
        Self {
            mode: Mode::Phrase,
            ..self
        }
    }

    /// 在 PostgreSQL 上按网页搜索语法解析查询词。
    pub fn websearch(self) -> Self {
        Self {
            mode: Mode::WebSearch,
            ..self
        }
    }

    /// 在 MySQL 和 MariaDB 上按布尔模式解析查询词。
    pub fn boolean(self) -> Self {
        Self {
            mode: Mode::Boolean,
            ..self
        }
    }

    /// 在 MySQL 和 MariaDB 上使用自然语言查询扩展。
    pub fn expanded(self) -> Self {
        Self {
            mode: Mode::Expanded,
            ..self
        }
    }

    /// 返回可用于投影和排序的相关度分数。
    #[must_use]
    pub fn relevance(&self) -> Column {
        Column::search_relevance(self.clone())
    }

    pub(super) fn map_identifiers(&mut self, map: &impl Fn(&mut String)) {
        self.columns
            .iter_mut()
            .for_each(|column| column.map_identifiers(map));
    }

    pub(super) fn has_subquery(&self) -> bool {
        self.columns.iter().any(Column::has_subquery)
    }

    pub(super) fn compile(
        &self,
        connection: &Connection,
        qualifier: Option<&str>,
        sql: &mut String,
        bindings: &mut Vec<Value>,
        relevance: bool,
    ) -> DatabaseResult<()> {
        let grammar = &connection.grammar;
        if self.columns.is_empty() || self.columns.iter().any(|column| {
            matches!(column, Column::Identifier(name) if name.rsplit('.').next() == Some("*"))
        }) {
            return Err(DatabaseError::InvalidQuery("全文检索需要至少一个明确的列"));
        }
        if !grammar.is_postgres() && !grammar.is_mysql() {
            return Err(DatabaseError::UnsupportedOperation("全文检索表达式"));
        }

        let options = self.options(grammar)?;
        let mut columns = Vec::with_capacity(self.columns.len());
        for column in &self.columns {
            let mut expression = String::new();
            column.compile(connection, qualifier, &mut expression, bindings, false)?;
            columns.push(expression);
        }
        match options {
            SearchOptions::Postgres { language, mode } => {
                let vectors = columns
                    .into_iter()
                    .map(|column| Grammar::postgres_text_vector_expression(&column, language))
                    .collect::<Vec<_>>()
                    .join(" || ");
                let query = Grammar::postgres_text_query(mode, language);
                if relevance {
                    sql.push_str(&format!("ts_rank({vectors}, {query})"));
                } else {
                    sql.push_str(&format!("({vectors}) @@ {query}"));
                }
            }
            SearchOptions::MySql(options) => {
                sql.push_str(&Grammar::mysql_text_search(&columns.join(", "), options)?);
            }
        }
        bindings.push(self.terms.clone().into());
        Ok(())
    }

    fn options(&self, grammar: &Grammar) -> DatabaseResult<SearchOptions<'_>> {
        if grammar.is_postgres() {
            let mode = match self.mode {
                Mode::Natural => PostgresFullTextMode::Plain,
                Mode::Phrase => PostgresFullTextMode::Phrase,
                Mode::WebSearch => PostgresFullTextMode::WebSearch,
                Mode::Boolean | Mode::Expanded => {
                    return Err(DatabaseError::UnsupportedOperation("MySQL 全文检索模式"));
                }
            };
            let language = self.language.as_deref().unwrap_or("english");
            if language.is_empty()
                || !language
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            {
                return Err(DatabaseError::InvalidQuery(
                    "全文检索配置名只允许字母、数字和下划线",
                ));
            }
            Ok(SearchOptions::Postgres { language, mode })
        } else {
            let options = match self.mode {
                Mode::Natural => FullTextOptions::NaturalLanguage,
                Mode::Boolean => FullTextOptions::Boolean,
                Mode::Expanded => FullTextOptions::QueryExpansion,
                Mode::Phrase | Mode::WebSearch => {
                    return Err(DatabaseError::UnsupportedOperation(
                        "PostgreSQL 全文检索模式",
                    ));
                }
            };
            Ok(SearchOptions::MySql(options))
        }
    }
}

enum SearchOptions<'a> {
    Postgres {
        language: &'a str,
        mode: PostgresFullTextMode,
    },
    MySql(FullTextOptions),
}

impl From<Search> for Order {
    fn from(search: Search) -> Self {
        Column::search_relevance(search).desc()
    }
}

impl<C: Into<Conditions>> BitAnd<C> for Search {
    type Output = Conditions;

    fn bitand(self, condition: C) -> Self::Output {
        Conditions::from(self) & condition
    }
}

impl<C: Into<Conditions>> BitOr<C> for Search {
    type Output = Conditions;

    fn bitor(self, condition: C) -> Self::Output {
        Conditions::from(self) | condition
    }
}

impl Not for Search {
    type Output = Conditions;

    fn not(self) -> Self::Output {
        !Conditions::from(self)
    }
}
