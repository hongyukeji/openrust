use std::sync::Arc;

use crate::contracts::config::Repository;
use crate::database::{
    Connection, DatabaseError, DatabaseFuture, DatabaseResult, Transaction, Value,
    events::QueryRole, schema,
};

/// A compiled migration registered with the application.
pub trait Migration: Send + Sync {
    /// Resolves a potentially configuration-derived name from the owning application.
    fn get_connection(&self, _config: &dyn Repository) -> DatabaseResult<Option<String>> {
        Ok(None)
    }

    /// Allows the migrator to run the whole migration in a schema transaction.
    fn within_transaction(&self) -> bool {
        true
    }

    /// 允许需要专用 Schema 会话的方言单独退出迁移事务。
    fn within_transaction_on(&self, _driver: &str) -> bool {
        self.within_transaction()
    }

    #[doc(hidden)]
    fn __uses_transaction_callback(&self) -> bool {
        false
    }

    /// 报告该迁移是否提供回滚操作，供迁移器在执行整个批次前检查。
    fn can_rollback(&self) -> bool {
        true
    }

    /// 工厂生成的迁移可声明已经提供同一表结构的历史迁移。
    #[doc(hidden)]
    fn __covered_by(&self) -> Option<&'static str> {
        None
    }

    fn should_run<'a>(
        &'a self,
        _connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<bool>> {
        Box::pin(async { Ok(true) })
    }

    fn up<'a>(
        &'a self,
        connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>>;
    fn down<'a>(
        &'a self,
        connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>>;
}

type MigrationFunction =
    for<'a> fn(&'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>>;
type ConnectionMigrationFunction =
    for<'a> fn(&'a Connection) -> DatabaseFuture<'a, DatabaseResult<()>>;
type TransactionMigrationFunction =
    for<'a> fn(&'a mut Transaction) -> DatabaseFuture<'a, DatabaseResult<()>>;

enum MigrationStep {
    Context(MigrationFunction),
    Connection(ConnectionMigrationFunction),
    Transaction(TransactionMigrationFunction),
}

impl MigrationStep {
    fn run<'a>(&self, context: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        match *self {
            Self::Context(step) => step(context),
            Self::Connection(step) => Box::pin(context.run_on_connection(step)),
            Self::Transaction(step) => Box::pin(context.run_on_transaction(step)),
        }
    }
}

/// 将迁移函数注册为编译期迁移。需要撤销能力时显式提供反向操作。
pub struct MigrationDefinition {
    migrate: MigrationStep,
    rollback: Option<MigrationStep>,
    transactional: bool,
}

impl MigrationDefinition {
    pub const fn new(migrate: MigrationFunction) -> Self {
        Self {
            migrate: MigrationStep::Context(migrate),
            rollback: None,
            transactional: true,
        }
    }

    /// 在迁移器管理的事务中执行迁移及其撤销函数。
    pub const fn in_transaction(
        migrate: TransactionMigrationFunction,
        rollback: Option<TransactionMigrationFunction>,
    ) -> Self {
        Self {
            migrate: MigrationStep::Transaction(migrate),
            rollback: match rollback {
                Some(step) => Some(MigrationStep::Transaction(step)),
                None => None,
            },
            transactional: true,
        }
    }

    /// 在选定连接上执行迁移，由各条语句和显式事务控制提交。
    pub const fn on_connection(
        migrate: ConnectionMigrationFunction,
        rollback: Option<ConnectionMigrationFunction>,
    ) -> Self {
        Self {
            migrate: MigrationStep::Connection(migrate),
            rollback: match rollback {
                Some(step) => Some(MigrationStep::Connection(step)),
                None => None,
            },
            transactional: false,
        }
    }

    pub const fn with_rollback(mut self, rollback: MigrationFunction) -> Self {
        self.rollback = Some(MigrationStep::Context(rollback));
        self
    }

    pub const fn without_transaction(mut self) -> Self {
        self.transactional = false;
        self
    }
}

impl Migration for MigrationDefinition {
    fn within_transaction(&self) -> bool {
        self.transactional
    }

    fn __uses_transaction_callback(&self) -> bool {
        matches!(self.migrate, MigrationStep::Transaction(_))
    }

    fn can_rollback(&self) -> bool {
        self.rollback.is_some()
    }

    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        self.migrate.run(context)
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        match &self.rollback {
            Some(rollback) => rollback.run(context),
            None => Box::pin(async {
                Err(crate::database::DatabaseError::InvalidMigration(
                    "该迁移仅支持向前执行",
                ))
            }),
        }
    }
}

/// Executes migration operations on the selected connection, or records SQL in pretend mode.
pub struct MigrationContext {
    connection: Connection,
    config: Arc<dyn Repository>,
    transaction: Option<Transaction>,
    statements: Option<Vec<String>>,
}

impl MigrationContext {
    pub(super) fn new(connection: Connection, config: Arc<dyn Repository>, pretend: bool) -> Self {
        Self {
            connection,
            config,
            transaction: None,
            statements: pretend.then(Vec::new),
        }
    }

