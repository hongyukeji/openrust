use std::{
    sync::{
        Arc, Mutex, Once, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use futures_util::stream::BoxStream;
use rusqlite::{
    Connection as NativeConnection, InterruptHandle, OpenFlags, Statement,
    fallible_iterator::FallibleIterator,
    params_from_iter,
    types::{Value as Parameter, ValueRef},
};
use tokio::sync::{OwnedRwLockReadGuard, OwnedSemaphorePermit, RwLock, Semaphore, mpsc, oneshot};

use super::{
    DatabaseError, DatabaseResult, Row, Value,
    connection::{StatementResult, TransactionCommand},
    connection_pools::PoolLifetime,
};

pub(super) struct Options {
    pub filename: String,
    pub flags: i32,
    pub busy_timeout: Duration,
    pub cache_capacity: usize,
    pub pragmas: Vec<String>,
    pub init_sql: Arc<[String]>,
}

#[derive(Clone)]
pub(super) struct Pool(Arc<PoolState>);

struct PoolState {
    options: Arc<Options>,
    timeout: Duration,
    lifetime: PoolLifetime,
    permits: Arc<Semaphore>,
    idle: Mutex<Vec<Idle>>,
    reaper: Once,
    sessions: Arc<RwLock<()>>,
}

struct Idle {
    since: Instant,
    session: Session,
}

impl Idle {
    fn expired(&self, lifetime: PoolLifetime) -> bool {
        lifetime
            .idle_timeout
            .is_some_and(|limit| self.since.elapsed() >= limit)
            || lifetime
                .max_lifetime
                .is_some_and(|limit| self.session.created.elapsed() >= limit)
    }
}

type Job = Box<dyn FnOnce(&mut NativeConnection, &AtomicBool) + Send>;

struct Session {
    jobs: mpsc::UnboundedSender<Job>,
    interrupt: Arc<InterruptHandle>,
    autocommit: Arc<AtomicBool>,
    created: Instant,
}

impl Session {
    async fn open(
        options: Arc<Options>,
        lifetime: OwnedRwLockReadGuard<()>,
    ) -> DatabaseResult<Self> {
        let (jobs, mut incoming) = mpsc::unbounded_channel::<Job>();
        let (ready, opened) = oneshot::channel();
        let autocommit = Arc::new(AtomicBool::new(true));
        let state = autocommit.clone();
        std::thread::Builder::new()
            .name("sqlite-connection".into())
            .spawn(move || {
                let _lifetime = lifetime;
                let mut connection = match open_connection(&options) {
                    Ok(connection) => connection,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return;
                    }
                };
                state.store(connection.is_autocommit(), Ordering::Release);
                if ready.send(Ok(connection.get_interrupt_handle())).is_err() {
                    return;
                }
                while let Some(job) = incoming.blocking_recv() {
                    job(&mut connection, &state);
                }
            })
            .map_err(|source| DatabaseError::driver("connect")(source.into()))?;
        let interrupt = opened.await.map_err(|_| worker_closed())??;
        Ok(Self {
            jobs,
            interrupt: Arc::new(interrupt),
            autocommit,
            created: Instant::now(),
        })
    }
}

fn open_connection(options: &Options) -> DatabaseResult<NativeConnection> {
    let connection = NativeConnection::open_with_flags(
        &options.filename,
        OpenFlags::from_bits_truncate(options.flags),
    )
    .map_err(sqlite_error("connect"))?;
    connection
        .busy_timeout(options.busy_timeout)
        .map_err(sqlite_error("connect"))?;
    connection.set_prepared_statement_cache_capacity(options.cache_capacity);
    for sql in options.pragmas.iter().chain(options.init_sql.iter()) {
        let started = Instant::now();
        loop {
            match connection.execute_batch(sql) {
                Err(error)
                    if (sql.eq_ignore_ascii_case("PRAGMA journal_mode = wal")
                        || sql.eq_ignore_ascii_case("PRAGMA journal_mode = 'wal'"))
                        && error.sqlite_error_code() == Some(rusqlite::ErrorCode::DatabaseBusy)
                        && started.elapsed() < options.busy_timeout =>
                {
                    std::thread::sleep(
                        Duration::from_millis(5)
                            .min(options.busy_timeout.saturating_sub(started.elapsed())),
                    );
                }
                result => {
                    result.map_err(sqlite_error("connect"))?;
                    break;
                }
            }
        }
    }
    Ok(connection)
}

impl Pool {
    pub(super) fn new(
        options: Options,
        max: u32,
        timeout: Duration,
        lifetime: PoolLifetime,
    ) -> Self {
        Self(Arc::new(PoolState {
            options: Arc::new(options),
            timeout,
            lifetime,
            permits: Arc::new(Semaphore::new(max as usize)),
            idle: Mutex::new(Vec::new()),
            reaper: Once::new(),
            sessions: Arc::new(RwLock::new(())),
        }))
    }

    pub(super) fn retire(&self) {
        self.0.permits.close();
        self.0
            .idle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    pub(super) async fn close(&self) {
        self.retire();
        let _sessions = self.0.sessions.write().await;
    }

    fn recycle(&self, session: Session) {
        let mut idle = self
            .0
            .idle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !self.0.permits.is_closed() && !session.jobs.is_closed() {
            idle.push(Idle {
                since: Instant::now(),
                session,
            });
        }
    }

    pub(super) async fn acquire(&self) -> DatabaseResult<Lease> {
        self.0.reaper.call_once(|| {
            if let Some(limit) = [self.0.lifetime.idle_timeout, self.0.lifetime.max_lifetime]
                .into_iter()
                .flatten()
                .min()
            {
                tokio::spawn(reap(Arc::downgrade(&self.0), limit));
            }
        });
        tokio::time::timeout(self.0.timeout, async {
            let permit = self
                .0
                .permits
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| worker_closed())?;
            let session = loop {
                let idle = self
                    .0
                    .idle
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .pop();
                match idle {
                    Some(idle) if !idle.expired(self.0.lifetime) => break idle.session,
                    Some(_) => continue,
                    None => {
                        let lifetime = self.0.sessions.clone().read_owned().await;
                        if self.0.permits.is_closed() {
                            return Err(worker_closed());
                        }
                        break Session::open(self.0.options.clone(), lifetime).await?;
                    }
                }
            };
            if self.0.permits.is_closed() {
                return Err(worker_closed());
            }
            Ok(Lease {
                session: Some(session),
                pool: self.clone(),
                permit: Some(permit),
                depth: 0,
                dirty: false,
                retire: false,
            })
        })
        .await
        .map_err(|_| DatabaseError::driver("connect")(sqlx::Error::PoolTimedOut))?
    }
}

async fn reap(pool: Weak<PoolState>, interval: Duration) {
    loop {
        tokio::time::sleep(interval).await;
        let Some(pool) = pool.upgrade() else { break };
        if pool.permits.is_closed() {
            break;
        }
        pool.idle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|idle| !idle.expired(pool.lifetime));
    }
}

