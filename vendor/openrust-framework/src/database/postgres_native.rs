use std::{
    borrow::Cow,
    error::Error,
    fmt, io,
    sync::{Arc, Mutex, Once, Weak},
    time::Duration,
};

use bigdecimal::{BigDecimal, num_bigint::BigInt};
use bytes::{Buf as _, BytesMut};
use futures_util::{TryStreamExt as _, stream::BoxStream};
use indexmap::{Equivalent, IndexMap};
use tokio::{
    sync::{OwnedSemaphorePermit, RwLock, Semaphore},
    task::JoinHandle,
};
use tokio_postgres::{
    Client, Config, NoTls, Row as NativeRow, RowStream, Statement,
    types::{Format, FromSql, IsNull, Kind, ToSql, Type, to_sql_checked},
};

use super::{
    DatabaseError, DatabaseResult, Row, Value,
    connection::{StatementResult, TransactionCommand},
    connection_pools::{CHECKOUT_PING_TIMEOUT, PoolLifetime, PoolTime},
    native::host_port_endpoint,
    test_postgres::PostgresTestOwner,
    typed_query::template::DriverRow,
};

mod tls;
pub(super) use tls::Tls;

#[derive(Clone)]
pub(crate) struct ConnectOptions {
    config: Config,
    tls: Tls,
}

impl ConnectOptions {
    pub(super) async fn create_database(
        mut self,
        sql: &str,
        timeout: Duration,
    ) -> DatabaseResult<()> {
        self.config.dbname("postgres");
        tokio::time::timeout(timeout, async {
            let (client, _task) = self.connect(()).await.map_err(|source| {
                self.connect_error("connect to PostgreSQL maintenance database", source)
            })?;
            client
                .batch_execute(sql)
                .await
                .map_err(|source| error("create database", source))
        })
        .await
        .map_err(|_| DatabaseError::pool_timeout("create database"))?
    }

    pub(super) fn new(config: Config, tls: Tls) -> Self {
        Self { config, tls }
    }

    fn connect_error(
        &self,
        operation: &'static str,
        source: tokio_postgres::Error,
    ) -> DatabaseError {
        if source
            .source()
            .and_then(|source| source.downcast_ref::<io::Error>())
            .is_some_and(|source| source.kind() == io::ErrorKind::ConnectionRefused)
        {
            let port = self.config.get_ports().first().copied().unwrap_or(5432);
            let endpoint = match self.config.get_hosts() {
                [tokio_postgres::config::Host::Tcp(host)] => host_port_endpoint(host, port),
                #[cfg(unix)]
                [tokio_postgres::config::Host::Unix(directory)] => directory
                    .join(format!(".s.PGSQL.{port}"))
                    .display()
                    .to_string(),
                _ => return error(operation, source),
            };
            return DatabaseError::ConnectionRefused {
                operation,
                endpoint,
                source: Box::new(source),
                query: None,
            };
        }
        error(operation, source)
    }

    pub(super) async fn connect(
        &self,
        session_guard: impl Clone + Send + 'static,
    ) -> Result<(Client, JoinHandle<Result<(), tokio_postgres::Error>>), tokio_postgres::Error>
    {
        match &self.tls {
            Tls::Disabled => connect_with(&self.config, NoTls, session_guard).await,
            Tls::Enabled(tls) => connect_with(&self.config, tls.clone(), session_guard).await,
            Tls::Allow(tls) => {
                let mut plain = self.config.clone();
                plain.ssl_mode(tokio_postgres::config::SslMode::Disable);
                match connect_with(&plain, NoTls, session_guard.clone()).await {
                    Err(error) if error.code() == Some(&tokio_postgres::error::SqlState::INVALID_AUTHORIZATION_SPECIFICATION) => {
                        connect_with(&self.config, tls.clone(), session_guard).await
                    }
                    result => result,
                }
            }
        }
    }
}

#[derive(Clone)]
pub(super) struct Pool(Arc<PoolState>);

struct PoolState {
    options: ConnectOptions,
    permits: Arc<Semaphore>,
    idle: Mutex<Vec<IdleSession>>,
    timeout: Duration,
    lifetime: PoolLifetime,
    init_sql: Arc<[String]>,
    cache_capacity: usize,
    test_owner: Option<Weak<PostgresTestOwner>>,
    sessions: Arc<RwLock<()>>,
    reaper: Once,
}

