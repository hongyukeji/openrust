use std::sync::Arc;

use crate::database::{
    Connection, DatabaseError, DatabaseFuture, DatabaseManager, DatabaseResult, Row, Transaction,
    Value,
    query::{Builder, Record},
};

use super::{MigrationRecord, MigrationRepositoryInterface};

pub(super) enum LedgerChange<'a> {
    Record { name: &'a str, batch: u64 },
    Remove(&'a MigrationRecord),
}

/// Stores migration history in the configured migration table on the writer.
pub struct DatabaseMigrationRepository {
    manager: Arc<DatabaseManager>,
    source: Option<String>,
    table: String,
}

impl DatabaseMigrationRepository {
    pub fn new(manager: Arc<DatabaseManager>, source: Option<&str>, table: &str) -> Self {
        Self {
            manager,
            source: source.map(str::to_owned),
            table: table.to_owned(),
        }
    }

    fn connection(&self) -> DatabaseResult<Connection> {
        self.manager.migration_connection(self.source.as_deref())
    }

    pub(super) fn belongs_to(&self, connection: &Connection) -> DatabaseResult<bool> {
        Ok(Arc::ptr_eq(&self.connection()?.pools, &connection.pools))
    }

    pub(super) async fn apply(
        &self,
        change: LedgerChange<'_>,
        transaction: Option<&mut Transaction>,
    ) -> DatabaseResult<()> {
        let query: Builder<'_> = match transaction {
            Some(transaction) => transaction.table(&self.table),
            None => self.connection()?.table(&self.table),
        };
        match change {
            LedgerChange::Record { name, batch } => {
                query
                    .insert(&[Record::from([
                        ("migration".into(), name.into()),
                        ("batch".into(), Value::Unsigned(batch)),
                    ])])
                    .await?;
            }
            LedgerChange::Remove(migration) => {
                query
                    .r#where("id", "=", Value::Unsigned(migration.id))
                    .delete()
                    .await?;
            }
        }
        Ok(())
    }

    pub(super) async fn records(&self) -> DatabaseResult<Vec<MigrationRecord>> {
        self.connection()?
            .table(&self.table)
            .use_write_pdo()
            .order_by_desc("batch")
            .order_by_desc("migration")
            .get_rows()
            .await?
            .iter()
            .map(record)
            .collect()
    }
}

impl MigrationRepositoryInterface for DatabaseMigrationRepository {
    fn set_source(&mut self, name: Option<&str>) {
        self.source = name.map(str::to_owned);
    }