pub(super) struct Lease {
    session: Option<Session>,
    pool: Pool,
    permit: Option<OwnedSemaphorePermit>,
    pub(super) depth: usize,
    pub(super) dirty: bool,
    pub(super) retire: bool,
}

impl Drop for Lease {
    fn drop(&mut self) {
        let Some(session) = self.session.take() else {
            return;
        };
        if self.dirty {
            session.interrupt.interrupt();
        }
        if self.retire || self.pool.0.permits.is_closed() {
            return;
        }
        if !self.dirty && self.depth == 0 && session.autocommit.load(Ordering::Acquire) {
            self.pool.recycle(session);
            return;
        }

        // 排在已取消的操作之后清理事务，归还会话后再释放连接槽。
        let permit = self.permit.take();
        let pool = self.pool.clone();
        let jobs = session.jobs.clone();
        let _ = jobs.send(Box::new(move |connection, state| {
            if !connection.is_autocommit() && connection.execute_batch("ROLLBACK").is_err() {
                return;
            }
            state.store(true, Ordering::Release);
            pool.recycle(session);
            drop(permit);
        }));
    }
}

impl Lease {
    fn begin_call(&mut self) -> DatabaseResult<&Session> {
        if self.dirty {
            return Err(DatabaseError::TransactionInterrupted);
        }
        self.dirty = true;
        Ok(self.session.as_ref().expect("连接租约持有会话"))
    }

