use std::{collections::BTreeMap, net::SocketAddr, sync::Arc, time::Duration};

use openrust::{
    config::Repository,
    database::{Connection, DatabaseError, DatabaseManager, DatabaseResult, sqlx},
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
            "statement_cache_capacity":statement_cache_capacity
        }}}),
    )]));
    let connection = DatabaseManager::new(Arc::new(config), directory.path()).connection(None)?;
    let identify = |db: &Connection| db.query(backend_id).scalar::<i64>();
    let first = identify(&connection).await?.unwrap();
    assert_eq!(identify(&connection).await?, Some(first));
    if statement_cache_capacity > 0 {
        if connection.get_driver_name() == "pgsql" {
            let pool = connection.typed::<sqlx::Postgres>()?.native_pool().await?;
            await_idle(|| pool.num_idle()).await;
        } else {
            let pool = connection.typed::<sqlx::MySql>()?.native_pool().await?;
            await_idle(|| pool.num_idle()).await;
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
        assert!(matches!(
            result,
            Err(DatabaseError::Driver {
                source: sqlx::Error::PoolTimedOut,
                ..
            })
        ));
        assert!(started.elapsed() < Duration::from_secs(4));
        let recovered = tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                match identify(&connection).await {
                    Err(DatabaseError::Driver {
                        source: sqlx::Error::PoolTimedOut,
                        ..
                    }) => continue,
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
