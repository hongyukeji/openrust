use std::{
    fmt,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use super::{
    Bindings, DatabaseResult, Row, Transaction, TransactionLease,
    session::{Level, Session},
};
use crate::database::typed_query::PostgresContext;

pub(in crate::database) const BATCH_SIZE: usize = 1_000;

#[derive(Clone, Copy)]
pub(super) struct CursorId(u64);

impl fmt::Display for CursorId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "cursor_{}", self.0)
    }
}

pub(in crate::database) struct PostgresCursor {
    id: CursorId,
    session: Arc<Session>,
    level: Arc<Level>,
    depth: usize,
    open: bool,
}

pub(in crate::database) enum CursorBindings<'a> {
    Dynamic(Bindings<'a>),
    Contextual(sqlx::SqlStr, PostgresContext<'a>),
    Native(sqlx::postgres::PgArguments),
}

impl PostgresCursor {
    pub(in crate::database) async fn declare(
        transaction: &Transaction,
        lease: &mut TransactionLease,
        sql: &str,
        bindings: CursorBindings<'_>,
    ) -> DatabaseResult<Option<Self>> {
        if !transaction.connection.is_postgres() {
            return Ok(None);
        }
        let session = &transaction.session;
        for abandoned in session.take_abandoned_cursors() {
            let sql = format!("SELECT 1 FROM pg_cursors WHERE name = '{abandoned}'");
            if !lease.postgres_cursor_command(&sql).await?.is_empty() {
                lease
                    .postgres_cursor_command(&format!("CLOSE {abandoned}"))
                    .await?;
            }
        }
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let id = CursorId(NEXT_ID.fetch_add(1, Ordering::Relaxed));
        let name = id.to_string();
        let declared = match bindings {
            CursorBindings::Dynamic(bindings) => {
                lease
                    .try_declare_postgres_cursor(&name, sql, bindings)
                    .await?
            }
            CursorBindings::Contextual(sql, context) => {
                lease
                    .try_declare_contextual_postgres_cursor(&name, sql, context)
                    .await?
            }
            CursorBindings::Native(arguments) => {
                lease
                    .try_declare_native_postgres_cursor(&name, sql, arguments)
                    .await?
            }
        };
        if !declared {
            return Ok(None);
        }
        Ok(Some(Self {
            id,
            session: session.clone(),
            level: transaction.levels.last().expect("已借用事务连接").clone(),
            depth: transaction.levels.len(),
            open: true,
        }))
    }

    pub(super) async fn fetch(&self) -> DatabaseResult<Vec<Row>> {
        self.fetch_native()
            .await?
            .into_iter()
            .map(super::super::value::postgres)
            .collect()
    }

    pub(in crate::database) async fn fetch_native(
        &self,
    ) -> DatabaseResult<Vec<sqlx::postgres::PgRow>> {
        let mut physical = self.session.lock_cursor(&self.level, self.depth).await?;
        physical
            .postgres_cursor_command(&format!("FETCH {BATCH_SIZE} FROM {}", self.id))
            .await
    }

    pub(in crate::database) async fn close(mut self) -> DatabaseResult<()> {
        let mut physical = self.session.lock_cursor(&self.level, self.depth).await?;
        physical
            .postgres_cursor_command(&format!("CLOSE {}", self.id))
            .await?;
        self.open = false;
        Ok(())
    }
}

impl Drop for PostgresCursor {
    fn drop(&mut self) {
        if self.open {
            self.session.abandon_cursor(self.id);
        }
    }
}
