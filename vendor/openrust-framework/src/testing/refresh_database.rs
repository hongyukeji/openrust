use std::{
    collections::BTreeMap,
    error::Error,
    future::Future,
    sync::{Arc, Mutex, OnceLock},
};

use serde_json::{Value, json};

use crate::{
    Application,
    contracts::{container::Container as _, foundation::Application as _},
    database::{
        Connection, DatabaseError, DatabaseFuture, DatabaseManager, DatabaseResult,
        connectors::mysql_test_configuration,
        migrations::{Migrator, RunOptions},
        seeder::{
            __CompiledSeeder, SeedGraph, run_compiled_seeder, run_seed_graph, running_seed_graph,
        },
        test_mysql::{MySqlTestDatabase, MySqlTestOwners},
        test_transaction,
    },
    support::ProviderResult,
};

pub(crate) struct RefreshDatabase {
    seeder: Option<&'static __CompiledSeeder>,
    baseline: OnceLock<SeedGraph>,
    owned_mysql: tokio::sync::Mutex<Option<MySqlTestDatabase>>,
}

pub(crate) type TestSeeder = Box<dyn FnOnce() -> DatabaseFuture<'static, ProviderResult> + Send>;

pub(crate) struct TestSeeders(pub(crate) Mutex<Vec<TestSeeder>>);

tokio::task_local! {
    static TEST_SEED_GRAPH: Arc<tokio::sync::Mutex<SeedGraph>>;
}

impl RefreshDatabase {
    pub(crate) fn new(seeder: Option<&'static __CompiledSeeder>) -> Self {
        Self {
            seeder,
            baseline: OnceLock::new(),
            owned_mysql: tokio::sync::Mutex::new(None),
        }
    }

    pub(crate) async fn provision_mysql(application: &Application) -> ProviderResult {
        let container = application.container();
        if !container.bound::<Self>()
            || container.bound::<MySqlTestOwners>()
            || !application.running_unit_tests()?
        {
            return Ok(());
        }
        let config = application.config()?;
        let Some(Value::String(name)) = config.get("database.default") else {
            return Ok(());
        };
        let Some(source) = config
            .get("database.connections")
            .and_then(|connections| connections.get(&name).cloned())
        else {
            return Ok(());
        };
        let Some((mut source, options)) =
            mysql_test_configuration(source, application.base_path())?
        else {
            return Ok(());
        };
        let refresh = container.make::<Self>()?;
        let database = MySqlTestDatabase::create_from_options(options).await?;
        source.insert("database".into(), database.name().into());
        let owners = BTreeMap::from([(name.clone(), database.owner.clone())]);
        *refresh.owned_mysql.lock().await = Some(database);
        config.set("database.connections", json!({(name): source}))?;
        container.instance(Arc::new(MySqlTestOwners(owners)))?;
        Ok(())
    }

    pub(crate) async fn close_mysql(application: &Application) -> ProviderResult {
        let container = application.container();
        if container.bound::<Self>() {
            let refresh = container.make::<Self>()?;
            let database = refresh.owned_mysql.lock().await.take();
            if let Some(database) = database {
                database.close().await?;
            }
        }
        Ok(())
    }

    pub(crate) async fn prepare(application: &Application) -> DatabaseResult<()> {
        let container = application.container();
        if !container.bound::<Self>() {
            if container.bound::<TestSeeders>() {
                return Err(DatabaseError::UnsupportedOperation(
                    "测试播种需要启用 refresh_database",
                ));
            }
            return Ok(());
        }
        if !application
            .running_unit_tests()
            .map_err(DatabaseError::Unavailable)?
        {
            return Err(DatabaseError::UnsupportedOperation(
                "数据库刷新仅用于测试环境",
            ));
        }
        let connection = Self::connection(application)?;
        let migrator = container
            .make::<Migrator>()
            .map_err(DatabaseError::Unavailable)?;
        migrator.run(None, &[], RunOptions::default()).await?;
        let refresh = container
            .make::<Self>()
            .map_err(DatabaseError::Unavailable)?;
        if let Some(seeder) = refresh.seeder {
            let seeded = run_compiled_seeder(connection, seeder).await?;
            let _ = refresh.baseline.set(seeded);
        }
        Ok(())
    }

    pub(crate) async fn run<T>(
        application: &Application,
        test: impl Future<Output = T>,
    ) -> Result<T, Box<dyn Error + Send + Sync>> {
        if !application.container().bound::<Self>() {
            return Ok(test.await);
        }
        let connection = Self::connection(application)?;
        let work = Self::in_transaction(application, test);
        if test_transaction::is_private_sqlite(&connection) {
            test_transaction::run_private_sqlite(connection, work).await?
        } else {
            test_transaction::run(vec![connection], work).await?
        }
    }

    pub(crate) async fn in_transaction<T>(
        application: &Application,
        test: impl Future<Output = T>,
    ) -> Result<T, Box<dyn Error + Send + Sync>> {
        let container = application.container();
        if !container.bound::<Self>() {
            return Ok(test.await);
        }
        let seeders = if container.bound::<TestSeeders>() {
            std::mem::take(
                &mut *container
                    .make::<TestSeeders>()?
                    .0
                    .lock()
                    .expect("测试播种锁中毒"),
            )
        } else {
            Vec::new()
        };
        let baseline = container
            .make::<Self>()?
            .baseline
            .get()
            .cloned()
            .unwrap_or_default();
        TEST_SEED_GRAPH
            .scope(Arc::new(tokio::sync::Mutex::new(baseline)), async {
                for seeder in seeders {
                    application.seed(seeder).await?;
                }
                Ok(test.await)
            })
            .await
    }

    fn connection(application: &Application) -> DatabaseResult<Connection> {
        let manager = application
            .container()
            .make::<DatabaseManager>()
            .map_err(DatabaseError::Unavailable)?;
        let connection = manager.connection(None)?;
        if !manager.can_refresh_test_database(&connection)? {
            return Err(DatabaseError::UnsupportedOperation(
                "自动刷新需要独立的 SQLite 内存数据库或托管 MySQL 数据库",
            ));
        }
        Ok(connection)
    }
}

impl Application {
    /// 在当前应用测试事务中运行一个播种函数。
    ///
    /// 调用方需要通过启用了 `refresh_database` 的应用测试入口运行。
    pub async fn seed<S, F>(&self, seeder: S) -> ProviderResult
    where
        S: FnOnce() -> F,
        F: Future<Output = ProviderResult>,
    {
        if !self.container().bound::<RefreshDatabase>() {
            return Err(
                DatabaseError::UnsupportedOperation("测试播种需要启用 refresh_database").into(),
            );
        }
        let connection = RefreshDatabase::connection(self)?;
        if !test_transaction::active(&connection) {
            return Err(DatabaseError::UnsupportedOperation("测试播种需要有效的测试事务").into());
        }
        self.scope(Box::pin(async {
            if running_seed_graph() {
                return test_transaction::limit_seeder(connection, seeder).await;
            }
            let history = TEST_SEED_GRAPH.try_with(Arc::clone).ok();
            let mut completed = match history {
                Some(history) => Some(history.lock_owned().await),
                None => None,
            };
            // 将事务和回调 future 放在堆上，避免 Debug 测试线程栈随嵌套调用膨胀。
            let seeded = Box::pin(test_transaction::run_seeder_transaction(
                connection,
                run_seed_graph(completed.as_deref().cloned().unwrap_or_default(), async {
                    seeder().await
                }),
            ))
            .await?;
            if let Some(completed) = completed.as_mut() {
                **completed = seeded;
            }
            Ok(())
        }))
        .await
    }
}
