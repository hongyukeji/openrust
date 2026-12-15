use std::{collections::BTreeMap, net::SocketAddr, sync::Arc, time::Duration};

use openrust::{
    config::{
        Repository,
        database::{ConnectionConfig, SqliteOptions},
    },
    database::{AssertSqlSafe, Connection, DatabaseError, DatabaseManager, DatabaseResult},
};
use serde_json::json;
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Notify,
    task::{JoinHandle, JoinSet},
};

struct FaultProxy {
    address: SocketAddr,
    stall_first: Arc<Notify>,
    task: JoinHandle<()>,
}

impl FaultProxy {
    async fn new(backend: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let stall_first = Arc::new(Notify::new());
        let stall = Arc::clone(&stall_first);
        let task = tokio::spawn(async move {
            let mut clients = JoinSet::new();
            let mut first = true;
            loop {
                tokio::select! {
                    _ = clients.join_next(), if !clients.is_empty() => {},
                    accepted = listener.accept() => {
                        let (mut client, _) = accepted.unwrap();
                        let backend = backend.clone();
                        let stall = std::mem::take(&mut first).then(|| Arc::clone(&stall));
                        clients.spawn(async move {
                            let mut server = TcpStream::connect(&backend).await.unwrap();
                            if let Some(stall) = stall {
                                tokio::select! {
                                    _ = tokio::io::copy_bidirectional(&mut client, &mut server) => {},
                                    _ = stall.notified() => {
                                        // 持有两端的套接字，模拟网络不再传输但也没有断开。
                                        std::future::pending::<()>().await;
                                        drop((client, server));
                                    }
                                }
                            } else {
                                let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
                            }
                        });
                    }
                }
            }
        });
        Self {
            address,
            stall_first,
            task,
        }
    }
}

impl Drop for FaultProxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn exercise(
    upstream: &str,
    backend_id: &'static str,
    statement_cache_capacity: u32,
    acquire_timeout: u64,
    idle_time: Duration,
) -> DatabaseResult<()> {
    let mut url = url::Url::parse(upstream).unwrap();
    let host = url.host_str().unwrap();
    let port = url.port_or_known_default().unwrap_or(5432);
    let proxy = FaultProxy::new(format!("{host}:{port}")).await;
    url.set_host(Some("127.0.0.1")).unwrap();
    url.set_port(Some(proxy.address.port())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let config = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"main","connections":{"main":{
            "url":url.as_str(),"max_connections":1,"acquire_timeout":acquire_timeout,
            "statement_cache_capacity":statement_cache_capacity,
            "native_driver":statement_cache_capacity == 0
        }}}),
    )]));
    let connection = DatabaseManager::new(Arc::new(config), directory.path()).connection(None)?;
    let identify = |db: &Connection| db.query(backend_id).scalar::<i64>();
    let first = identify(&connection).await?.unwrap();
    assert_eq!(identify(&connection).await?, Some(first));
    if statement_cache_capacity > 0 {
        if connection.get_driver_name() == "pgsql" {
            connection
                .typed::<sqlx::Postgres>()?
                .acquire()
                .await?
                .return_to_pool()
                .await;
        } else {
            connection
                .typed::<sqlx::MySql>()?
                .acquire()
                .await?
                .return_to_pool()
                .await;
        }
    }
    proxy.stall_first.notify_one();
    tokio::time::sleep(idle_time).await;
    let started = std::time::Instant::now();
    let result = tokio::time::timeout(
        Duration::from_secs(acquire_timeout + 2),
        identify(&connection),
    )
    .await
    .expect("连接获取未在规定时间内完成");
    if acquire_timeout < 5 {
        assert!(result.is_err_and(|error| is_pool_timeout(&error)));
        assert!(started.elapsed() < Duration::from_secs(4));
        let recovered = tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                match identify(&connection).await {
                    Err(error) if is_pool_timeout(&error) => continue,
                    result => break result,
                }
            }
        })
        .await
        .expect("获取超时后连接池未恢复")?;
        assert!(recovered.is_some_and(|backend| backend != first));
    } else {
        let recovered = result.unwrap_or_else(|error| {
            panic!(
                "连接池未在获取期限内换用健康连接（{}，{:?}）: {error:?}, source={:?}",
                connection.get_driver_name(),
                started.elapsed(),
                std::error::Error::source(&error)
            );
        });
        assert!(recovered.is_some_and(|backend| backend != first));
        assert!(started.elapsed() < Duration::from_secs(acquire_timeout));
    }
    Ok(())
}

