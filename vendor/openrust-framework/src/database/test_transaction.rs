use std::{
    future::Future,
    ops::{Deref, DerefMut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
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
    interrupted: Arc<AtomicBool>,
    seeding: Arc<Mutex<()>>,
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
            interrupted: Arc::new(AtomicBool::new(false)),
            seeding: Arc::new(Mutex::new(())),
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
        if self.interrupted.load(Ordering::Relaxed) {
            return Err(DatabaseError::TransactionInterrupted);
        }
        physical.control(description, command).await?;
        if is_private_sqlite(&self.connection) {
            // 保留内存库的连接和已迁移的表。取消或回滚失败仍会关闭连接。
            physical.retire_on_drop(false);
        }
        Ok(())
    }
}

struct SeederSavepoint {
    session: Session,
    pending: bool,
}

impl SeederSavepoint {
    async fn control(
        &self,
        operation: &'static str,
        command: TransactionCommand,
    ) -> DatabaseResult<()> {
        self.session
            .physical
            .try_lock()
            .map_err(|_| DatabaseError::UnsupportedOperation("test database session is in use"))?
            .as_mut()
            .ok_or(DatabaseError::TransactionInterrupted)?
            .control(operation, command)
            .await
    }
}

impl Drop for SeederSavepoint {
    fn drop(&mut self) {
        if self.pending {
            // 取消或控制命令失败时禁止继续使用状态未知的外层事务。
            self.session.interrupted.store(true, Ordering::Relaxed);
        }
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

pub(super) fn with_inherited_sessions<F: Future>(future: F) -> impl Future<Output = F::Output> {
    let sessions = SESSIONS.try_with(Clone::clone).unwrap_or_default();
    let seed = SEED_CONNECTION.try_with(Clone::clone).ok();
    async move {
        let work = SESSIONS.scope(sessions, future);
        match seed {
            Some(connection) => SEED_CONNECTION.scope(connection, work).await,
            None => work.await,
        }
    }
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
    if session.interrupted.load(Ordering::Relaxed) {
        return Err(DatabaseError::TransactionInterrupted);
    }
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

pub(crate) async fn run_sqlite<T>(
    connection: Connection,
    test: impl Future<Output = T>,
) -> DatabaseResult<T> {
    if !connection.is_sqlite() || active(&connection) {
        return Err(DatabaseError::UnsupportedOperation(
            "测试刷新需要未被占用的 SQLite 连接",
        ));
    }
    run_validated(vec![connection], test).await
}

pub(crate) async fn run_postgres<T>(
    connection: Connection,
    test: impl Future<Output = T>,
) -> DatabaseResult<T> {
    if !connection.grammar.is_postgres() || active(&connection) {
        return Err(DatabaseError::UnsupportedOperation(
            "测试刷新需要未被占用的 PostgreSQL 连接",
        ));
    }
    run_validated(vec![connection], test).await
}

/// 批量执行播种函数，让它们通过普通查询入口共享选中的事务。
pub(crate) async fn run_seeder_transaction<T, E: From<DatabaseError>>(
    connection: Connection,
    work: impl Future<Output = Result<T, E>>,
) -> Result<T, E> {
    if let Some(session) = session(&connection) {
        let _seeding = session
            .seeding
            .clone()
            .try_lock_owned()
            .map_err(|_| DatabaseError::UnsupportedOperation("当前数据库事务已有播种保存点"))?;
        if session.interrupted.load(Ordering::Relaxed) {
            return Err(DatabaseError::TransactionInterrupted.into());
        }
        let mut savepoint = SeederSavepoint {
            session,
            pending: true,
        };
        savepoint
            .control("begin seeder savepoint", TransactionCommand::Begin)
            .await?;
        let result = SEED_CONNECTION.scope(connection, work).await;
        let (operation, command) = if result.is_ok() {
            ("release seeder savepoint", TransactionCommand::Commit)
        } else {
            ("roll back seeder savepoint", TransactionCommand::RollBack)
        };
        savepoint.control(operation, command).await?;
        savepoint.pending = false;
        return result;
    }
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
    Joined(super::transaction::TransactionLease),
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

    pub(super) async fn begin_postgres_test_statement(&mut self) -> DatabaseResult<bool> {
        if !matches!(self, Self::Scoped { .. })
            || !matches!(
                &**self,
                PhysicalConnection::Postgres(..) | PhysicalConnection::NativePostgres(_)
            )
        {
            return Ok(false);
        }
        self.begin_nested();
        self.control("begin PostgreSQL test statement", TransactionCommand::Begin)
            .await?;
        Ok(true)
    }

    pub(super) async fn finish_postgres_test_statement<T>(
        &mut self,
        savepoint: bool,
        result: DatabaseResult<T>,
    ) -> DatabaseResult<T> {
        if !savepoint {
            return result;
        }
        let command = if result.is_ok() {
            TransactionCommand::Commit
        } else {
            TransactionCommand::RollBack
        };
        let stale_plan = match &result {
            Err(error @ DatabaseError::Driver { .. }) => matches!(
                error.as_server_error().and_then(|e| e.code.as_deref()),
                Some("0A000" | "26000")
            ),
            Err(DatabaseError::Postgres { source, .. }) => {
                super::postgres_native::invalid_cached_plan(source)
            }
            _ => false,
        };
        let recovered = async {
            self.control("finish PostgreSQL test statement", command)
                .await?;
            if stale_plan {
                self.clear_postgres_statements().await?;
            }
            Ok(())
        }
        .await;
        if recovered.is_ok() {
            self.end_nested();
        }
        // 即使恢复失败，调用方仍应看到最初的数据库错误。
        result.and_then(|value| recovered.map(|()| value))
    }

    pub(super) fn validate(&self, sql: &str, prepared: bool) -> DatabaseResult<()> {
        if let Self::Joined(lease) = self {
            return lease.validate(sql, prepared);
        }
        if let Self::Scoped { physical, .. } = self {
            let mut words = sql.split_ascii_whitespace();
            let verb = words.next().unwrap_or_default();
            let data_statement = [
                "SELECT", "INSERT", "UPDATE", "DELETE", "REPLACE", "WITH", "SHOW", "EXPLAIN",
            ]
            .iter()
            .any(|allowed| verb.eq_ignore_ascii_case(allowed));
            let sqlite = matches!(
                physical.as_ref(),
                Some(PhysicalConnection::Sqlite(_) | PhysicalConnection::NativeSqlite(_))
            );
            let sqlite_schema = sqlite
                && ["CREATE", "ALTER", "DROP"]
                    .iter()
                    .any(|allowed| verb.eq_ignore_ascii_case(allowed));
            let postgres_alter_table = matches!(
                physical.as_ref(),
                Some(
                    PhysicalConnection::Postgres(_, false) | PhysicalConnection::NativePostgres(_)
                )
            ) && verb.eq_ignore_ascii_case("ALTER")
                && words
                    .next()
                    .is_some_and(|word| word.eq_ignore_ascii_case("TABLE"));
            // SQLite 的预备执行器也可能处理多条语句。测试事务禁止拼接语句。
            if !prepared
                || !(data_statement || sqlite_schema || postgres_alter_table)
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
            Self::Joined(lease) => lease,
        }
    }
}

impl DerefMut for QueryPhysical {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Pooled(physical) => physical,
            Self::Scoped { physical, .. } => physical.as_mut().expect("checked-out test session"),
            Self::Joined(lease) => lease,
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