    fn get_ran(&mut self) -> DatabaseFuture<'_, DatabaseResult<Vec<String>>> {
        Box::pin(async move {
            self.connection()?
                .table(&self.table)
                .use_write_pdo()
                .order_by_column("batch", "asc")
                .order_by_column("migration", "asc")
                .pluck_values("migration")
                .await?
                .iter()
                .map(migration_name)
                .collect()
        })
    }

    fn get_migrations(
        &mut self,
        steps: u64,
    ) -> DatabaseFuture<'_, DatabaseResult<Vec<MigrationRecord>>> {
        Box::pin(async move {
            self.connection()?
                .table(&self.table)
                .use_write_pdo()
                .r#where("batch", ">=", 1)
                .order_by_desc("batch")
                .order_by_desc("migration")
                .limit(steps)
                .get_rows()
                .await?
                .iter()
                .map(record)
                .collect()
        })
    }

    fn get_migrations_by_batch(
        &mut self,
        batch: u64,
    ) -> DatabaseFuture<'_, DatabaseResult<Vec<MigrationRecord>>> {
        Box::pin(async move {
            self.connection()?
                .table(&self.table)
                .use_write_pdo()
                .r#where("batch", "=", Value::Unsigned(batch))
                .order_by_desc("migration")
                .get_rows()
                .await?
                .iter()
                .map(record)
                .collect()
        })
    }

    fn get_last(&mut self) -> DatabaseFuture<'_, DatabaseResult<Vec<MigrationRecord>>> {
        Box::pin(async move {
            let connection = self.connection()?;
            let mut latest = connection
                .table(&self.table)
                .select_raw("max(batch)", vec![]);
            connection
                .table(&self.table)
                .use_write_pdo()
                .select(["id", "migration", "batch"])
                .where_sub("batch", "=", &mut latest)?
                .order_by_desc("migration")
                .get_rows()
                .await?
                .iter()
                .map(record)
                .collect()
        })
    }

    fn get_migration_batches(&mut self) -> DatabaseFuture<'_, DatabaseResult<Vec<(String, u64)>>> {
        Box::pin(async move {
            self.connection()?
                .table(&self.table)
                .use_write_pdo()
                .select(["migration", "batch"])
                .order_by_column("batch", "asc")
                .order_by_column("migration", "asc")
                .get_rows()
                .await?
                .iter()
                .map(|row| {
                    Ok((
                        migration_name(ledger_column(row, "migration")?)?,
                        unsigned(ledger_column(row, "batch")?)?,
                    ))
                })
                .collect()
        })
    }

    fn get_next_batch_number(&mut self) -> DatabaseFuture<'_, DatabaseResult<u64>> {
        Box::pin(async move {
            let batch = self
                .connection()?
                .table(&self.table)
                .use_write_pdo()
                .max_untyped("batch")
                .await?;
            let batch = if batch == Value::Null {
                0
            } else {
                unsigned(&batch)?
            };
            batch
                .checked_add(1)
                .ok_or(DatabaseError::InvalidMigration("batch overflow"))
        })
    }

    fn create_repository(&mut self) -> DatabaseFuture<'_, DatabaseResult<()>> {
        Box::pin(async move {
            let localizer = self.manager.localizer()?;
            let translate = |key| localizer.string(key, &Default::default(), None);
            self.connection()?
                .get_schema_builder()
                .create(&self.table, |table| -> DatabaseResult<()> {
                    table.comment(translate("schema.tables.migrations")?);
                    table
                        .increments("id")
                        .comment(translate("schema.columns.id")?);
                    table
                        .string("migration", 255)
                        .comment(translate("schema.columns.migration")?);
                    table
                        .integer("batch")
                        .comment(translate("schema.columns.batch")?);
                    Ok(())
                })
                .await
        })
    }

    fn repository_exists(&mut self) -> DatabaseFuture<'_, DatabaseResult<bool>> {
        Box::pin(async move {
            self.connection()?
                .get_schema_builder()
                .has_table(&self.table)
                .await
        })
    }

    fn delete_repository(&mut self) -> DatabaseFuture<'_, DatabaseResult<()>> {
        Box::pin(async move {
            self.connection()?
                .get_schema_builder()
                .drop(&self.table)
                .await
        })
    }

    fn log<'a>(&'a mut self, file: &'a str, batch: u64) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(self.apply(LedgerChange::Record { name: file, batch }, None))
    }

    fn delete<'a>(
        &'a mut self,
        migration: &'a MigrationRecord,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(self.apply(LedgerChange::Remove(migration), None))
    }
}

fn unsigned(value: &Value) -> DatabaseResult<u64> {
    match value {
        Value::Unsigned(value) => Ok(*value),
        Value::Integer(value) => {
            u64::try_from(*value).map_err(|_| DatabaseError::InvalidMigration("ledger number"))
        }
        _ => Err(DatabaseError::InvalidMigration("ledger number")),
    }
}

fn ledger_column<'a>(row: &'a Row, key: &str) -> DatabaseResult<&'a Value> {
    row.get(key)
        .ok_or(DatabaseError::InvalidMigration("ledger column"))
}

fn migration_name(value: &Value) -> DatabaseResult<String> {
    let Value::Text(migration) = value else {
        return Err(DatabaseError::InvalidMigration("ledger name"));
    };
    Ok(migration.clone())
}

fn record(row: &Row) -> DatabaseResult<MigrationRecord> {
    Ok(MigrationRecord {
        id: unsigned(ledger_column(row, "id")?)?,
        migration: migration_name(ledger_column(row, "migration")?)?,
        batch: unsigned(ledger_column(row, "batch")?)?,
    })
}