    async fn call<T: Send + 'static>(
        &mut self,
        run: impl FnOnce(&mut NativeConnection) -> DatabaseResult<T> + Send + 'static,
    ) -> DatabaseResult<T> {
        let (reply, result) = oneshot::channel();
        self.begin_call()?
            .jobs
            .send(Box::new(move |connection, state| {
                if !reply.is_closed() {
                    let result = run(connection);
                    state.store(connection.is_autocommit(), Ordering::Release);
                    let _ = reply.send(result);
                }
            }))
            .map_err(|_| worker_closed())?;
        let result = result.await.map_err(|_| worker_closed())?;
        self.dirty = false;
        result
    }

    pub(super) async fn raw(&mut self, sql: &str) -> DatabaseResult<bool> {
        let sql = sql.to_owned();
        self.call(move |connection| {
            connection
                .execute_batch(&sql)
                .map_err(sqlite_error("execute"))?;
            Ok(true)
        })
        .await
    }

    pub(super) async fn control(&mut self, command: TransactionCommand) -> DatabaseResult<()> {
        let sql = match (command, self.depth) {
            (TransactionCommand::Begin, 0) => "BEGIN".into(),
            (TransactionCommand::BeginImmediate, 0) => "BEGIN IMMEDIATE".into(),
            (TransactionCommand::Begin | TransactionCommand::BeginImmediate, depth) => {
                format!("SAVEPOINT framework_savepoint_{depth}")
            }
            (TransactionCommand::Commit | TransactionCommand::RollBack, 0) => return Ok(()),
            (TransactionCommand::Commit, 1) => "COMMIT".into(),
            (TransactionCommand::RollBack, 1) => "ROLLBACK".into(),
            (TransactionCommand::Commit, depth) => {
                format!("RELEASE SAVEPOINT framework_savepoint_{}", depth - 1)
            }
            (TransactionCommand::RollBack, depth) => format!(
                "ROLLBACK TO SAVEPOINT framework_savepoint_{}; RELEASE SAVEPOINT framework_savepoint_{}",
                depth - 1,
                depth - 1
            ),
        };
        self.raw(&sql).await?;
        match command {
            TransactionCommand::Begin | TransactionCommand::BeginImmediate => self.depth += 1,
            _ => self.depth -= 1,
        }
        Ok(())
    }

    pub(super) async fn fetch_all<'a>(
        &mut self,
        sql: &str,
        values: impl Iterator<Item = &'a Value>,
    ) -> DatabaseResult<Vec<Row>> {
        let sql = sql.to_owned();
        let params = encode(values)?;
        self.call(move |connection| {
            let mut statement = prepare(connection, &sql, &params)?;
            let columns = columns(&statement);
            let mut rows = statement
                .query(params_from_iter(&params))
                .map_err(sqlite_error("select"))?;
            let mut result = Vec::new();
            while let Some(row) = rows.next().map_err(sqlite_error("select"))? {
                result.push(decode_row(row, &columns)?);
            }
            Ok(result)
        })
        .await
    }

    pub(super) async fn fetch_optional<'a>(
        &mut self,
        sql: &str,
        values: impl Iterator<Item = &'a Value>,
    ) -> DatabaseResult<Option<Row>> {
        let sql = sql.to_owned();
        let params = encode(values)?;
        self.call(move |connection| {
            let mut statement = prepare(connection, &sql, &params)?;
            let columns = columns(&statement);
            let mut rows = statement
                .query(params_from_iter(&params))
                .map_err(sqlite_error("select"))?;
            rows.next()
                .map_err(sqlite_error("select"))?
                .map(|row| decode_row(row, &columns))
                .transpose()
        })
        .await
    }

    pub(super) async fn execute<'a>(
        &mut self,
        sql: &str,
        values: impl Iterator<Item = &'a Value>,
    ) -> DatabaseResult<StatementResult> {
        let sql = sql.to_owned();
        let params = encode(values)?;
        self.call(move |connection| {
            let before = connection.total_changes();
            let mut statement = prepare(connection, &sql, &params)?;
            let mut rows = statement
                .query(params_from_iter(&params))
                .map_err(sqlite_error("execute"))?;
            while rows.next().map_err(sqlite_error("execute"))?.is_some() {}
            Ok(StatementResult {
                affected: if before == connection.total_changes() {
                    0
                } else {
                    connection.changes()
                },
                insert_id: connection.last_insert_rowid().into(),
            })
        })
        .await
    }

    pub(super) async fn column_names(&mut self, sql: &str) -> DatabaseResult<Vec<String>> {
        let sql = sql.to_owned();
        self.call(move |connection| {
            let statement = connection
                .prepare_cached(&sql)
                .map_err(sqlite_error("prepare"))?;
            Ok(statement
                .column_names()
                .into_iter()
                .map(str::to_owned)
                .collect())
        })
        .await
    }

    pub(super) async fn result_sets<'a>(
        &mut self,
        sql: &str,
        values: impl Iterator<Item = &'a Value>,
    ) -> DatabaseResult<Vec<(StatementResult, Vec<Row>)>> {
        let sql = sql.to_owned();
        let params = encode(values)?;
        self.call(move |connection| {
            let mut batch = rusqlite::Batch::new(connection, &sql);
            let mut sets = Vec::new();
            let mut offset = 0;
            while let Some(mut statement) = batch.next().map_err(sqlite_error("prepare"))? {
                for index in 1..=statement.parameter_count() {
                    let position = match statement.parameter_name(index) {
                        Some(name) => name
                            .strip_prefix(['?', '$'])
                            .and_then(|name| name.parse::<usize>().ok())
                            .and_then(|number| number.checked_sub(1))
                            .ok_or(DatabaseError::InvalidQuery(
                                "SQLite 批量参数须使用位置占位符",
                            ))?,
                        None => {
                            let position = offset;
                            offset += 1;
                            position
                        }
                    };
                    if let Some(value) = params.get(position) {
                        statement
                            .raw_bind_parameter(index, value)
                            .map_err(sqlite_error("bind"))?;
                    }
                }
                let before = connection.total_changes();
                let columns = columns(&statement);
                let mut cursor = statement.raw_query();
                let mut rows = Vec::new();
                while let Some(row) = cursor.next().map_err(sqlite_error("select result sets"))? {
                    rows.push(decode_row(row, &columns)?);
                }
                let affected = if before == connection.total_changes() {
                    0
                } else {
                    connection.changes()
                };
                sets.push((
                    StatementResult {
                        affected,
                        insert_id: connection.last_insert_rowid().into(),
                    },
                    rows,
                ));
            }
            Ok(sets)
        })
        .await
    }

    pub(super) fn cursor<'a>(
        &'a mut self,
        sql: &'a str,
        values: impl Iterator<Item = &'a Value> + Send + 'a,
        resumable: bool,
    ) -> BoxStream<'a, DatabaseResult<Row>> {
        Box::pin(async_stream::try_stream! {
            let sql = sql.to_owned();
            let params = encode(values)?;
            let (out, mut input) = mpsc::channel::<DatabaseResult<Row>>(16);
            let session = self.begin_call()?;
            let mut interrupt = CursorInterrupt(Some(session.interrupt.clone()));
            session.jobs.send(Box::new(move |connection, state| {
                let result: DatabaseResult<()> = (|| {
                    let mut statement = prepare(connection, &sql, &params)?;
                    let columns = columns(&statement);
                    let mut rows = statement.query(params_from_iter(&params)).map_err(sqlite_error("cursor"))?;
                    while !out.is_closed() {
                        let Some(row) = rows.next().map_err(sqlite_error("cursor"))? else { break };
                        if out.blocking_send(Ok(decode_row(row, &columns)?)).is_err() {
                            break;
                        }
                    }
                    Ok(())
                })();
                state.store(connection.is_autocommit(), Ordering::Release);
                if let Err(error) = result {
                    let _ = out.blocking_send(Err(error));
                }
            })).map_err(|_| worker_closed())?;
            while let Some(row) = input.recv().await {
                if resumable {
                    self.dirty = false;
                }
                match row {
                    Ok(row) => yield row,
                    Err(error) => {
                        interrupt.0 = None;
                        self.dirty = false;
                        Err(error)?;
                    }
                }
            }
            interrupt.0 = None;
            self.dirty = false;
        })
    }
}

