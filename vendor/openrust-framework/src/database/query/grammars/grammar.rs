mod json_predicates;
mod patterns;
mod temporal;

pub(in crate::database::query) use patterns::TextPattern;
pub(in crate::database::query) use temporal::TemporalValue;

use std::{fmt::Write as _, sync::Arc};

use crate::database::{
    DatabaseError, DatabaseResult, Value,
    query::{FullTextOptions, LockWait, PostgresFullTextMode, QueryLock},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dialect {
    MySql,
    Sqlite,
    Postgres,
    SqlServer,
}

#[derive(Clone, Copy)]
pub(in crate::database::query) enum DatePart {
    Date,
    Time,
    Day,
    Month,
    Year,
}

#[derive(Clone, Copy)]
pub(in crate::database::query) enum IndexHintKind {
    Use,
    Force,
    Ignore,
}

/// Compiles identifiers and pagination for the connection's SQL dialect.
#[derive(Clone)]
pub struct Grammar {
    dialect: Dialect,
    prefix: Arc<str>,
    upsert_alias: bool,
    mariadb: bool,
    truncate_cascade: bool,
}

impl Grammar {
    pub(in crate::database) fn driver(&self) -> crate::database::Driver {
        use crate::database::Driver;
        match self.dialect {
            Dialect::MySql if self.mariadb => Driver::MariaDb,
            Dialect::MySql => Driver::MySql,
            Dialect::Postgres => Driver::Postgres,
            Dialect::Sqlite => Driver::Sqlite,
            Dialect::SqlServer => Driver::SqlServer,
        }
    }

    pub(in crate::database::query) fn random(&self, seed: Option<i64>) -> String {
        match self.dialect {
            Dialect::MySql => seed.map_or_else(|| "RAND()".into(), |seed| format!("RAND({seed})")),
            Dialect::SqlServer => "NEWID()".into(),
            Dialect::Sqlite | Dialect::Postgres => "RANDOM()".into(),
        }
    }

    pub(crate) fn mysql(prefix: &str, upsert_alias: bool) -> Self {
        Self {
            dialect: Dialect::MySql,
            upsert_alias,
            prefix: prefix.into(),
            mariadb: false,
            truncate_cascade: false,
        }
    }

    pub(crate) fn mariadb(prefix: &str) -> Self {
        Self {
            mariadb: true,
            ..Self::mysql(prefix, false)
        }
    }

    pub(crate) fn sqlite(prefix: &str) -> Self {
        Self {
            dialect: Dialect::Sqlite,
            upsert_alias: false,
            prefix: prefix.into(),
            mariadb: false,
            truncate_cascade: false,
        }
    }

    pub(crate) fn postgres(prefix: &str) -> Self {
        Self {
            dialect: Dialect::Postgres,
            upsert_alias: false,
            prefix: prefix.into(),
            mariadb: false,
            truncate_cascade: true,
        }
    }

    pub(crate) fn with_truncate_cascade(mut self, cascade: bool) -> Self {
        self.truncate_cascade = cascade;
        self
    }

    pub(in crate::database::query) fn postgres_truncate(&self, target: &str) -> String {
        let cascade = if self.truncate_cascade {
            " cascade"
        } else {
            ""
        };
        format!("truncate table {target} restart identity{cascade}")
    }

    pub(crate) fn is_mariadb(&self) -> bool {
        self.mariadb
    }

    pub(crate) fn sql_server(prefix: &str) -> Self {
        Self {
            dialect: Dialect::SqlServer,
            ..Self::postgres(prefix)
        }
    }

    pub(crate) fn is_sql_server(&self) -> bool {
        self.dialect == Dialect::SqlServer
    }

    pub(crate) fn is_postgres(&self) -> bool {
        self.dialect == Dialect::Postgres
    }

    pub(in crate::database::query) fn table_hints(
        &self,
        hint: Option<(IndexHintKind, &str)>,
        lock: Option<&(QueryLock, LockWait)>,
        sql: &mut String,
    ) -> DatabaseResult<()> {
        if self.is_sql_server() {
            return compile_sql_server_hints(hint, lock, sql);
        }
        let Some((kind, names)) = hint else {
            return Ok(());
        };
        match self.dialect {
            Dialect::MySql => {
                for name in names.split(',') {
                    validate_index_name(name.trim_ascii())?;
                }
                sql.push_str(match kind {
                    IndexHintKind::Use => " use index (",
                    IndexHintKind::Force => " force index (",
                    IndexHintKind::Ignore => " ignore index (",
                });
                sql.push_str(names);
                sql.push(')');
            }
            Dialect::Sqlite if matches!(kind, IndexHintKind::Force) => {
                let mut indexes = names.split(',').map(str::trim_ascii);
                let first = indexes.next().expect("split always yields a first element");
                validate_index_name(first)?;
                for name in indexes {
                    validate_index_name(name)?;
                }
                if !names.contains(',') && !first.eq_ignore_ascii_case("primary") {
                    sql.push_str(" indexed by ");
                    sql.push_str(first);
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(in crate::database::query) fn lateral_join(
        &self,
        left: bool,
    ) -> DatabaseResult<(&'static str, &'static str)> {
        match (self.dialect, self.mariadb, left) {
            (Dialect::MySql | Dialect::Postgres, false, false) => {
                Ok((" inner join lateral ", " on true"))
            }
            (Dialect::MySql | Dialect::Postgres, false, true) => {
                Ok((" left join lateral ", " on true"))
            }
            (Dialect::SqlServer, _, false) => Ok((" cross apply ", "")),
            (Dialect::SqlServer, _, true) => Ok((" outer apply ", "")),
            _ => Err(DatabaseError::InvalidQuery("lateral join dialect")),
        }
    }

    pub(in crate::database::query) fn validate_identifier(name: &str) -> DatabaseResult<()> {
        if name.is_empty() || name.contains('\0') {
            return Err(DatabaseError::InvalidQuery("identifier"));
        }
        Ok(())
    }

    pub(crate) fn quote(&self, name: &str) -> DatabaseResult<String> {
        Self::validate_identifier(name)?;
        let delimiter = match self.dialect {
            Dialect::MySql => '`',
            Dialect::Sqlite | Dialect::Postgres => '"',
            Dialect::SqlServer => return Ok(format!("[{}]", name.replace(']', "]]"))),
        };
        Ok(format!(
            "{delimiter}{}{delimiter}",
            name.replace(delimiter, &delimiter.to_string().repeat(2))
        ))
    }

    fn segments(&self, name: &str, table: bool) -> DatabaseResult<String> {
        let segments: Vec<_> = name.split('.').collect();
        if segments.iter().any(|part| part.is_empty()) {
            return Err(DatabaseError::InvalidQuery("identifier"));
        }
        let wildcard = !table && segments.last() == Some(&"*");
        // SQLite 的通配列只能限定到表名，FROM 仍保留数据库名。
        let segments = if wildcard && matches!(self.dialect, Dialect::Sqlite) && segments.len() > 2
        {
            &segments[segments.len() - 2..]
        } else {
            segments.as_slice()
        };
        let prefixed = if table {
            segments.len().checked_sub(1)
        } else if wildcard {
            segments.len().checked_sub(2)
        } else {
            (segments.len() > 1).then_some(0)
        };
        segments
            .iter()
            .enumerate()
            .map(|(index, segment)| {
                if !table && index + 1 == segments.len() && *segment == "*" {
                    return Ok("*".to_owned());
                }
                if Some(index) == prefixed && !self.prefix.is_empty() {
                    return self.quote(&format!("{}{segment}", self.prefix));
                }
                self.quote(segment)
            })
            .collect::<DatabaseResult<Vec<_>>>()
            .map(|segments| segments.join("."))
    }

    fn wrap(&self, name: &str, table: bool, aliases: bool) -> DatabaseResult<String> {
        if aliases
            && let Some(index) = name
                .as_bytes()
                .windows(4)
                .position(|part| part.eq_ignore_ascii_case(b" as "))
        {
            let (name, alias) = name.split_at(index);
            let alias = &alias[4..];
            if alias.is_empty() {
                return Err(DatabaseError::InvalidQuery("identifier"));
            }
            let alias = if table {
                self.quote(&format!("{}{alias}", self.prefix))?
            } else {
                self.quote(alias)?
            };
            return Ok(format!("{} as {alias}", self.segments(name, table)?));
        }
        self.segments(name, table)
    }

    /// 编译表标识符并应用连接的表前缀。
    pub fn table(&self, name: &str) -> DatabaseResult<String> {
        self.wrap(name, true, true)
    }

    pub(in crate::database::query) fn table_in_database(
        &self,
        name: &str,
        database: &str,
    ) -> DatabaseResult<String> {
        let table = self.table(name)?;
        let relation = name
            .as_bytes()
            .windows(4)
            .position(|part| part.eq_ignore_ascii_case(b" as "))
            .map_or(name, |alias| &name[..alias]);
        if relation.contains('.') {
            return Ok(table);
        }
        Ok(format!("{}.{table}", self.quote(database)?))
    }

    /// 按当前方言编译列标识符。
    pub fn column(&self, name: &str) -> DatabaseResult<String> {
        self.wrap(name, false, false)
    }

    pub(crate) fn projection(&self, name: &str) -> DatabaseResult<String> {
        self.wrap(name, false, true)
    }

    pub(crate) fn null_safe_operator(&self) -> &'static str {
        match self.dialect {
            Dialect::MySql => "<=>",
            Dialect::Sqlite => "is",
            Dialect::Postgres => "is not distinct from",
            Dialect::SqlServer => "=",
        }
    }

    pub(in crate::database::query) fn bound_expression(
        &self,
        value: &crate::database::Value,
    ) -> &'static str {
        use crate::database::Value;

        if !self.is_postgres() {
            return "?";
        }
        // 独立表达式的参数可能没有列类型可供 PostgreSQL 推断。
        match value {
            Value::Bool(_) => "cast(? as boolean)",
            Value::Integer(_) | Value::Unsigned(_) => "cast(? as bigint)",
            Value::Real(_) => "cast(? as double precision)",
            Value::Bytes(_) => "cast(? as bytea)",
            Value::Json(_) | Value::RawJson(_) | Value::InvalidJson(_) => "cast(? as jsonb)",
            Value::Null | Value::Text(_) => "?",
        }
    }

    pub(in crate::database::query) fn date_part(
        &self,
        part: DatePart,
        column: &str,
        operator: &str,
    ) -> DatabaseResult<String> {
        let column = self.column(column)?;
        let function = part.name();
        let format = part.sqlite_format();
        Ok(match self.dialect {
            Dialect::MySql => format!("{function}({column}) {operator} ?"),
            Dialect::Postgres | Dialect::SqlServer
                if matches!(part, DatePart::Date | DatePart::Time) =>
            {
                format!("cast({column} as {function}) {operator} ?")
            }
            Dialect::Postgres => format!("extract({function} from {column}) {operator} ?"),
            Dialect::SqlServer => format!("datepart({function}, {column}) {operator} ?"),
            Dialect::Sqlite => format!("strftime('{format}', {column}) {operator} cast(? as text)"),
        })
    }

    pub(in crate::database::query) fn vector_distance(
        &self,
        left: &str,
        right: &str,
    ) -> DatabaseResult<String> {
        self.ensure_vector_support()?;
        if self.is_postgres() {
            Ok(format!("({left} <=> {right})"))
        } else {
            Ok(format!("vec_distance_cosine({left}, {right})"))
        }
    }

    pub(in crate::database::query) fn vector_literal(&self) -> DatabaseResult<&'static str> {
        self.ensure_vector_support()?;
        if self.is_postgres() {
            // 先按文本绑定，让 PostgreSQL 通过 pgvector 解析向量。
            Ok("cast(cast(? as text) as vector)")
        } else {
            Ok("vec_fromtext(?)")
        }
    }

    pub(in crate::database::query) fn ensure_vector_support(&self) -> DatabaseResult<()> {
        if self.is_postgres() || self.is_mariadb() {
            Ok(())
        } else {
            Err(DatabaseError::UnsupportedOperation(
                "vector distance queries",
            ))
        }
    }

    pub(in crate::database::query) fn full_text(
        &self,
        columns: &[String],
        options: FullTextOptions,
    ) -> DatabaseResult<String> {
        if self.is_postgres() {
            let (vectors, tsquery) = self.postgres_full_text(columns, options, false)?;
            return Ok(format!("({vectors}) @@ {tsquery}"));
        }
        if !self.is_mysql() {
            return Err(DatabaseError::InvalidQuery(
                "full-text search is unavailable for this database driver",
            ));
        }
        if columns.is_empty()
            || columns
                .iter()
                .any(|column| column.rsplit('.').next() == Some("*"))
        {
            return Err(DatabaseError::InvalidQuery(
                "full-text search requires indexed columns",
            ));
        }
        let columns = columns
            .iter()
            .map(|column| self.column(column))
            .collect::<DatabaseResult<Vec<_>>>()?;
        Self::mysql_text_search(&columns.join(", "), options)
    }

    pub(in crate::database::query) fn mysql_text_search(
        columns: &str,
        options: FullTextOptions,
    ) -> DatabaseResult<String> {
        let options = match options {
            FullTextOptions::NaturalLanguage => "in natural language mode",
            FullTextOptions::Boolean => "in boolean mode",
            FullTextOptions::QueryExpansion => "in natural language mode with query expansion",
            FullTextOptions::Postgres { .. } => {
                return Err(DatabaseError::UnsupportedOperation(
                    "PostgreSQL full-text options on MySQL",
                ));
            }
        };
        Ok(format!("match ({columns}) against (? {options})"))
    }

    pub(crate) fn postgres_text_vector(
        &self,
        column: &str,
        language: &str,
    ) -> DatabaseResult<String> {
        Ok(Self::postgres_text_vector_expression(
            &self.column(column)?,
            language,
        ))
    }

    pub(in crate::database::query) fn postgres_text_vector_expression(
        column_expression: &str,
        language: &str,
    ) -> String {
        let quoted_language = language.replace('\'', "''");
        format!("to_tsvector('{quoted_language}', coalesce({column_expression}, ''))")
    }

    fn postgres_full_text(
        &self,
        columns: &[String],
        options: FullTextOptions,
        rank: bool,
    ) -> DatabaseResult<(String, String)> {
        if columns.is_empty() || columns.iter().any(|c| c.rsplit('.').next() == Some("*")) {
            return Err(DatabaseError::InvalidQuery(
                "full-text search requires indexed columns",
            ));
        }
        let (language, mode, vector) = match options {
            FullTextOptions::NaturalLanguage => ("english", PostgresFullTextMode::Plain, false),
            FullTextOptions::Postgres {
                language,
                mode,
                vector,
            } => (language, mode, vector),
            _ => {
                return Err(DatabaseError::UnsupportedOperation(
                    "MySQL full-text options on PostgreSQL",
                ));
            }
        };
        let language = Self::postgres_full_text_language(language).unwrap_or("english");
        let vectors = columns
            .iter()
            .map(|column| {
                let expr = if vector {
                    self.column(column)?
                } else {
                    self.postgres_text_vector(column, language)?
                };
                Ok(if rank && vector {
                    format!("coalesce({expr}, ''::tsvector)")
                } else {
                    expr
                })
            })
            .collect::<DatabaseResult<Vec<_>>>()?
            .join(" || ");
        Ok((vectors, Self::postgres_text_query(mode, language)))
    }

    /// 返回 PostgreSQL 全文检索支持的内置语言名称。
    pub fn postgres_full_text_language(language: &str) -> Option<&'static str> {
        const LANGUAGES: &[&str] = &[
            "simple",
            "arabic",
            "armenian",
            "basque",
            "catalan",
            "danish",
            "dutch",
            "english",
            "finnish",
            "french",
            "german",
            "greek",
            "hindi",
            "hungarian",
            "indonesian",
            "irish",
            "italian",
            "lithuanian",
            "nepali",
            "norwegian",
            "portuguese",
            "romanian",
            "russian",
            "serbian",
            "spanish",
            "swedish",
            "tamil",
            "turkish",
            "yiddish",
        ];
        LANGUAGES
            .iter()
            .copied()
            .find(|candidate| *candidate == language)
    }

    pub(in crate::database::query) fn postgres_text_query(
        mode: PostgresFullTextMode,
        language: &str,
    ) -> String {
        let mode = match mode {
            PostgresFullTextMode::Plain => "plainto_tsquery",
            PostgresFullTextMode::Phrase => "phraseto_tsquery",
            PostgresFullTextMode::WebSearch => "websearch_to_tsquery",
            PostgresFullTextMode::Raw => "to_tsquery",
        };
        format!("{mode}('{language}', ?)")
    }

    pub(in crate::database::query) fn postgres_full_text_rank(
        &self,
        columns: &[String],
        options: FullTextOptions,
    ) -> DatabaseResult<String> {
        Ok(format!(
            "{} desc",
            self.postgres_full_text_score(columns, options, false)?
        ))
    }

    /// 编译带一个搜索词绑定的 PostgreSQL 全文相关度表达式。
    pub fn postgres_full_text_score(
        &self,
        columns: &[String],
        options: FullTextOptions,
        cover_density: bool,
    ) -> DatabaseResult<String> {
        let function = if cover_density {
            "ts_rank_cd"
        } else {
            "ts_rank"
        };
        let (vectors, query) = self.postgres_full_text(columns, options, true)?;
        Ok(format!("{function}({vectors}, {query})"))
    }

    pub(in crate::database::query) fn exact_text(
        &self,
        column: &str,
        value: &str,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        let column = self.column(column)?;
        let predicate = match self.dialect {
            Dialect::MySql => {
                format!(
                    "cast(convert({column} using utf8mb4) as binary) = cast(convert(? using utf8mb4) as binary)"
                )
            }
            Dialect::Sqlite => format!("{column} collate binary = ?"),
            Dialect::Postgres => format!("{column} collate \"C\" = ?"),
            Dialect::SqlServer => {
                bindings.push(value.into());
                format!(
                    "(convert(nvarchar(max), {column}) collate Latin1_General_100_BIN2 = convert(nvarchar(max), ?) and datalength(convert(nvarchar(max), {column})) = datalength(convert(nvarchar(max), ?)))"
                )
            }
        };
        sql.push_str(&predicate);
        bindings.push(value.into());
        Ok(())
    }

    pub(crate) fn like(&self, pattern: &str, case_sensitive: bool) -> (&'static str, String) {
        match (self.dialect, case_sensitive) {
            (Dialect::Postgres, false) => ("ilike", pattern.to_owned()),
            (_, false) | (Dialect::Postgres | Dialect::SqlServer, true) => {
                ("like", pattern.to_owned())
            }
            (Dialect::MySql, true) => ("like binary", pattern.to_owned()),
            (Dialect::Sqlite, true) => {
                let mut glob = String::with_capacity(pattern.len());
                for character in pattern.chars() {
                    match character {
                        '*' => glob.push_str("[*]"),
                        '?' => glob.push_str("[?]"),
                        '%' => glob.push('*'),
                        '_' => glob.push('?'),
                        other => glob.push(other),
                    }
                }
                ("glob", glob)
            }
        }
    }

    pub(crate) fn table_prefix(&self) -> &Arc<str> {
        &self.prefix
    }

    pub(crate) fn is_mysql(&self) -> bool {
        self.dialect == Dialect::MySql
    }

    pub(in crate::database::query) fn upsert_row_alias(&self) -> Option<&'static str> {
        self.upsert_alias.then_some("orm_upsert_alias")
    }

    pub(in crate::database::query) fn upsert_incoming_column(
        &self,
        column: &str,
    ) -> DatabaseResult<String> {
        let column = self.quote(column)?;
        let qualifier = match self.dialect {
            Dialect::Postgres | Dialect::Sqlite => "excluded",
            Dialect::SqlServer => "source",
            Dialect::MySql => match self.upsert_row_alias() {
                Some(alias) => alias,
                None => return Ok(format!("values({column})")),
            },
        };
        Ok(format!("{}.{column}", self.quote(qualifier)?))
    }

    pub(in crate::database::query) fn compile_lock(
        &self,
        (lock, wait): &(QueryLock, LockWait),
        sql: &mut String,
    ) {
        let clause = match (self.dialect, lock) {
            (Dialect::MySql | Dialect::Postgres, QueryLock::Exclusive) => "for update",
            (Dialect::Postgres, QueryLock::Shared) => "for share",
            (Dialect::MySql, QueryLock::Shared)
                if !self.is_mariadb() && *wait != LockWait::Block =>
            {
                "for share"
            }
            (Dialect::MySql, QueryLock::Shared) => "lock in share mode",
            (Dialect::MySql | Dialect::Postgres, QueryLock::Raw(clause)) => clause,
            (Dialect::Sqlite | Dialect::SqlServer, _) => return,
        };
        sql.push(' ');
        sql.push_str(clause);
        sql.push_str(match wait {
            LockWait::Block => "",
            LockWait::SkipLocked => " skip locked",
            LockWait::NoWait => " nowait",
        });
    }

    pub(crate) fn wrap_union(&self, sql: &str) -> String {
        match self.dialect {
            Dialect::MySql | Dialect::Postgres => format!("({sql})"),
            Dialect::Sqlite => format!("select * from ({sql})"),
            Dialect::SqlServer => format!("select * from ({sql}) as [union_result]"),
        }
    }

    pub(crate) fn pagination(sql: &mut String, limit: Option<u64>, offset: Option<u64>) {
        if let Some(limit) = limit {
            write!(sql, " limit {limit}").expect("writing to a String");
        }
        if let Some(offset) = offset {
            write!(sql, " offset {offset}").expect("writing to a String");
        }
    }

    pub(crate) fn select_pagination(
        &self,
        sql: &mut String,
        limit: Option<u64>,
        offset: Option<u64>,
    ) {
        if limit.is_none() && offset.is_some() {
            match self.dialect {
                Dialect::MySql => sql.push_str(" limit 18446744073709551615"),
                Dialect::Sqlite => sql.push_str(" limit -1"),
                _ => {}
            }
        }
        Self::pagination(sql, limit, offset);
    }
}