struct Session {
    client: Client,
    task: JoinHandle<Result<(), tokio_postgres::Error>>,
    created_at: PoolTime,
    statements: IndexMap<(Box<str>, Vec<u32>), Statement>,
}

#[derive(Hash)]
struct StatementLookup<'a>(&'a str, &'a [u32]);

impl Equivalent<(Box<str>, Vec<u32>)> for StatementLookup<'_> {
    fn equivalent(&self, stored: &(Box<str>, Vec<u32>)) -> bool {
        self.0 == stored.0.as_ref() && self.1 == stored.1.as_slice()
    }
}

struct IdleSession {
    session: Session,
    idle_since: PoolTime,
}

impl IdleSession {
    fn is_expired(&self, now: PoolTime, lifetime: PoolLifetime) -> bool {
        lifetime.expired(now, self.idle_since, self.session.created_at)
    }

    async fn check(self, lifetime: PoolLifetime) -> Option<Session> {
        let now = PoolTime::now();
        if self.session.client.is_closed() || self.is_expired(now, lifetime) {
            return None;
        }
        // 即使刚归还连接，网络也可能已中断。探测受单次和整个获取期限共同约束。
        if !tokio::time::timeout(
            CHECKOUT_PING_TIMEOUT,
            self.session.client.check_connection(),
        )
        .await
        .is_ok_and(|result| result.is_ok())
        {
            return None;
        }
        Some(self.session)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Pool {
    pub(super) fn new(
        options: ConnectOptions,
        max: u32,
        timeout: Duration,
        lifetime: PoolLifetime,
        init_sql: Arc<[String]>,
        cache_capacity: usize,
    ) -> Self {
        Self(Arc::new(PoolState {
            options,
            permits: Arc::new(Semaphore::new(max as usize)),
            idle: Mutex::default(),
            timeout,
            lifetime,
            init_sql,
            cache_capacity,
            test_owner: None,
            sessions: Arc::default(),
            reaper: Once::new(),
        }))
    }

    pub(super) fn with_test_owner(mut self, owner: &Arc<PostgresTestOwner>) -> Self {
        Arc::get_mut(&mut self.0)
            .expect("测试库连接池尚未共享")
            .test_owner = Some(Arc::downgrade(owner));
        self
    }

    pub(super) fn drained(&self) -> bool {
        self.0.sessions.try_write().is_ok()
    }

    pub(super) fn retire(&self) {
        self.0.permits.close();
        self.0
            .idle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    pub(super) async fn wait_closed(&self) {
        let _sessions = self.0.sessions.write().await;
    }

    pub(super) async fn create_database(&self, sql: &str) -> DatabaseResult<()> {
        self.0
            .options
            .clone()
            .create_database(sql, self.0.timeout)
            .await
    }

    pub(super) async fn acquire(&self) -> DatabaseResult<Lease> {
        self.0.reaper.call_once(|| {
            if let Some(limit) = [self.0.lifetime.idle_timeout, self.0.lifetime.max_lifetime]
                .into_iter()
                .flatten()
                .min()
            {
                let interval =
                    (limit / 2).clamp(Duration::from_millis(500), Duration::from_secs(30));
                tokio::spawn(reap_idle(Arc::downgrade(&self.0), interval));
            }
        });
        tokio::time::timeout(self.0.timeout, async {
            let permit = self
                .0
                .permits
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| DatabaseError::pool_closed())?;
            let session = loop {
                let idle = self
                    .0
                    .idle
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .pop();
                let Some(idle) = idle else {
                    break self.0.connect().await?;
                };
                if let Some(session) = idle.check(self.0.lifetime).await {
                    break session;
                }
            };
            if self.0.permits.is_closed() {
                return Err(DatabaseError::pool_closed());
            }
            Ok(Lease {
                session: Some(session),
                pool: self.clone(),
                _permit: permit,
                dirty: false,
                retire: false,
                depth: 0,
            })
        })
        .await
        .map_err(|_| DatabaseError::pool_timeout("connect"))?
    }
}

async fn reap_idle(pool: Weak<PoolState>, interval: Duration) {
    loop {
        tokio::time::sleep(interval).await;
        let Some(pool) = pool.upgrade() else { break };
        if pool.permits.is_closed() {
            break;
        }
        let now = PoolTime::now();
        pool.idle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|entry| {
                !entry.session.client.is_closed() && !entry.is_expired(now, pool.lifetime)
            });
    }
}

impl PoolState {
    async fn connect(&self) -> DatabaseResult<Session> {
        let session_guard = self.sessions.clone().read_owned().await;
        if self.permits.is_closed() {
            return Err(DatabaseError::pool_closed());
        }
        let (client, task) = self
            .options
            .connect(Arc::new(session_guard))
            .await
            .map_err(|source| self.options.connect_error("connect", source))?;
        let session = Session {
            client,
            task,
            created_at: PoolTime::now(),
            statements: IndexMap::new(),
        };
        if let Some(owner) = &self.test_owner {
            let owner = owner.upgrade().ok_or_else(DatabaseError::pool_closed)?;
            owner.verify_native(&session.client).await?;
        }
        for sql in &*self.init_sql {
            session
                .client
                .batch_execute(sql)
                .await
                .map_err(|source| error("connect", source))?;
        }
        Ok(session)
    }
}

async fn connect_with<T>(
    config: &Config,
    tls: T,
    session_guard: impl Send + 'static,
) -> Result<(Client, JoinHandle<Result<(), tokio_postgres::Error>>), tokio_postgres::Error>
where
    T: tokio_postgres::tls::MakeTlsConnect<tokio_postgres::Socket> + Send + 'static,
    T::Stream: Send + 'static,
    T::TlsConnect: Send,
    <T::TlsConnect as tokio_postgres::tls::TlsConnect<tokio_postgres::Socket>>::Future: Send,
{
    let (client, connection) = config.connect(tls).await?;
    let task = tokio::spawn(async move {
        let result = connection.await;
        drop(session_guard);
        result
    });
    Ok((client, task))
}

pub(super) struct Lease {
    session: Option<Session>,
    pool: Pool,
    _permit: OwnedSemaphorePermit,
    pub(super) dirty: bool,
    pub(super) retire: bool,
    pub(super) depth: u32,
}

impl Drop for Lease {
    fn drop(&mut self) {
        if self.dirty || self.retire || self.depth != 0 {
            return;
        }
        let mut idle = self
            .pool
            .0
            .idle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !self.pool.0.permits.is_closed()
            && let Some(session) = self
                .session
                .take()
                .filter(|session| !session.client.is_closed())
        {
            let now = PoolTime::now();
            let entry = IdleSession {
                session,
                idle_since: now,
            };
            if !entry.is_expired(now, self.pool.0.lifetime) {
                idle.push(entry);
            }
        }
    }
}

impl Lease {
    pub(super) fn clear_statements(&mut self) -> DatabaseResult<()> {
        self.start()?.statements.clear();
        self.dirty = false;
        Ok(())
    }