    /// 返回当前迁移所属应用的配置。
    pub fn configuration(&self) -> &dyn Repository {
        self.config.as_ref()
    }

    pub fn get_schema_builder(&mut self) -> schema::Builder<'_> {
        self.schema()
    }

    /// 返回使用当前迁移事务或预演连接的结构构建器。
    pub fn schema(&mut self) -> schema::Builder<'_> {
        match &mut self.statements {
            Some(statements) => schema::Builder::pretend(&self.connection, statements),
            None => match &mut self.transaction {
                Some(transaction) => transaction.get_schema_builder(),
                None => self.connection.get_schema_builder(),
            },
        }
    }

    /// 真实迁移从当前事务或写连接读取，预演时跳过数据查询。
    pub fn query_table(&mut self, table: &str) -> Option<super::super::query::Builder<'_>> {
        if self.statements.is_some() {
            return None;
        }
        Some(match &mut self.transaction {
            Some(transaction) => transaction.table(table),
            None => self.connection.table(table).use_write_pdo(),
        })
    }

    pub async fn statement(&mut self, sql: &str, bindings: &[Value]) -> DatabaseResult<bool> {
        if let Some(statements) = &mut self.statements {
            statements.push(sql.to_owned());
            return Ok(true);
        }
        match &mut self.transaction {
            Some(transaction) => transaction.statement(sql, bindings).await,
            None => self.connection.statement(sql, bindings).await,
        }
    }

    async fn run_on_connection(&mut self, step: ConnectionMigrationFunction) -> DatabaseResult<()> {
        let mut connection = self.connection.clone().outside_transaction();
        connection.query_role = Some(QueryRole::Write);
        if let Some(statements) = &mut self.statements {
            let queries = connection.pretend(step).await?;
            statements.extend(queries.into_iter().map(|entry| entry.query));
            Ok(())
        } else {
            step(&connection).await
        }
    }

    async fn run_on_transaction(
        &mut self,
        step: TransactionMigrationFunction,
    ) -> DatabaseResult<()> {
        if let Some(statements) = &mut self.statements {
            let queries = self
                .connection
                .pretend(|connection| {
                    Box::pin(async move {
                        step(&mut Transaction::migration_preview(connection.clone())).await
                    })
                })
                .await?;
            statements.extend(queries.into_iter().map(|entry| entry.query));
            return Ok(());
        }
        let transaction = self
            .transaction
            .as_mut()
            .ok_or(DatabaseError::InvalidMigration(
                "事务迁移函数需要活动事务，请用连接迁移函数执行非事务操作",
            ))?;
        transaction
            .scope(|transaction| Box::pin(async move { step(&mut transaction.query_view()).await }))
            .await
    }

    /// Returns the driver used by this migration, including pretend mode.
    pub fn get_driver_name(&self) -> &'static str {
        self.connection.get_driver_name()
    }

    pub fn get_name(&self) -> &str {
        self.connection.get_name()
    }

    pub(super) fn take_statements(self) -> Vec<String> {
        self.statements.unwrap_or_default()
    }

    pub(super) async fn begin_transaction(
        &mut self,
        enabled: bool,
        typed: bool,
    ) -> DatabaseResult<()> {
        if enabled && typed {
            self.transaction = Some(self.connection.begin_migration_transaction().await?);
        } else if enabled
            && (self.connection.is_postgres()
                || self.connection.is_sql_server()
                || self.connection.is_sqlite())
        {
            self.transaction = Some(self.connection.begin_transaction().await?);
        }
        Ok(())
    }

    pub(super) fn transaction(&mut self) -> Option<&mut Transaction> {
        self.transaction.as_mut()
    }

    pub(super) fn connection(&self) -> &Connection {
        &self.connection
    }

    pub(super) async fn finish(&mut self, result: DatabaseResult<()>) -> DatabaseResult<()> {
        match self.transaction.take() {
            Some(mut transaction) => transaction.finish(1, result).await,
            None => result,
        }
    }
}

/// A migration and its source path in the compiled application.
pub struct MigrationEntry {
    pub path: &'static str,
    pub migration: &'static dyn Migration,
    pub(super) covered_by: Option<&'static str>,
    pub(super) requires_history: Option<&'static str>,
    pub(crate) build: Option<u64>,
}

impl MigrationEntry {
    pub const fn new(path: &'static str, migration: &'static dyn Migration) -> Self {
        Self {
            path,
            migration,
            covered_by: None,
            requires_history: None,
            build: None,
        }
    }

    #[doc(hidden)]
    pub const fn __with_build(mut self, build: u64) -> Self {
        self.build = Some(build);
        self
    }

    /// 已记账的合并迁移覆盖当前表结构，沿用其批次而无需重复执行。
    pub const fn covered_by(mut self, name: &'static str) -> Self {
        self.covered_by = Some(name);
        self
    }

    /// 只在指定的历史迁移已记账时执行此迁移。
    pub const fn requires_history(mut self, name: &'static str) -> Self {
        self.requires_history = Some(name);
        self
    }
}

/// The statically registered migration files for an application.
#[derive(Default)]
pub struct MigrationRegistry(pub &'static [MigrationEntry]);
