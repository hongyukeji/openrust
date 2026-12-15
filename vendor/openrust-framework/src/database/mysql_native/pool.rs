use std::{
    sync::{Arc, Mutex, Once, Weak},
    time::Duration,
};

use mysql_async::{Conn, Opts, prelude::Queryable as _};
use tokio::sync::{OwnedRwLockReadGuard, OwnedSemaphorePermit, RwLock, Semaphore};

use super::{connect, error};
use crate::database::{
    DatabaseError, DatabaseResult,
    connection::TransactionCommand,
    connection_pools::{CHECKOUT_PING_TIMEOUT, PoolLifetime, PoolTime},
    test_mysql::MySqlTestOwner,
};

#[derive(Clone)]
pub(in crate::database) struct Pool(Arc<PoolState>);

struct PoolState {
    options: Opts,
    selected: Arc<sqlx::mysql::MySqlConnectOptions>,
    permits: Arc<Semaphore>,
    idle: Mutex<Vec<Idle>>,
    timeout: Duration,
    lifetime: PoolLifetime,
    reaper: Once,
    test_owner: Option<Weak<MySqlTestOwner>>,
    leases: Arc<RwLock<()>>,
}

struct Session {
    connection: Conn,
    created_at: PoolTime,
}

struct Idle {
    session: Session,
    idle_since: PoolTime,
}

impl Idle {
    fn expired(&self, now: PoolTime, lifetime: PoolLifetime) -> bool {
        lifetime.expired(now, self.idle_since, self.session.created_at)
    }
}

impl Pool {
    pub(in crate::database) fn new(
        options: Opts,
        selected: sqlx::mysql::MySqlConnectOptions,
        max_connections: u32,
        timeout: Duration,
        lifetime: PoolLifetime,
    ) -> Self {
        Self(Arc::new(PoolState {
            options,
            selected: Arc::new(selected),
            permits: Arc::new(Semaphore::new(max_connections as usize)),
            idle: Mutex::default(),
            timeout,
            lifetime,
            reaper: Once::new(),
            test_owner: None,
            leases: Arc::default(),
        }))
    }

    pub(in crate::database) fn with_test_owner(mut self, owner: &Arc<MySqlTestOwner>) -> Self {
        Arc::get_mut(&mut self.0)
            .expect("测试库连接池尚未共享")
            .test_owner = Some(Arc::downgrade(owner));
        self
    }

    pub(in crate::database) fn connect_options(&self) -> Arc<sqlx::mysql::MySqlConnectOptions> {
        self.0.selected.clone()
    }

    pub(in crate::database) fn timeout(&self) -> Duration {
        self.0.timeout
    }

    pub(in crate::database) fn drained(&self) -> bool {
        self.0.leases.try_write().is_ok()
    }