fn validate_index_name(name: &str) -> DatabaseResult<()> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'))
    {
        return Err(DatabaseError::InvalidQuery("index name"));
    }
    Ok(())
}

fn compile_sql_server_hints(
    hint: Option<(IndexHintKind, &str)>,
    lock: Option<&(QueryLock, LockWait)>,
    sql: &mut String,
) -> DatabaseResult<()> {
    let force = match hint {
        Some((IndexHintKind::Force, index)) => {
            validate_index_name(index)?;
            Some(index)
        }
        _ => None,
    };
    let lock = match lock {
        Some((QueryLock::Exclusive, LockWait::SkipLocked)) => Some("rowlock, updlock, readpast"),
        Some((QueryLock::Shared, LockWait::SkipLocked)) => {
            Some("rowlock, repeatableread, readpast")
        }
        Some((QueryLock::Exclusive, LockWait::NoWait)) => {
            Some("rowlock, updlock, holdlock, nowait")
        }
        Some((QueryLock::Shared, LockWait::NoWait)) => Some("rowlock, holdlock, nowait"),
        Some((QueryLock::Exclusive, LockWait::Block)) => Some("rowlock, updlock, holdlock"),
        Some((QueryLock::Shared, LockWait::Block)) => Some("rowlock, holdlock"),
        Some((QueryLock::Raw(clause), _)) if force.is_none() => {
            sql.push(' ');
            sql.push_str(clause);
            return Ok(());
        }
        Some((QueryLock::Raw(clause), _)) => Some(sql_server_hint_list(clause)?),
        None => None,
    };
    if lock.is_none() && force.is_none() {
        return Ok(());
    }
    sql.push_str(" with (");
    if let Some(lock) = lock {
        sql.push_str(lock);
    }
    if let Some(index) = force {
        if lock.is_some() {
            sql.push_str(", ");
        }
        write!(sql, "index([{index}])").expect("writing to a String is infallible");
    }
    sql.push(')');
    Ok(())
}

fn sql_server_hint_list(clause: &str) -> DatabaseResult<&str> {
    let clause = clause.trim_ascii();
    if clause
        .get(..4)
        .is_some_and(|word| word.eq_ignore_ascii_case("with"))
        && let Some(hints) = clause[4..].trim_ascii_start().strip_prefix('(')
        && let Some(hints) = hints.strip_suffix(')')
        && !hints.trim_ascii().is_empty()
    {
        return Ok(hints.trim_ascii());
    }
    Err(DatabaseError::InvalidQuery(
        "SQL Server combined table hints",
    ))
}
