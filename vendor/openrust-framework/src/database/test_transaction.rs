use std::{
    future::Future,
    ops::{Deref, DerefMut},
    sync::Arc,
};

use tokio::sync::{Mutex, OwnedMutexGuard};

use super::{
    Connection, DatabaseError, DatabaseResult,
    connection::{PhysicalConnection, TransactionCommand},
};

#[derive(Clone)]
struct Session {
    connection: Connection,
    physical: Arc<Mutex<Option<PhysicalConnection>>>,
}

impl Session {
    async fn start(connection: Connection, description: &'static str) -> DatabaseResult<Self> {
        let mut physical = connection.acquire(false).await?;
        // Keep test-session settings out of the application's pooled connections.
        physical.retire_on_drop(true);
        physical
            .control(description, TransactionCommand::Begin)
            .await?;
        Ok(Self {
            connection,
            physical: Arc::new(Mutex::new(Some(physical))),
        })
    }

    async fn rollback(self) -> DatabaseResult<()> {
        self.finish("roll back test transaction", TransactionCommand::RollBack)
            .await
    }

    async fn finish(
        self,
        description: &'static str,
        command: TransactionCommand,
    ) -> DatabaseResult<()> {
        let mut physical = self
            .physical
            .try_lock()
            .map_err(|_| DatabaseError::UnsupportedOperation("test database session is in use"))?
            .take()
            .ok_or(DatabaseError::TransactionInterrupted)?;
        physical.control(description, command).await?;
        if is_private_sqlite(&self.connection) {
            // 保留内存库的连接和已迁移的表。取消或回滚失败仍会关闭连接。
            physical.retire_on_drop(false);
        }
        Ok(())
    }
}

pub(super) fn same_session(owner: &Connection, connection: &Connection) -> bool {
    owner.same_query_source(connection)
        || (owner.name == connection.name
            && owner.model_container.ptr_eq(&connection.model_container))
}

tokio::task_local! {
    static SESSIONS: Vec<Session>;
    static SEED_CONNECTION: Connection;
}

pub(crate) async fn limit_seeder<S, F>(connection: Connection, seeder: S) -> F::Output
where
    S: FnOnce() -> F,
    F: Future,
{
    SEED_CONNECTION
        .scope(connection, async { seeder().await })
        .await
}

pub(super) fn validate_seed_connection(connection: &Connection) -> DatabaseResult<()> {
    if SEED_CONNECTION
        .try_with(|owner| !same_session(owner, connection))
        .unwrap_or(false)
    {
        return Err(DatabaseError::UnsupportedOperation(
            "测试播种只能访问当前测试事务的连接",
        ));
    }
    Ok(())
}

fn session(connection: &Connection) -> Option<Session> {
    SESSIONS
        .try_with(|sessions| {
            sessions
                .iter()
                .rev()
                .find(|session| same_session(&session.connection, connection))
                .cloned()
        })
        .ok()
        .flatten()
}

pub(crate) fn active(connection: &Connection) -> bool {
    session(connection).is_some()
}

pub(super) fn checkout(connection: &Connection) -> DatabaseResult<Option<QueryPhysical>> {
    validate_seed_connection(connection)?;
    let Some(session) = session(connection) else {
        return Ok(None);
    };
    let physical = session
        .physical
        .try_lock_owned()
        .map_err(|_| DatabaseError::UnsupportedOperation("test database session is in use"))?;
    if physical.is_none() {
        return Err(DatabaseError::TransactionInterrupted);
    }
    Ok(Some(QueryPhysical::Scoped {
        physical,
        abandon: false,
    }))
}

pub(crate) fn validate(connections: &[Connection]) -> DatabaseResult<()> {
    for (index, connection) in connections.iter().enumerate() {
        if !connection.grammar.is_mysql()
            || active(connection)
            || connections[..index]
                .iter()
                .any(|other| same_session(connection, other))
        {
            return Err(DatabaseError::UnsupportedOperation(
                "test transactions require distinct unscoped MySQL connections",
            ));
        }
    }
    Ok(())
}

pub(crate) async fn run<T>(
    connections: Vec<Connection>,
    test: impl Future<Output = T>,
) -> DatabaseResult<T> {
    validate(&connections)?;
    run_validated(connections, test).await
}

pub(crate) fn is_private_sqlite(connection: &Connection) -> bool {
    connection.is_sqlite() && connection.get_database_name() == ":memory:"
}