    fn start(&mut self) -> DatabaseResult<&mut Session> {
        if self.dirty {
            return Err(DatabaseError::TransactionInterrupted);
        }
        self.dirty = true;
        Ok(self.session.as_mut().expect("连接租约持有会话"))
    }

    fn finish<T>(
        &mut self,
        operation: &'static str,
        result: Result<T, tokio_postgres::Error>,
    ) -> DatabaseResult<T> {
        self.dirty = result
            .as_ref()
            .err()
            .is_some_and(|source| source.as_db_error().is_none());
        result.map_err(|source| error(operation, source))
    }

    pub(super) async fn raw(&mut self, sql: &str) -> DatabaseResult<bool> {
        let result = self.start()?.client.batch_execute(sql).await;
        self.finish("execute", result).map(|()| true)
    }

    pub(super) async fn control(
        &mut self,
        command: TransactionCommand,
    ) -> DatabaseResult<Option<String>> {
        let sql = match (command, self.depth) {
            (TransactionCommand::BeginImmediate, _) => {
                return Err(DatabaseError::UnsupportedOperation(
                    "PostgreSQL immediate transaction",
                ));
            }
            (TransactionCommand::Begin, 0) => "BEGIN".into(),
            (TransactionCommand::Begin, depth) => format!("SAVEPOINT framework_savepoint_{depth}"),
            (TransactionCommand::Commit, 0) | (TransactionCommand::RollBack, 0) => return Ok(None),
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
            TransactionCommand::Begin => self.depth += 1,
            _ => self.depth -= 1,
        }
        Ok(Some(sql))
    }