async fn await_idle(count: impl Fn() -> usize) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while count() == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("查询完成后连接未归还连接池");
}

#[tokio::test]
async fn postgres_pool_discards_stalled_idle_connections() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let query = "select pg_backend_pid()";
    tokio::try_join!(
        exercise(&url, query, 100, 9, Duration::from_millis(50)),
        exercise(&url, query, 100, 2, Duration::from_millis(50)),
        exercise(&url, query, 0, 9, Duration::from_secs(61)),
    )?;
    Ok(())
}

#[tokio::test]
async fn mysql_pool_discards_stalled_idle_connections() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    let query = "select connection_id()";
    tokio::try_join!(
        exercise(&url, query, 100, 9, Duration::from_millis(50)),
        exercise(&url, query, 100, 2, Duration::from_millis(50)),
    )?;
    Ok(())
}

fn lifetime_connection(
    options: serde_json::Value,
    directory: &std::path::Path,
) -> DatabaseResult<Connection> {
    let config = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"main","connections":{"main":options}}),
    )]));
    DatabaseManager::new(Arc::new(config), directory).connection(None)
}

#[tokio::test]
async fn postgres_pool_reaps_idle_and_expired_connections() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    let observer = lifetime_connection(json!({"url":url}), directory.path())?;
    for native_driver in [false, true] {
        let mut idle_url = url::Url::parse(&url).unwrap();
        idle_url.query_pairs_mut().append_pair("idle_timeout", "1");
        let idle = lifetime_connection(
            json!({"url":idle_url.as_str(), "native_driver":native_driver, "max_connections":1, "max_lifetime":null}),
            directory.path(),
        )?;
        let lifetime = lifetime_connection(
            json!({"url":url, "native_driver":native_driver, "max_connections":1, "idle_timeout":null, "max_lifetime":1}),
            directory.path(),
        )?;
        let idle_pid = idle
            .query("select pg_backend_pid()")
            .scalar::<i32>()
            .await?
            .unwrap();
        let mut lease = lifetime.begin_transaction().await?;
        let active_pid = lease
            .query("select pg_backend_pid()")
            .scalar::<i32>()
            .await?
            .unwrap();
        tokio::time::sleep(Duration::from_millis(1300)).await;
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                if observer
                    .query("select count(*) from pg_stat_activity where pid = $1")
                    .bind(idle_pid)
                    .scalar::<i64>()
                    .await?
                    == Some(0)
                {
                    return Ok::<(), DatabaseError>(());
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("服务器仍持有已过期的空闲连接")?;
        assert_eq!(
            lease
                .query("select pg_backend_pid()")
                .scalar::<i32>()
                .await?,
            Some(active_pid)
        );
        lease.roll_back(None).await?;
        assert_ne!(
            lifetime
                .query("select pg_backend_pid()")
                .scalar::<i32>()
                .await?,
            Some(active_pid)
        );
        assert_ne!(
            idle.query("select pg_backend_pid()")
                .scalar::<i32>()
                .await?,
            Some(idle_pid)
        );
    }
    Ok(())
}

#[tokio::test]
async fn mysql_pool_replaces_expired_connections() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    for native_driver in [false, true] {
        mysql_pool_lifetime(&url, directory.path(), native_driver).await?;
    }
    Ok(())
}