pub(crate) async fn run_private_sqlite<T>(
    connection: Connection,
    test: impl Future<Output = T>,
) -> DatabaseResult<T> {
    if !is_private_sqlite(&connection) || active(&connection) {
        return Err(DatabaseError::UnsupportedOperation(
            "测试刷新需要未被占用的 SQLite 内存连接",
        ));
    }
    run_validated(vec![connection], test).await
}

/// 批量执行播种函数，让它们通过普通查询入口共享选中的事务。
pub(super) async fn run_seeder_transaction<T>(
    connection: Connection,
    work: impl Future<Output = DatabaseResult<T>>,
) -> DatabaseResult<T> {
    let session = Session::start(connection.clone(), "begin seeder transaction").await?;
    let mut sessions = SESSIONS.try_with(Clone::clone).unwrap_or_default();
    sessions.push(session.clone());
    let result = SESSIONS
        .scope(sessions, SEED_CONNECTION.scope(connection, work))
        .await;
    if result.is_ok() {
        session
            .finish("commit seeder transaction", TransactionCommand::Commit)
            .await?;
    } else {
        session
            .finish("roll back seeder transaction", TransactionCommand::RollBack)
            .await?;
    }
    result
}

async fn run_validated<T>(
    connections: Vec<Connection>,
    test: impl Future<Output = T>,
) -> DatabaseResult<T> {
    let mut started = Vec::with_capacity(connections.len());
    for connection in connections {
        match Session::start(connection, "begin test transaction").await {
            Ok(session) => started.push(session),
            Err(error) => {
                let _ = rollback(started).await;
                return Err(error);
            }
        }
    }
    let mut sessions = SESSIONS.try_with(Clone::clone).unwrap_or_default();
    sessions.extend(started.iter().cloned());
    let result = SESSIONS.scope(sessions, test).await;
    rollback(started).await?;
    Ok(result)
}

async fn rollback(sessions: Vec<Session>) -> DatabaseResult<()> {
    let mut result = Ok(());
    for session in sessions.into_iter().rev() {
        let rollback = session.rollback().await;
        result = result.and(rollback);
    }
    result
}

pub(super) enum QueryPhysical {
    Pooled(PhysicalConnection),
    Scoped {
        physical: OwnedMutexGuard<Option<PhysicalConnection>>,
        abandon: bool,
    },
}

impl QueryPhysical {
    pub(super) fn begin_nested(&mut self) {
        if let Self::Scoped { abandon, .. } = self {
            *abandon = true;
        }
    }

    pub(super) fn end_nested(&mut self) {
        if let Self::Scoped { abandon, .. } = self {
            *abandon = false;
        }
    }

    pub(super) fn validate(&self, sql: &str, prepared: bool) -> DatabaseResult<()> {
        if let Self::Scoped { physical, .. } = self {
            let verb = sql.split_ascii_whitespace().next().unwrap_or_default();
            let data_statement = [
                "SELECT", "INSERT", "UPDATE", "DELETE", "REPLACE", "WITH", "SHOW", "EXPLAIN",
            ]
            .iter()
            .any(|allowed| verb.eq_ignore_ascii_case(allowed));
            let sqlite = matches!(physical.as_ref(), Some(PhysicalConnection::Sqlite(_)));
            let sqlite_schema = sqlite
                && ["CREATE", "ALTER", "DROP"]
                    .iter()
                    .any(|allowed| verb.eq_ignore_ascii_case(allowed));
            // SQLite 的预备执行器也可能处理多条语句。测试事务禁止拼接语句。
            if !prepared
                || !(data_statement || sqlite_schema)
                || (sqlite && sql.trim().trim_end_matches(';').contains(';'))
            {
                return Err(DatabaseError::UnsupportedOperation(
                    "test transaction requires a prepared transactional statement",
                ));
            }
        }
        Ok(())
    }
}

impl Deref for QueryPhysical {
    type Target = PhysicalConnection;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Pooled(physical) => physical,
            Self::Scoped { physical, .. } => physical.as_ref().expect("checked-out test session"),
        }
    }
}

impl DerefMut for QueryPhysical {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Pooled(physical) => physical,
            Self::Scoped { physical, .. } => physical.as_mut().expect("checked-out test session"),
        }
    }
}

impl Drop for QueryPhysical {
    fn drop(&mut self) {
        if let Self::Scoped {
            physical,
            abandon: true,
        } = self
        {
            physical.take();
        }
    }
}