    // 扩展类型的 OID 随数据库与搜索路径变化，不能在连接池之间复用。
    async fn resolve_vectors(
        &mut self,
        parameters: &mut [(Parameter<'_>, Type)],
    ) -> DatabaseResult<()> {
        let unresolved = |ty: &Type| ty.oid() == 0 && ty.name() == "vector";
        if !parameters.iter().any(|(_, ty)| unresolved(ty)) {
            return Ok(());
        }
        let result = self
            .start()?
            .client
            .describe_unnamed("SELECT NULL::vector", &[])
            .await;
        let columns = self.finish("describe vector", result)?;
        let vector = columns
            .first()
            .ok_or(DatabaseError::InvalidQuery("无法解析 PostgreSQL 向量类型"))?
            .type_();
        for (_, ty) in parameters {
            if unresolved(ty) {
                *ty = vector.clone();
            }
        }
        Ok(())
    }

    pub(super) async fn fetch_all<'a>(
        &mut self,
        sql: &'a str,
        values: impl Iterator<Item = &'a Value>,
        types: &[Option<Type>],
    ) -> DatabaseResult<Vec<Row>> {
        let rows = self
            .start_rows("select", sql, encode(values, types))
            .await?;
        let result = rows.try_collect::<Vec<_>>().await;
        let result = self.finish("select", result)?;
        Ok(result.into_iter().map(row).collect())
    }

    pub(super) async fn cursor_command<'a>(
        &mut self,
        sql: &str,
        values: impl Iterator<Item = &'a Value>,
        types: &[Option<Type>],
    ) -> DatabaseResult<Vec<Row>> {
        let mut parameters = encode(values, types);
        self.resolve_vectors(parameters.as_mut_slice()).await?;
        let client = &self.start()?.client;
        let result = async {
            client
                .query_typed_raw(sql, parameters)
                .await?
                .try_collect::<Vec<_>>()
                .await
        }
        .await;
        Ok(self
            .finish("cursor", result)?
            .into_iter()
            .map(row)
            .collect())
    }

    pub(super) async fn column_names<'a>(
        &mut self,
        sql: &'a str,
        values: impl Iterator<Item = &'a Value>,
        types: &[Option<Type>],
    ) -> DatabaseResult<Vec<String>> {
        let mut parameters = encode(values, types);
        self.resolve_vectors(parameters.as_mut_slice()).await?;
        let types: Vec<_> = parameters.map(|(_, ty)| ty).collect();
        let result = self.start()?.client.describe_unnamed(sql, &types).await;
        Ok(self
            .finish("describe", result)?
            .iter()
            .map(|column| column.name().to_owned())
            .collect())
    }

    pub(super) async fn fetch_optional<'a>(
        &mut self,
        sql: &'a str,
        values: impl Iterator<Item = &'a Value>,
        types: &[Option<Type>],
    ) -> DatabaseResult<Option<Row>> {
        Ok(self.fetch_all(sql, values, types).await?.into_iter().next())
    }

    pub(super) async fn statement<'a>(
        &mut self,
        sql: &'a str,
        values: impl Iterator<Item = &'a Value>,
        types: &[Option<Type>],
    ) -> DatabaseResult<StatementResult> {
        let rows = self
            .start_rows("execute", sql, encode(values, types))
            .await?;
        let mut rows = std::pin::pin!(rows);
        let result = async {
            while rows.try_next().await?.is_some() {}
            Ok(rows.rows_affected().unwrap_or_default())
        }
        .await;
        Ok(StatementResult {
            affected: self.finish("execute", result)?,
            insert_id: Value::Null,
        })
    }

    pub(super) fn cursor<'a>(
        &'a mut self,
        sql: &'a str,
        values: impl Iterator<Item = &'a Value> + Send + 'a,
        types: &'a [Option<Type>],
    ) -> BoxStream<'a, DatabaseResult<Row>> {
        Box::pin(async_stream::try_stream! {
            let rows = self.start_rows("cursor", sql, encode(values, types)).await?;
            let mut rows = std::pin::pin!(rows);
            loop {
                match rows.try_next().await {
                    Ok(Some(next)) => {
                        // 事务内在行边界释放游标时，驱动会排空剩余响应；等待下一行时仍需中断保护。
                        if self.depth > 0 {
                            self.dirty = false;
                        }
                        yield row(next);
                        self.dirty = true;
                    }
                    result => {
                        self.finish("cursor", result)?;
                        break;
                    }
                }
            }
        })
    }

    async fn start_rows(
        &mut self,
        operation: &'static str,
        sql: &str,
        mut parameters: std::vec::IntoIter<(Parameter<'_>, Type)>,
    ) -> DatabaseResult<RowStream> {
        self.resolve_vectors(parameters.as_mut_slice()).await?;
        let capacity = self.pool.0.cache_capacity;
        let allow_retry = self.depth == 0;
        let session = self.start()?;
        let result = if capacity == 0 {
            session.client.query_typed_raw(sql, parameters).await
        } else {
            session
                .query_cached(sql, parameters.as_slice(), capacity, allow_retry)
                .await
        };
        match result {
            Ok(rows) => Ok(rows),
            Err(error) => self.finish(operation, Err(error)),
        }
    }
}