struct CursorInterrupt(Option<Arc<InterruptHandle>>);

impl Drop for CursorInterrupt {
    fn drop(&mut self) {
        if let Some(handle) = &self.0 {
            handle.interrupt();
        }
    }
}

fn prepare<'a>(
    connection: &'a NativeConnection,
    sql: &str,
    values: &[Parameter],
) -> DatabaseResult<rusqlite::CachedStatement<'a>> {
    let statement = connection
        .prepare_cached(sql)
        .map_err(sqlite_error("prepare"))?;
    let expected = statement.parameter_count();
    if expected != values.len() {
        return Err(DatabaseError::InvalidBindings {
            expected,
            actual: values.len(),
        });
    }
    Ok(statement)
}

fn columns(statement: &Statement<'_>) -> Vec<(String, bool)> {
    statement
        .columns()
        .into_iter()
        .map(|column| {
            (
                column.name().to_owned(),
                column.decl_type().is_some_and(|kind| {
                    kind.eq_ignore_ascii_case("boolean") || kind.eq_ignore_ascii_case("bool")
                }),
            )
        })
        .collect()
}

fn encode<'a>(values: impl Iterator<Item = &'a Value>) -> DatabaseResult<Vec<Parameter>> {
    values
        .map(|value| {
            Ok(match value {
                Value::Null => Parameter::Null,
                Value::Bool(value) => Parameter::Integer(i64::from(*value)),
                Value::Integer(value) => Parameter::Integer(*value),
                Value::Unsigned(value) => {
                    Parameter::Integer(i64::try_from(*value).map_err(|_| {
                        DatabaseError::InvalidConfiguration("SQLite integer parameter")
                    })?)
                }
                Value::Real(value) => Parameter::Real(*value),
                Value::Text(value) => Parameter::Text(value.clone()),
                Value::Bytes(value) => Parameter::Blob(value.clone()),
                Value::Json(value) => Parameter::Text(value.to_string()),
                Value::RawJson(value) => Parameter::Text(value.0.get().to_owned()),
            })
        })
        .collect()
}

fn decode_row(row: &rusqlite::Row<'_>, columns: &[(String, bool)]) -> DatabaseResult<Row> {
    columns
        .iter()
        .enumerate()
        .map(|(index, (name, boolean))| {
            let value = match row.get_ref(index).map_err(sqlite_error("decode"))? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(value) if *boolean => Value::Bool(value != 0),
                ValueRef::Integer(value) => Value::Integer(value),
                ValueRef::Real(value) => Value::Real(value),
                ValueRef::Text(value) => match std::str::from_utf8(value) {
                    Ok(value) => Value::Text(value.to_owned()),
                    Err(_) => Value::Bytes(value.to_owned()),
                },
                ValueRef::Blob(value) => Value::Bytes(value.to_owned()),
            };
            Ok((name.clone(), value))
        })
        .collect::<DatabaseResult<Vec<_>>>()
        .map(Row::from_sqlite_columns)
}

fn sqlite_error(operation: &'static str) -> impl FnOnce(rusqlite::Error) -> DatabaseError {
    move |source| DatabaseError::Sqlite { operation, source }
}

fn worker_closed() -> DatabaseError {
    DatabaseError::driver("connect")(sqlx::Error::PoolClosed)
}