async fn mysql_pool_lifetime(
    url: &str,
    directory: &std::path::Path,
    native_driver: bool,
) -> DatabaseResult<()> {
    let idle = lifetime_connection(
        json!({"url":url, "max_connections":1, "idle_timeout":1, "max_lifetime":null,"native_driver":native_driver}),
        directory,
    )?;
    let mut lifetime_url = url::Url::parse(url).unwrap();
    lifetime_url
        .query_pairs_mut()
        .append_pair("max_lifetime", "1");
    let lifetime = lifetime_connection(
        json!({"url":lifetime_url.as_str(), "max_connections":1, "idle_timeout":null,"native_driver":native_driver}),
        directory,
    )?;
    let idle_id = idle
        .query("select connection_id()")
        .scalar::<i64>()
        .await?
        .unwrap();
    if !native_driver {
        idle.typed::<sqlx::MySql>()?
            .acquire()
            .await?
            .return_to_pool()
            .await;
    }
    let observer = lifetime_connection(json!({"url":url}), directory)?;
    let mut lease = lifetime.begin_transaction().await?;
    let active_id = lease
        .query("select connection_id()")
        .scalar::<i64>()
        .await?
        .unwrap();
    tokio::time::sleep(Duration::from_millis(1600)).await;
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let sessions = observer
                .query("select count(*) from information_schema.processlist where id = ?")
                .bind(idle_id)
                .scalar::<i64>()
                .await?;
            if sessions == Some(0) {
                return Ok::<(), DatabaseError>(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("MySQL 服务端仍持有已过期的空闲连接")?;
    assert_eq!(
        lease
            .query("select connection_id()")
            .scalar::<i64>()
            .await?,
        Some(active_id)
    );
    lease.roll_back(None).await?;
    assert_ne!(
        lifetime
            .query("select connection_id()")
            .scalar::<i64>()
            .await?,
        Some(active_id)
    );
    assert_ne!(
        idle.query("select connection_id()").scalar::<i64>().await?,
        Some(idle_id)
    );
    Ok(())
}

#[tokio::test]
async fn sqlite_sqlx_checkout_discards_expired_sessions_before_the_reaper() -> DatabaseResult<()> {
    let limit = Duration::from_millis(300);
    for try_first in [false, true] {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .max_lifetime(None)
            .idle_timeout(Some(limit))
            .test_before_acquire(false)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        let mut idle = pool.acquire().await.unwrap();
        sqlx::query("create temp table expired_session (id integer)")
            .execute(&mut *idle)
            .await
            .unwrap();
        drop(idle);
        await_idle(|| pool.num_idle()).await;

        // 暂停当前线程上的定时回收任务，直接检查取用连接时的到期处理。
        std::thread::sleep(limit + Duration::from_millis(50));
        if try_first {
            assert!(pool.try_acquire().is_none());
        }
        let mut replacement = pool.acquire().await.unwrap();
        let tables = sqlx::query_scalar::<_, i64>(
            "select count(*) from sqlite_temp_master where name = 'expired_session'",
        )
        .fetch_one(&mut *replacement)
        .await
        .unwrap();
        assert_eq!(tables, 0);
        drop(replacement);
        pool.close().await;
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_memory_pool_keeps_its_data_past_configured_lifetime() -> DatabaseResult<()> {
    let directory = tempfile::tempdir().unwrap();
    let connection = lifetime_connection(
        json!(format!(
            "sqlite::memory:?idle_timeout=1&max_lifetime=1&native_driver={}",
            sqlite_native_driver()
        )),
        directory.path(),
    )?;
    connection
        .query("create table items (id integer not null)")
        .statement()
        .await?;
    connection
        .query("insert into items values (1)")
        .statement()
        .await?;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(
        connection
            .query("select id from items")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    Ok(())
}

#[tokio::test]
async fn sqlite_memory_pool_reuses_session_after_abandoned_work() -> DatabaseResult<()> {
    let directory = tempfile::tempdir().unwrap();
    let connection = lifetime_connection(
        json!({
            "driver": "sqlite",
            "database": ":memory:",
            "acquire_timeout": 2,
            "native_driver": sqlite_native_driver()
        }),
        directory.path(),
    )?;
    connection
        .unprepared("create table items (id integer); insert into items values (1)")
        .await?;
    let mut rows = connection.cursor(
        "with recursive sequence(n) as (values (1) union all select n + 1 from sequence where n < 10000) select n from sequence",
        &[],
    );
    assert!(
        futures_util::TryStreamExt::try_next(&mut rows)
            .await?
            .is_some()
    );
    drop(rows);
    assert_eq!(
        connection
            .query("select id from items")
            .scalar::<i64>()
            .await?,
        Some(1)
    );

    let mut transaction = connection.begin_transaction().await?;
    transaction
        .query("insert into items values (2)")
        .statement()
        .await?;
    drop(transaction);
    assert_eq!(
        connection
            .query("select count(*) from items")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    Ok(())
}

#[tokio::test]
async fn sqlite_file_pool_reopens_after_max_lifetime() -> DatabaseResult<()> {
    let directory = tempfile::tempdir().unwrap();
    let connection = lifetime_connection(
        json!(format!(
            "sqlite:pool.sqlite?mode=rwc&max_lifetime=1&native_driver={}",
            sqlite_native_driver()
        )),
        directory.path(),
    )?;
    let mut transaction = connection.begin_transaction().await?;
    transaction
        .query("create table items (id integer not null)")
        .statement()
        .await?;
    transaction
        .query("insert into items values (1)")
        .statement()
        .await?;
    transaction
        .query("create temp table session_items (id integer)")
        .statement()
        .await?;
    tokio::time::sleep(Duration::from_millis(1300)).await;
    transaction.commit().await?;
    assert_eq!(
        connection
            .query("select id from items")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    assert_eq!(
        connection
            .query("select count(*) from sqlite_temp_master where name = 'session_items'")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    Ok(())
}

async fn observe_initialization_timeout(
    connection: &Connection,
    wait_for_session: impl Future<Output = DatabaseResult<()>>,
) -> DatabaseResult<()> {
    let started = std::time::Instant::now();
    let (result, observed) = tokio::join!(
        connection.query("select 1").scalar::<i64>(),
        tokio::time::timeout(Duration::from_millis(1500), wait_for_session),
    );
    assert!(
        observed.is_ok(),
        "服务器未进入初始化语句，查询结果 {result:?}"
    );
    observed.unwrap()?;
    assert!(result.is_err_and(|error| is_pool_timeout(&error)));
    assert!(started.elapsed() < Duration::from_secs(4));
    Ok(())
}

#[tokio::test]
async fn postgres_session_initialization_shares_the_acquire_deadline() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    let observer = lifetime_connection(json!({"url":url}), root.path())?;
    observer.query("select 1").scalar::<i64>().await?;
    for cache in [100, 0] {
        let marker = format!("pool_init_{}_{cache}", std::process::id());
        let sql = format!("select pg_sleep(8) /* {marker} */");
        let mut blocked = serde_json::Value::try_from(
            ConnectionConfig::new(&url)
                .acquire_timeout(Duration::from_millis(1750))
                .initialize(AssertSqlSafe(sql.clone())),
        )
        .unwrap();
        blocked["statement_cache_capacity"] = cache.into();
        let blocked = lifetime_connection(blocked, root.path())?;
        observe_initialization_timeout(&blocked, async {
            loop {
                if observer.query("select count(*) from pg_stat_activity where pid <> pg_backend_pid() and state = 'active' and query like $1")
                    .bind(format!("%{marker}%")).scalar::<i64>().await? == Some(1) {
                    return Ok(());
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        }).await?;
        let mut initialized = serde_json::Value::try_from(
            ConnectionConfig::new(&url)
                .initialize("set application_name = 'init_probe'")
                .initialize("set application_name = 'init_probe_ready'"),
        )
        .unwrap();
        initialized["statement_cache_capacity"] = cache.into();
        let initialized = lifetime_connection(initialized, root.path())?;
        assert_eq!(
            initialized
                .query("show application_name")
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("init_probe_ready")
        );
    }
    Ok(())
}

#[tokio::test]
async fn mysql_session_initialization_shares_the_acquire_deadline() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    let observer = lifetime_connection(json!({"url":url}), root.path())?;
    observer.query("select 1").scalar::<i64>().await?;
    let blocked = lifetime_connection(
        serde_json::Value::try_from(
            ConnectionConfig::new(&url)
                .acquire_timeout(Duration::from_millis(1750))
                .initialize("do sleep(8)"),
        )
        .unwrap(),
        root.path(),
    )?;
    observe_initialization_timeout(&blocked, async {
        loop {
            for row in observer.query("show full processlist").select().await? {
                if row.try_get::<Option<String>>("Info")?.as_deref() == Some("do sleep(8)") {
                    return Ok(());
                }
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await?;
    let initialized = lifetime_connection(
        serde_json::Value::try_from(
            ConnectionConfig::new(&url)
                .initialize("set @probe_counter = 8")
                .initialize("set @probe_counter = @probe_counter + 1"),
        )
        .unwrap(),
        root.path(),
    )?;
    assert_eq!(
        initialized
            .query("select cast(@probe_counter as signed)")
            .scalar::<i64>()
            .await?,
        Some(9)
    );
    Ok(())
}

#[tokio::test]
async fn sqlite_initialization_runs_in_configuration_order() -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let mut config = ConnectionConfig::sqlite(
        SqliteOptions::new()
            .filename("pool.sqlite")
            .create_if_missing(true),
    )
    .max_connections(1)
    .acquire_timeout(Duration::from_millis(175))
    .idle_timeout(Duration::from_millis(250))
    .max_lifetime(Duration::from_millis(350))
    .initialize("create temp table init_probe (id integer)")
    .initialize("insert into init_probe values (9)");
    assert!(!format!("{config:?}").contains("init_probe"));
    config.idle_timeout = None;
    let mut configured = serde_json::Value::try_from(config).unwrap();
    assert!(configured["idle_timeout"].is_null());
    configured["native_driver"] = sqlite_native_driver().into();
    let initialized = lifetime_connection(configured, root.path())?;
    assert_eq!(
        initialized
            .query("select id from init_probe")
            .scalar::<i64>()
            .await?,
        Some(9)
    );
    let mut first = initialized.begin_transaction().await?;
    first
        .query("update init_probe set id = 12")
        .statement()
        .await?;
    assert!(
        initialized
            .query("select id from init_probe")
            .scalar::<i64>()
            .await
            .is_err_and(|error| is_pool_timeout(&error))
    );
    tokio::time::sleep(Duration::from_millis(425)).await;
    first.commit().await?;
    assert_eq!(
        initialized
            .query("select id from init_probe")
            .scalar::<i64>()
            .await?,
        Some(9)
    );
    for invalid in [json!("select 1"), json!([null]), json!(["\0"])] {
        assert!(matches!(
            lifetime_connection(
                json!({"driver":"sqlite","database":":memory:","init_sql":invalid}),
                root.path()
            ),
            Err(DatabaseError::InvalidConfiguration("init_sql"))
        ));
    }
    Ok(())
}

fn is_pool_timeout(error: &DatabaseError) -> bool {
    matches!(
        error.original(),
        DatabaseError::Pool {
            reason: openrust::database::PoolError::TimedOut,
            ..
        }
    )
}

fn sqlite_native_driver() -> bool {
    std::env::var("DB_SQLITE_NATIVE_DRIVER").as_deref() == Ok("true")
}