impl Session {
    async fn query_cached(
        &mut self,
        sql: &str,
        parameters: &[(Parameter<'_>, Type)],
        capacity: usize,
        allow_retry: bool,
    ) -> Result<RowStream, tokio_postgres::Error> {
        // 常见参数数量直接使用栈空间，命中时复用缓存中的 SQL 和类型键。
        let mut inline_oids = [0; 16];
        let parameter_oids = parameters.iter().map(|(_, ty)| ty.oid());
        let oids = if let Some(inline) = inline_oids.get_mut(..parameters.len()) {
            for (slot, oid) in inline.iter_mut().zip(parameter_oids) {
                *slot = oid;
            }
            Cow::Borrowed(&*inline)
        } else {
            Cow::Owned(parameter_oids.collect())
        };
        let cached = self
            .statements
            .shift_remove_entry(&StatementLookup(sql, &oids));
        let hit = cached.is_some();
        let (key, statement) = match cached {
            Some(entry) => entry,
            None => (
                (sql.into(), oids.into_owned()),
                self.prepare(sql, parameters).await?,
            ),
        };
        let result = self
            .client
            .query_raw(
                &statement,
                parameters
                    .iter()
                    .map(|(value, _)| value as &(dyn ToSql + Sync)),
            )
            .await;
        let (statement, result) = match result {
            Err(error) if hit && invalid_cached_plan(&error) => {
                drop(statement);
                if !allow_retry {
                    return Err(error);
                }
                let statement = self.prepare(sql, parameters).await?;
                let result = self
                    .client
                    .query_raw(
                        &statement,
                        parameters
                            .iter()
                            .map(|(value, _)| value as &(dyn ToSql + Sync)),
                    )
                    .await;
                (statement, result)
            }
            result => (statement, result),
        };
        if result
            .as_ref()
            .err()
            .is_none_or(|error| !invalid_cached_plan(error))
        {
            self.statements.insert(key, statement);
            if self.statements.len() > capacity {
                self.statements.shift_remove_index(0);
            }
        }
        result
    }

    async fn prepare(
        &self,
        sql: &str,
        parameters: &[(Parameter<'_>, Type)],
    ) -> Result<Statement, tokio_postgres::Error> {
        let types: Vec<_> = parameters.iter().map(|(_, ty)| ty.clone()).collect();
        self.client.prepare_typed(sql, &types).await
    }
}

pub(super) fn invalid_cached_plan(error: &tokio_postgres::Error) -> bool {
    error.as_db_error().is_some_and(|error| {
        matches!(
            (error.code().code(), error.routine()),
            ("0A000", Some("RevalidateCachedQuery")) | ("26000", Some("FetchPreparedStatement"))
        )
    })
}

fn error(operation: &'static str, source: tokio_postgres::Error) -> DatabaseError {
    DatabaseError::Postgres {
        server: super::ServerError::from_postgres(&source),
        operation,
        source,
        query: None,
    }
}

fn row(row: NativeRow) -> Row {
    Row::from_driver(DriverRow::NativePostgres(row))
}

fn encode<'a>(
    values: impl Iterator<Item = &'a Value>,
    types: &[Option<Type>],
) -> std::vec::IntoIter<(Parameter<'a>, Type)> {
    let inferred = Type::new(String::new(), 0, Kind::Simple, String::new());
    values
        .enumerate()
        .map(|(index, value)| {
            let ty = types
                .get(index)
                .cloned()
                .flatten()
                .unwrap_or_else(|| match value {
                    Value::Bool(_) => Type::BOOL,
                    Value::Bytes(_) => Type::BYTEA,
                    // 动态绑定可以保留超出 BIGINT 的无符号值，由目标列推断 numeric 或文本。
                    // 类型化参数已经在绑定入口校验了范围，并带有显式 OID。
                    Value::Unsigned(n) if *n > i64::MAX as u64 => inferred.clone(),
                    Value::Integer(_) | Value::Unsigned(_) => Type::INT8,
                    Value::Real(_) => Type::FLOAT8,
                    // PostgreSQL 按 SQL 上下文解析文本格式的数值、枚举和域。
                    _ => inferred.clone(),
                });
            (Parameter(value), ty)
        })
        .collect::<Vec<_>>()
        .into_iter()
}

struct Parameter<'a>(&'a Value);

impl fmt::Debug for Parameter<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

impl ToSql for Parameter<'_> {
    fn accepts(_: &Type) -> bool {
        true
    }

    fn encode_format(&self, _: &Type) -> Format {
        match self.0 {
            Value::Bool(_) | Value::Bytes(_) => Format::Binary,
            _ => Format::Text,
        }
    }

    fn to_sql(
        &self,
        ty: &Type,
        output: &mut BytesMut,
    ) -> Result<IsNull, Box<dyn Error + Send + Sync>> {
        let text = match self.0 {
            Value::Null => return Ok(IsNull::Yes),
            Value::Bool(value) => return value.to_sql(ty, output),
            Value::Bytes(value) => return value.to_sql(ty, output),
            Value::Text(value) => {
                output.extend_from_slice(value.as_bytes());
                return Ok(IsNull::No);
            }
            Value::Integer(value) => value.to_string(),
            Value::Unsigned(value) => value.to_string(),
            Value::Real(value) => value.to_string(),
            Value::Json(value) => value.to_string(),
            Value::RawJson(value) => value.0.get().to_owned(),
            Value::InvalidJson(error) => return Err(error.clone().into()),
        };
        output.extend_from_slice(text.as_bytes());
        Ok(IsNull::No)
    }

    to_sql_checked!();
}

pub(super) fn decode(row: &NativeRow, index: usize, raw_json: bool) -> DatabaseResult<Value> {
    fn map<'a, T: FromSql<'a>>(
        row: &'a NativeRow,
        index: usize,
        convert: impl FnOnce(T) -> Value,
    ) -> Result<Value, tokio_postgres::Error> {
        row.try_get::<_, Option<T>>(index)
            .map(|value| value.map_or(Value::Null, convert))
    }
    let ty = row.columns()[index].type_();
    let decoded = match *ty {
        Type::BOOL => map(row, index, Value::Bool),
        Type::INT2 => map(row, index, |value: i16| Value::Integer(value.into())),
        Type::INT4 => map(row, index, |value: i32| Value::Integer(value.into())),
        Type::INT8 => map(row, index, Value::Integer),
        Type::FLOAT4 => map(row, index, |value: f32| Value::Real(value.into())),
        Type::FLOAT8 => map(row, index, Value::Real),
        Type::NUMERIC => map(row, index, |value: Numeric| Value::Text(value.into_text())),
        Type::BYTEA => map(row, index, Value::Bytes),
        Type::TS_VECTOR => map(row, index, |value: TsVector| Value::Bytes(value.0)),
        Type::TEXT_ARRAY | Type::VARCHAR_ARRAY => map(row, index, |items: Vec<Option<String>>| {
            Value::Json(items.into())
        }),
        Type::JSON | Type::JSONB if raw_json => map(
            row,
            index,
            |value: tokio_postgres::types::Json<Box<serde_json::value::RawValue>>| {
                Value::RawJson(super::RawJson(value.0))
            },
        ),
        Type::JSON | Type::JSONB => map(row, index, Value::Json),
        Type::UUID => map(row, index, |value: uuid::Uuid| {
            Value::Text(value.to_string())
        }),
        Type::DATE | Type::TIME | Type::TIMESTAMP | Type::TIMESTAMPTZ => {
            map(row, index, |value: PgTemporal| Value::Text(value.0))
        }
        _ if matches!(ty.kind(), Kind::Enum(_)) => {
            map(row, index, |value: EnumLabel| Value::Text(value.0))
        }
        _ if PgVector::accepts(ty) => map(row, index, |value: PgVector| Value::Text(value.0)),
        _ => map(row, index, Value::Text),
    };
    decoded.map_err(|source| error("decode", source))
}

pub(super) fn decode_text(row: &NativeRow, index: usize) -> DatabaseResult<Value> {
    row.try_get::<_, Option<PostgresText>>(index)
        .map(|value| value.map_or(Value::Null, |value| Value::Text(value.0)))
        .map_err(|source| error("decode", source))
}

// 保留全文检索向量的原始二进制表示，包括词位和权重。
struct TsVector(Vec<u8>);

impl<'a> FromSql<'a> for TsVector {
    fn accepts(ty: &Type) -> bool {
        *ty == Type::TS_VECTOR
    }

    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Send + Sync>> {
        Ok(Self(raw.to_vec()))
    }
}

struct PgTemporal(String);

impl<'a> FromSql<'a> for PgTemporal {
    fn accepts(ty: &Type) -> bool {
        matches!(
            *ty,
            Type::DATE | Type::TIME | Type::TIMESTAMP | Type::TIMESTAMPTZ
        )
    }

    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Send + Sync>> {
        super::value::postgres_temporal(&ty.name().to_ascii_uppercase(), raw).map(Self)
    }
}

struct PostgresText(String);

impl<'a> FromSql<'a> for PostgresText {
    fn accepts(_: &Type) -> bool {
        // 让 Option 在非空值进入类型检查前处理 SQL NULL。
        true
    }