    pub(in crate::database) fn retire(&self) {
        self.0.permits.close();
        self.0
            .idle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    pub(in crate::database) async fn wait_closed(&self) {
        let _leases = self.0.leases.write().await;
    }

    pub(in crate::database) async fn acquire(&self) -> DatabaseResult<Lease> {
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
            let lease_guard = self.0.leases.clone().read_owned().await;
            let owner = self.0.test_owner.as_ref().and_then(Weak::upgrade);
            if self.0.permits.is_closed()
                || (self.0.test_owner.is_some()
                    && !owner.as_ref().is_some_and(|owner| owner.active()))
            {
                return Err(DatabaseError::pool_closed());
            }
            let session = loop {
                let idle = self
                    .0
                    .idle
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .pop();
                let Some(mut idle) = idle else {
                    let mut connection = connect(
                        self.0.options.clone(),
                        self.0.selected.get_ssl_mode(),
                    )
                    .await
                    .map_err(|source| {
                        if matches!(&source, mysql_async::Error::Io(mysql_async::IoError::Io(io))
                                    if io.kind() == std::io::ErrorKind::ConnectionRefused)
                        {
                            let selected = &self.0.selected;
                            let endpoint = match selected.get_socket() {
                                Some(path) => path.display().to_string(),
                                None => crate::database::native::host_port_endpoint(
                                    selected.get_host(),
                                    selected.get_port(),
                                ),
                            };
                            DatabaseError::ConnectionRefused {
                                operation: "connect",
                                endpoint,
                                source: Box::new(source),
                                query: None,
                            }
                        } else {
                            error("connect")(source)
                        }
                    })?;
                    if let Some(owner) = &owner {
                        owner.verify_native(&mut connection).await?;
                    }
                    break Session {
                        connection,
                        created_at: PoolTime::now(),
                    };
                };
                if !idle.expired(PoolTime::now(), self.0.lifetime)
                    && tokio::time::timeout(CHECKOUT_PING_TIMEOUT, idle.session.connection.ping())
                        .await
                        .is_ok_and(|result| result.is_ok())
                {
                    break idle.session;
                }
            };
            if self.0.permits.is_closed() {
                return Err(DatabaseError::pool_closed());
            }
            Ok(Lease {
                session: Some(session),
                pool: self.clone(),
                _permit: permit,
                _lease_guard: lease_guard,
                dirty: false,
                retire: false,
                depth: 0,
                mariadb: false,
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
            .retain(|idle| !idle.expired(now, pool.lifetime));
    }
}

pub(in crate::database) struct Lease {
    session: Option<Session>,
    pool: Pool,
    _permit: OwnedSemaphorePermit,
    _lease_guard: OwnedRwLockReadGuard<()>,
    pub(in crate::database) dirty: bool,
    pub(in crate::database) retire: bool,
    pub(in crate::database) depth: usize,
    pub(in crate::database) mariadb: bool,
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
            && let Some(session) = self.session.take()
        {
            idle.push(Idle {
                session,
                idle_since: PoolTime::now(),
            });
        }
    }
}

impl Lease {
    pub(super) fn start(&mut self) -> DatabaseResult<&mut Conn> {
        self.start_with_state().map(|(connection, _)| connection)
    }

    pub(super) fn start_with_state(&mut self) -> DatabaseResult<(&mut Conn, &mut bool)> {
        if self.dirty {
            return Err(DatabaseError::TransactionInterrupted);
        }
        self.dirty = true;
        let connection = &mut self.session.as_mut().expect("连接租约持有会话").connection;
        Ok((connection, &mut self.dirty))
    }

    pub(super) fn finish<T>(
        &mut self,
        operation: &'static str,
        result: mysql_async::Result<T>,
    ) -> DatabaseResult<T> {
        self.dirty = result.as_ref().err().is_some_and(|source| {
            source.is_fatal()
                || matches!(source, mysql_async::Error::Server(error)
                    if matches!(error.code, 1053 | 1927 | 2006 | 2013)
                        || (self.depth != 0 && crate::database::transaction::mysql_aborts_transaction(error.code, self.mariadb)))
        });
        result.map_err(error(operation))
    }

    pub(in crate::database) async fn raw(&mut self, sql: &str) -> DatabaseResult<bool> {
        let result = self.start()?.query_drop(sql).await;
        self.finish("execute", result).map(|()| true)
    }

    pub(in crate::database) async fn control(
        &mut self,
        command: TransactionCommand,
    ) -> DatabaseResult<Option<String>> {
        let mut rollback = None;
        let sql = match (command, self.depth) {
            (TransactionCommand::Begin, 0) => "START TRANSACTION".into(),
            (TransactionCommand::Begin, depth) => format!("SAVEPOINT framework_savepoint_{depth}"),
            (TransactionCommand::Commit | TransactionCommand::RollBack, 0) => return Ok(None),
            (TransactionCommand::Commit, 1) => "COMMIT".into(),
            (TransactionCommand::RollBack, 1) => "ROLLBACK".into(),
            (TransactionCommand::Commit, depth) => {
                format!("RELEASE SAVEPOINT framework_savepoint_{}", depth - 1)
            }
            (TransactionCommand::RollBack, depth) => {
                let name = format!("framework_savepoint_{}", depth - 1);
                let statement = format!("ROLLBACK TO SAVEPOINT {name}");
                self.raw(&statement).await?;
                rollback = Some(statement);
                format!("RELEASE SAVEPOINT {name}")
            }
            (TransactionCommand::BeginImmediate, _) => {
                return Err(DatabaseError::UnsupportedOperation(
                    "MySQL immediate transaction",
                ));
            }
        };
        self.raw(&sql).await?;
        if matches!(command, TransactionCommand::Begin) {
            self.depth += 1;
        } else {
            self.depth -= 1;
        }
        Ok(Some(match rollback {
            Some(first) => format!("{first}; {sql}"),
            None => sql,
        }))
    }
}
