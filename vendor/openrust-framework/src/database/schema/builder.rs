use std::sync::{Arc, RwLock};

use crate::database::{
    Connection, DatabaseError, DatabaseFuture, DatabaseResult, Row, Transaction, Value,
    test_transaction,
};

use super::{
    Blueprint, KeySelector, SchemaDefaults, SchemaSession,
    grammars::{Grammar, Table},
};

mod catalog;
mod mariadb;
mod postgres;
mod sqlite;

enum Executor<'connection> {
    Connection(Connection),
    Transaction(&'connection mut Transaction),
    Session(&'connection mut SchemaSession),
    Pretend(&'connection mut Vec<String>),
}

type BlueprintResolver = Box<dyn Fn(&mut Blueprint) + Send + Sync>;

/// Inspects and changes the schema on the write connection.
pub struct Builder<'connection> {
    executor: Executor<'connection>,
    grammar: Grammar,
    schema_defaults: Arc<RwLock<SchemaDefaults>>,
    time_precision: Option<u8>,
    blueprint_resolver: Option<BlueprintResolver>,
}

impl<'connection> Builder<'connection> {
    pub(crate) fn connection(connection: Connection) -> Builder<'static> {
        let grammar = Grammar::new(&connection);
        Builder {
            schema_defaults: connection.schema_defaults.clone(),
            time_precision: connection.time_precision,
            executor: Executor::Connection(connection),
            grammar,
            blueprint_resolver: None,
        }
    }

    pub(crate) fn pretend(
        connection: &Connection,
        statements: &'connection mut Vec<String>,
    ) -> Self {
        let grammar = Grammar::new(connection);
        Self {
            executor: Executor::Pretend(statements),
            grammar,
            blueprint_resolver: None,
            schema_defaults: connection.schema_defaults.clone(),
            time_precision: connection.time_precision,
        }
    }

    pub(crate) fn transaction(transaction: &'connection mut Transaction) -> Self {
        let connection = transaction.query_connection();
        let grammar = Grammar::new(connection);
        let schema_defaults = connection.schema_defaults.clone();
        let time_precision = connection.time_precision;
        Self {
            executor: Executor::Transaction(transaction),
            grammar,
            blueprint_resolver: None,
            schema_defaults,
            time_precision,
        }
    }

    pub(super) fn session_builder(session: &'connection mut SchemaSession) -> Self {
        let connection = session.connection();
        let grammar = Grammar::new(connection);
        let schema_defaults = connection.schema_defaults.clone();
        let time_precision = connection.time_precision;
        Self {
            executor: Executor::Session(session),
            grammar,
            blueprint_resolver: None,
            schema_defaults,
            time_precision,
        }
    }

    query_callers! {
    pub async fn session(&self) -> DatabaseResult<SchemaSession> {
        let Executor::Connection(connection) = &self.executor else {
            return Err(DatabaseError::UnsupportedSchema(
                "schema session requires a connection builder",
            ));
        };
        SchemaSession::new(connection.clone()).await
    }

    pub async fn without_foreign_key_constraints<T>(
        &self,
        callback: impl for<'a> FnOnce(&'a mut SchemaSession) -> DatabaseFuture<'a, DatabaseResult<T>>
        + Send,
    ) -> DatabaseResult<T> {
        let mut session = self.session().await?;
        session.disable_foreign_key_constraints().await?;
        let result = callback(&mut session).await;
        let restore = if self.grammar.postgres() {
            session.enable_foreign_key_constraints().await.map(|_| ())
        } else {
            Ok(())
        };
        let cleanup = session.close().await;
        let output = result?;
        restore?;
        cleanup?;
        Ok(output)
    }
    }

    /// Sets the initializer for blueprints produced by this schema builder.
    pub fn blueprint_resolver(
        &mut self,
        resolver: impl Fn(&mut Blueprint) + Send + Sync + 'static,
    ) {
        self.blueprint_resolver = Some(Box::new(resolver));
    }

    fn blueprint(&self, table: &str, creating: bool) -> Blueprint {
        let mut defaults = *self
            .schema_defaults
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(precision) = self.time_precision {
            defaults.time_precision = precision;
        }
        let mut blueprint = Blueprint {
            table: table.to_owned(),
            prefix: Arc::clone(self.grammar.table_prefix()),
            creating,
            defaults,
            ..Blueprint::default()
        };
        if let Some(resolve) = &self.blueprint_resolver {
            resolve(&mut blueprint);
        }
        blueprint
    }

    fn online_blueprint(&self, blueprint: &Blueprint) -> DatabaseResult<bool> {
        let online = blueprint.has_online_index();
        if online && !(self.grammar.postgres() || self.grammar.sql_server()) {
            return Err(DatabaseError::UnsupportedSchema("online index"));
        }
        Ok(online && self.grammar.postgres())
    }

    query_callers! {
    /// Creates a database on the selected connection's server or a new SQLite file.
    pub async fn create_database(&mut self, name: &str) -> DatabaseResult<bool> {
        if self.grammar.postgres() {
            self.execute_postgres_database_ddl(self.grammar.create_database(name)?)
                .await?;
        } else if self.grammar.mysql() || self.grammar.sql_server() {
            self.execute(vec![self.grammar.create_database(name)?])
                .await?;
        } else {
            self.validate_sqlite_database_path(name)?;
            tokio::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(name)
                .await
                .map_err(DatabaseError::SchemaIo)?;
        }
        Ok(true)
    }

    /// Drops a database on the selected connection's server or removes a SQLite file.
    pub async fn drop_database_if_exists(&mut self, name: &str) -> DatabaseResult<bool> {
        if self.grammar.postgres() {
            let name = self.grammar.identifier(name)?;
            self.execute_postgres_database_ddl(format!("drop database if exists {name}"))
                .await?;
        } else if self.grammar.mysql() || self.grammar.sql_server() {
            let name = self.grammar.identifier(name)?;
            self.execute(vec![format!("drop database if exists {name}")])
                .await?;
        } else {
            self.validate_sqlite_database_path(name)?;
            if let Err(error) = tokio::fs::remove_file(name).await
                && error.kind() != std::io::ErrorKind::NotFound
            {
                return Err(DatabaseError::SchemaIo(error));
            }
        }
        Ok(true)
    }
    }

    async fn execute_postgres_database_ddl(&mut self, sql: String) -> DatabaseResult<()> {
        // PostgreSQL database-level DDL must run as a standalone statement.
        match &mut self.executor {
            Executor::Connection(connection) => connection.unprepared(&sql).await.map(|_| ()),
            Executor::Session(session) => session.execute_database_ddl(&sql).await,
            Executor::Pretend(output) => {
                output.push(sql);
                Ok(())
            }
            Executor::Transaction(_) => Err(DatabaseError::UnsupportedSchema(
                "PostgreSQL database DDL requires autocommit",
            )),
        }
    }

    async fn execute_blueprint(
        &mut self,
        statements: Vec<String>,
        online: bool,
    ) -> DatabaseResult<()> {
        if !online {
            return self.execute(statements).await;
        }
        let transaction = match &mut self.executor {
            Executor::Transaction(_) => true,
            Executor::Connection(connection) => test_transaction::active(connection),
            Executor::Session(session) => session.in_transaction()?,
            Executor::Pretend(_) => false,
        };
        if transaction {
            return Err(DatabaseError::UnsupportedSchema(
                "PostgreSQL online indexes require autocommit",
            ));
        }
        for sql in statements {
            self.execute_postgres_database_ddl(sql).await?;
        }
        Ok(())
    }

    fn validate_sqlite_database_path(&self, name: &str) -> DatabaseResult<()> {
        if !matches!(self.executor, Executor::Connection(_)) {
            return Err(DatabaseError::UnsupportedSchema(
                "SQLite database files require a connection builder",
            ));
        }
        if name.is_empty() || name.contains('\0') || name == ":memory:" || name.starts_with("file:")
        {
            return Err(DatabaseError::InvalidSchema("SQLite database file path"));
        }
        Ok(())
    }

    query_callers! {
    pub async fn create<R: super::BlueprintCallbackResult>(
        &mut self,
        table: &str,
        configure: impl FnOnce(&mut Blueprint) -> R,
    ) -> DatabaseResult<()> {
        let mut resolved_table = self.grammar.table(table)?;
        let mut blueprint = self.blueprint(table, true);
        configure(&mut blueprint).into_result()?;
        let online = self.online_blueprint(&blueprint)?;
        self.mariadb_version_for(&blueprint).await?;
        if blueprint.temporary {
            if online {
                return Err(DatabaseError::UnsupportedSchema(
                    "online index on temporary table",
                ));
            }
            if !matches!(self.executor, Executor::Session(_) | Executor::Pretend(_)) {
                return Err(DatabaseError::UnsupportedSchema(
                    "temporary table requires a schema session",
                ));
            }
            self.temporary_schema(&mut resolved_table)?;
            let sql = self.grammar.create(&resolved_table, blueprint)?;
            let cleanup = self.temporary_drop(&resolved_table, true)?;
            if let Executor::Session(session) = &mut self.executor {
                return session.create_temporary(resolved_table, cleanup, sql).await;
            }
            return self.execute(sql).await;
        }
        let sql = self.grammar.create(&resolved_table, blueprint)?;
        self.execute_blueprint(sql, online).await
    }
    }

    fn resolve_table(&self, name: &str) -> DatabaseResult<Table> {
        let table = self.grammar.table(name)?;
        Ok(match &self.executor {
            Executor::Session(session) => session.temporary_table(&table).cloned().unwrap_or(table),
            _ => table,
        })
    }

    fn temporary_schema(&self, table: &mut Table) -> DatabaseResult<()> {
        if !self.grammar.mysql() {
            let postgres = self.grammar.postgres();
            let (temporary, error) = if postgres {
                ("pg_temp", "PostgreSQL temporary table schema")
            } else {
                ("temp", "SQLite temporary table schema")
            };
            if table.schema.as_deref().is_some_and(|schema| {
                if postgres {
                    schema != temporary
                } else {
                    !schema.eq_ignore_ascii_case(temporary)
                }
            }) {
                return Err(DatabaseError::UnsupportedSchema(error));
            }
            table.schema = Some(temporary.into());
        }
        Ok(())
    }

    fn temporary_drop(&self, table: &Table, if_exists: bool) -> DatabaseResult<String> {
        let table = self.grammar.qualified(table)?;
        let temporary = if self.grammar.mysql() {
            " temporary"
        } else {
            ""
        };
        let guard = if if_exists { " if exists" } else { "" };
        Ok(format!("drop{temporary} table{guard} {table}"))
    }

    query_callers! {
    pub async fn table<R: super::BlueprintCallbackResult>(
        &mut self,
        table: &str,
        configure: impl FnOnce(&mut Blueprint) -> R,
    ) -> DatabaseResult<()> {
        let resolved_table = self.resolve_table(table)?;
        let mut blueprint = self.blueprint(table, false);
        let table = resolved_table;
        configure(&mut blueprint).into_result()?;
        let online = self.online_blueprint(&blueprint)?;
        let version = self.mariadb_version_for(&blueprint).await?;
        if version.is_some_and(|version| version < (10, 5, 2))
            && mariadb::has_rename(&blueprint)
            && !blueprint.temporary
        {
            return self.mariadb_legacy_alter(&table, blueprint).await;
        }
        if !self.grammar.mysql()
            && !self.grammar.postgres()
            && !self.grammar.sql_server()
            && blueprint.commands.iter().any(sqlite::requires_catalog)
        {
            if matches!(self.executor, Executor::Pretend(_)) {
                return Err(DatabaseError::UnsupportedSchema(
                    "SQLite rebuild needs live catalog metadata",
                ));
            }
            let Executor::Connection(connection) = &self.executor else {
                return Err(DatabaseError::UnsupportedSchema(
                    "SQLite rebuild inside an active transaction",
                ));
            };
            let grammar = self.grammar.clone();
            return connection
                .sqlite_schema_transaction(move |transaction, foreign_keys| {
                    Box::pin(sqlite::alter(
                        transaction,
                        grammar,
                        table,
                        blueprint,
                        foreign_keys,
                    ))
                })
                .await;
        }
        let sql = self.grammar.alter(&table, blueprint)?;
        self.execute_blueprint(sql, online).await
    }

    pub async fn ensure_vector_extension_exists(
        &mut self,
        schema: Option<&str>,
    ) -> DatabaseResult<()> {
        self.ensure_extension_exists("vector", schema).await
    }

    pub async fn ensure_extension_exists(
        &mut self,
        name: &str,
        schema: Option<&str>,
    ) -> DatabaseResult<()> {
        if !self.grammar.postgres() {
            return Err(DatabaseError::UnsupportedSchema("PostgreSQL extension"));
        }
        let name = self.grammar.identifier(name)?;
        let suffix = match schema.filter(|schema| !schema.trim().is_empty()) {
            Some(schema) => format!(" schema {}", self.grammar.identifier(schema)?),
            None => String::new(),
        };
        let sql = format!("create extension if not exists {name}{suffix}");
        if let Executor::Connection(connection) = &self.executor {
            connection.statement(&sql, &[]).await?;
            return Ok(());
        }
        self.execute(vec![sql]).await
    }

    pub async fn when_table_has_column(
        &mut self,
        table: &str,
        column: &str,
        configure: impl FnOnce(&mut Blueprint),
    ) -> DatabaseResult<()> {
        if self.has_column(table, column).await? {
            self.table(table, configure).await?;
        }
        Ok(())
    }

    pub async fn when_table_doesnt_have_column(
        &mut self,
        table: &str,
        column: &str,
        configure: impl FnOnce(&mut Blueprint),
    ) -> DatabaseResult<()> {
        if !self.has_column(table, column).await? {
            self.table(table, configure).await?;
        }
        Ok(())
    }

    pub async fn when_table_has_index(
        &mut self,
        table: &str,
        index: KeySelector<'_>,
        configure: impl FnOnce(&mut Blueprint),
        index_type: Option<&str>,
    ) -> DatabaseResult<()> {
        if self.has_index_with(table, index, index_type).await? {
            self.table(table, configure).await?;
        }
        Ok(())
    }

    pub async fn when_table_doesnt_have_index(
        &mut self,
        table: &str,
        index: KeySelector<'_>,
        configure: impl FnOnce(&mut Blueprint),
        index_type: Option<&str>,
    ) -> DatabaseResult<()> {
        if !self.has_index_with(table, index, index_type).await? {
            self.table(table, configure).await?;
        }
        Ok(())
    }

    /// Drops permanent tables in the selected database.
    pub async fn drop_all_tables(&mut self) -> DatabaseResult<()> {
        self.drop_schema_objects(true, false, false, false).await
    }

    /// Drops views in the selected database.
    pub async fn drop_all_views(&mut self) -> DatabaseResult<()> {
        self.drop_schema_objects(false, true, false, false).await
    }

    /// Drops user-defined types and domains in the selected PostgreSQL schemas.
    pub async fn drop_all_types(&mut self) -> DatabaseResult<()> {
        self.drop_schema_objects(false, false, true, false).await
    }
    }

    pub(in crate::database) async fn drop_schema_objects(
        &mut self,
        drop_tables: bool,
        drop_views: bool,
        drop_types: bool,
        fresh: bool,
    ) -> DatabaseResult<()> {
        let Executor::Connection(connection) = &self.executor else {
            return Err(DatabaseError::UnsupportedSchema(
                "schema cleanup requires a connection builder",
            ));
        };
        if self.grammar.postgres() {
            return postgres::drop_schema_objects(
                connection,
                drop_tables,
                drop_views,
                drop_types,
                fresh,
            )
            .await;
        }
        if drop_types {
            return Err(DatabaseError::UnsupportedSchema(
                "dropping types requires PostgreSQL",
            ));
        }
        if self.grammar.mysql() {
            return self
                .drop_mysql_schema_objects(drop_tables, drop_views)
                .await;
        }
        if !connection.is_sqlite() {
            return Err(DatabaseError::UnsupportedSchema(
                "dropping database objects",
            ));
        }
        let grammar = connection.grammar.clone();
        connection.sqlite_schema_transaction(move |transaction, _| Box::pin(async move {
            let rows = transaction.select(
                "select name, type from pragma_table_list where schema = 'main' and type in ('table','virtual','view')                  and substr(name,1,7) <> 'sqlite_' order by type = 'view' desc, name",
                &[],
            ).await?;
            for row in &rows {
                let Some(Value::Text(name)) = row.get("name") else {
                    return Err(DatabaseError::InvalidSchema("catalog table name"));
                };
                let kind = match row.get("type") {
                    Some(Value::Text(kind)) if kind == "view" && drop_views => "view",
                    Some(Value::Text(kind)) if drop_tables && matches!(kind.as_str(), "table" | "virtual") => "table",
                    _ => continue,
                };
                transaction.statement(&format!("drop {kind} main.{}", grammar.quote(name)?), &[]).await?;
            }
            Ok(())
        })).await
    }

    async fn drop_mysql_schema_objects(
        &self,
        drop_tables: bool,
        drop_views: bool,
    ) -> DatabaseResult<()> {
        let mut session = self.session().await?;
        let database = self.get_current_schema_name().to_owned();
        let grammar = self.grammar.clone();
        tokio::spawn(crate::database::events::with_inherited_query_scope(
            async move {
                let qualify = |schema, name| {
                    grammar.qualified(&Table {
                        schema: Some(schema),
                        name,
                    })
                };
                let mut schema = session.get_schema_builder();
                let views = if drop_views {
                    schema
                        .get_views(Some(&database))
                        .await?
                        .into_iter()
                        .map(|view| qualify(view.schema, view.name))
                        .collect::<DatabaseResult<Vec<_>>>()?
                } else {
                    Vec::new()
                };
                let tables = if drop_tables {
                    schema
                        .get_tables(Some(&database))
                        .await?
                        .into_iter()
                        .map(|table| qualify(table.schema, table.name))
                        .collect::<DatabaseResult<Vec<_>>>()?
                } else {
                    Vec::new()
                };
                let result = async {
                    if !views.is_empty() {
                        session
                            .execute_database_ddl(&format!("drop view {}", views.join(", ")))
                            .await?;
                    }
                    if !tables.is_empty() {
                        session.disable_foreign_key_constraints().await?;
                        session
                            .execute_database_ddl(&format!("drop table {}", tables.join(", ")))
                            .await?;
                    }
                    Ok(())
                }
                .await;
                let restore = session.close().await;
                result.and(restore)
            },
        ))
        .await
        .map_err(|_| DatabaseError::InvalidSchema("MySQL schema task interrupted"))?
    }

    query_callers! {
    pub async fn drop_columns(&mut self, table: &str, columns: &[&str]) -> DatabaseResult<()> {
        self.table(table, |blueprint| {
            blueprint.drop_column(columns);
        })
        .await
    }

    pub async fn drop(&mut self, table: &str) -> DatabaseResult<()> {
        self.drop_table(table, false).await
    }

    pub async fn drop_if_exists(&mut self, table: &str) -> DatabaseResult<()> {
        self.drop_table(table, true).await
    }
    }

    async fn drop_table(&mut self, table: &str, if_exists: bool) -> DatabaseResult<()> {
        let table = self.resolve_table(table)?;
        let temporary = self.temporary_drop(&table, if_exists)?;
        if let Executor::Session(session) = &mut self.executor
            && let Some(index) = session.temporary_index(&table)
        {
            return session.drop_temporary(index, &temporary).await;
        }
        let table = self.grammar.qualified(&table)?;
        let guard = if if_exists { " if exists" } else { "" };
        self.execute(vec![format!("drop table{guard} {table}")])
            .await
    }

    query_callers! {
    pub async fn rename(&mut self, from: &str, to: &str) -> DatabaseResult<()> {
        let from = self.resolve_table(from)?;
        let mut to = self.grammar.table(to)?;
        if self.grammar.sql_server() {
            return self
                .execute(vec![self.grammar.sql_server_rename_table(&from, &to)?])
                .await;
        }
        let temporary = match &self.executor {
            Executor::Session(session) => session.temporary_index(&from),
            _ => None,
        };
        if temporary.is_some() {
            self.temporary_schema(&mut to)?;
            if self.grammar.postgres() {
                to.schema.clone_from(&from.schema);
            }
        }
        let target = if self.grammar.mysql() {
            self.grammar.qualified(&to)?
        } else {
            if to.schema.is_some() && from.schema != to.schema {
                return Err(DatabaseError::UnsupportedSchema(
                    "SQLite cross-schema table rename",
                ));
            }
            self.grammar.identifier(&to.name)?
        };
        let source = self.grammar.qualified(&from)?;
        let sql = format!("alter table {source} rename to {target}");
        if let Some(index) = temporary {
            let cleanup = self.temporary_drop(&to, true)?;
            if let Executor::Session(session) = &mut self.executor {
                return session.rename_temporary(index, to, cleanup, &sql).await;
            }
        }
        self.execute(vec![sql]).await
    }
    }

    async fn execute(&mut self, statements: Vec<String>) -> DatabaseResult<()> {
        if statements.is_empty() {
            return Ok(());
        }
        match &mut self.executor {
            Executor::Pretend(output) => {
                output.extend(statements);
                Ok(())
            }
            Executor::Connection(connection) if self.grammar.mysql() || connection.pretending() => {
                for sql in statements {
                    connection.statement(&sql, &[]).await?;
                }
                Ok(())
            }
            Executor::Session(session) => session.execute_schema(statements).await,
            Executor::Transaction(transaction)
                if self.grammar.mysql() && transaction.allows_mysql_migration_ddl() =>
            {
                // MySQL 隐式提交 DDL，此处不能使用会被该语句清除的保存点。
                run_statements(transaction, statements.into()).await
            }
            Executor::Transaction(_) if self.grammar.mysql() => Err(
                DatabaseError::UnsupportedSchema("MySQL DDL implicitly commits"),
            ),
            Executor::Connection(connection) => {
                let statements: Arc<[String]> = statements.into();
                connection
                    .transaction_boxed(
                        |transaction| Box::pin(run_statements(transaction, statements.clone())),
                        1,
                    )
                    .await
            }
            Executor::Transaction(transaction) => {
                let statements: Arc<[String]> = statements.into();
                transaction
                    .transaction(|transaction| Box::pin(run_statements(transaction, statements)))
                    .await
            }
        }
    }

    async fn select(&mut self, sql: &str, bindings: &[Value]) -> DatabaseResult<Vec<Row>> {
        match &mut self.executor {
            Executor::Pretend(_) => Ok(Vec::new()),
            Executor::Connection(connection) => {
                connection.select_from_write_connection(sql, bindings).await
            }
            Executor::Transaction(transaction) => transaction.select(sql, bindings).await,
            Executor::Session(session) => session.select(sql, bindings).await,
        }
    }
}

async fn run_statements(
    transaction: &mut Transaction,
    statements: Arc<[String]>,
) -> DatabaseResult<()> {
    for sql in statements.iter() {
        transaction.statement(sql, &[]).await?;
    }
    Ok(())
}