    fn from_sql(mut ty: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Send + Sync>> {
        while let Kind::Domain(base) = ty.kind() {
            ty = base;
        }
        super::value::postgres_text(
            Some(ty.oid()),
            ty.name(),
            matches!(ty.kind(), Kind::Enum(_)),
            true,
            raw,
        )
        .map(Self)
    }
}

struct EnumLabel(String);

impl<'a> FromSql<'a> for EnumLabel {
    fn accepts(ty: &Type) -> bool {
        matches!(ty.kind(), Kind::Enum(_))
    }

    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Send + Sync>> {
        Ok(Self(std::str::from_utf8(raw)?.to_owned()))
    }
}

struct Numeric(BigDecimal);

struct PgVector(String);

impl<'a> FromSql<'a> for PgVector {
    fn accepts(ty: &Type) -> bool {
        ty.name() == "vector"
    }

    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Send + Sync>> {
        super::value::postgres_vector_binary(raw).map(Self)
    }
}

impl Numeric {
    fn into_text(self) -> String {
        crate::numeric::Decimal::from_bigdecimal(self.0).to_string()
    }
}

impl<'a> FromSql<'a> for Numeric {
    fn accepts(ty: &Type) -> bool {
        *ty == Type::NUMERIC || matches!(ty.kind(), Kind::Domain(base) if Self::accepts(base))
    }

    fn from_sql(_: &Type, mut raw: &'a [u8]) -> Result<Self, Box<dyn Error + Send + Sync>> {
        if raw.len() < 8 {
            return Err("PostgreSQL NUMERIC 缺少头部".into());
        }
        let digits = usize::from(raw.get_u16());
        let weight = i64::from(raw.get_i16());
        let sign = raw.get_u16();
        let scale = i64::from(raw.get_u16());
        if raw.len() != digits * 2 || !matches!(sign, 0x0000 | 0x4000) {
            return Err("PostgreSQL NUMERIC 格式不受支持".into());
        }
        let mut coefficient = BigInt::from(0);
        while raw.has_remaining() {
            let digit = raw.get_u16();
            if digit >= 10_000 {
                return Err("PostgreSQL NUMERIC 数字段无效".into());
            }
            coefficient = coefficient * 10_000 + digit;
        }
        if sign == 0x4000 {
            coefficient = -coefficient;
        }
        let stored_scale = 4 * (i64::try_from(digits)? - weight - 1);
        Ok(Self(
            BigDecimal::new(coefficient, stored_scale).with_scale(scale),
        ))
    }
}
