use std::{
    collections::BTreeMap,
    error::Error,
    future::Future,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

use serde_json::{Value, json};

use crate::{
    Application,
    contracts::{container::Container as _, foundation::Application as _},
    database::{
        Connection, DatabaseError, DatabaseFuture, DatabaseManager, DatabaseResult,
        connectors::{TestDatabaseConfiguration, test_database_configuration},
        migrations::{Migrator, RunOptions},
        seeder::{
            __CompiledSeeder, SeedGraph, run_compiled_seeder, run_seed_graph, running_seed_graph,
        },
        test_mysql::MySqlTestDatabase,
        test_owners::{ServerTestOwner, ServerTestOwners},
        test_postgres::PostgresTestDatabase,
        test_transaction,
    },
    support::ProviderResult,
};

pub(crate) struct RefreshDatabase {
    seeder: Option<&'static __CompiledSeeder>,
    baseline: OnceLock<SeedGraph>,
    owned: Mutex<Option<OwnedDatabase>>,
}

enum OwnedDatabase {
    Mysql(Box<MySqlTestDatabase>),
    Postgres(Box<PostgresTestDatabase>),
    Sqlite {
        directory: tempfile::TempDir,
        path: PathBuf,
    },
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
            owned: Mutex::new(None),
        }
    }

    pub(crate) async fn provision(application: &Application) -> ProviderResult {
        let container = application.container();
        if !container.bound::<Self>()
            || container.bound::<ServerTestOwners>()
            || !application.running_unit_tests()?
        {
            return Ok(());
        }
        let config = application.config()?;
        let name = DatabaseManager::configured_default(config.as_ref())?;
        let source = match config.get("database.connections") {
            Some(Value::Object(connections)) => connections.get(&name).cloned(),
            None if name == "sqlite" => Some(json!({"driver": "sqlite"})),
            _ => None,
        };
        let Some(source) = source else {
            return Ok(());
        };
        let Some(configuration) = test_database_configuration(source, application.base_path())?
        else {
            return Ok(());
        };
        let refresh = container.make::<Self>()?;
        let (source, owned, owners) = match configuration {
            TestDatabaseConfiguration::Mysql(mut source, options) => {
                let database = MySqlTestDatabase::create_from_options(*options).await?;
                source.insert("database".into(), database.name().into());
                let owner = ServerTestOwner::Mysql(database.owner.clone());
                let owners = ServerTestOwners(BTreeMap::from([(name.clone(), owner)]));
                (
                    source,
                    OwnedDatabase::Mysql(Box::new(database)),
                    Some(owners),
                )
            }
            TestDatabaseConfiguration::Postgres(mut source, options) => {
                let database = PostgresTestDatabase::create(*options).await?;
                source.insert("database".into(), database.name().into());
                let owner = ServerTestOwner::Postgres(database.owner.clone());
                let owners = ServerTestOwners(BTreeMap::from([(name.clone(), owner)]));
                (
                    source,
                    OwnedDatabase::Postgres(Box::new(database)),
                    Some(owners),
                )
            }
            TestDatabaseConfiguration::Sqlite(mut source) => {
                let directory = tempfile::Builder::new().prefix("test-sqlite-").tempdir()?;
                let path = directory.path().canonicalize()?.join("database.sqlite");
                std::fs::File::options()
                    .write(true)
                    .create_new(true)
                    .open(&path)?;
                let filename = path.to_str().ok_or(DatabaseError::InvalidConfiguration(
                    "database path encoding",
                ))?;
                source.insert("database".into(), filename.into());
                (source, OwnedDatabase::Sqlite { directory, path }, None)
            }
        };
        *refresh.owned.lock().expect("独立测试库锁中毒") = Some(owned);
        config.set("database.connections", json!({(name): source}))?;
        if let Some(owners) = owners {
            container.instance(Arc::new(owners))?;
        }
        Ok(())
    }

    pub(crate) fn owns_sqlite(&self, connection: &Connection) -> bool {
        matches!(self.owned.lock().expect("独立测试库锁中毒").as_ref(),
            Some(OwnedDatabase::Sqlite { path, .. }) if Path::new(connection.get_database_name()) == path)
    }

    pub(crate) async fn release(application: &Application) -> ProviderResult {
        let container = application.container();
        if container.bound::<Self>() {
            let refresh = container.make::<Self>()?;
            let owned = refresh.owned.lock().expect("独立测试库锁中毒").take();
            match owned {
                Some(OwnedDatabase::Mysql(database)) => database.close().await?,
                Some(OwnedDatabase::Postgres(database)) => database.close().await?,
                Some(OwnedDatabase::Sqlite { directory, path }) => {
                    if container.bound::<DatabaseManager>()
                        && let Err(error) = container
                            .make::<DatabaseManager>()?
                            .close_test_sqlite(&path)
                            .await
                    {
                        let directory = directory.keep();
                        return Err(std::io::Error::other(format!(
                            "无法关闭测试库 {}：{error}",
                            directory.display()
                        ))
                        .into());
                    }
                    directory.close()?;
                }
                None => {}
            }
        }
        Ok(())
    }

    pub(crate) fn validate(application: &Application) -> DatabaseResult<bool> {
        let container = application.container();
        if !container.bound::<Self>() {
            if container.bound::<TestSeeders>() {
                return Err(DatabaseError::UnsupportedOperation(
                    "测试播种需要启用 refresh_database",
                ));
            }
            return Ok(false);
        }
        if !application
            .running_unit_tests()
            .map_err(DatabaseError::Unavailable)?
        {
            return Err(DatabaseError::UnsupportedOperation(
                "数据库刷新仅用于测试环境",
            ));
        }
        Ok(true)
    }

    pub(crate) async fn prepare(application: &Application) -> DatabaseResult<()> {
        if !Self::validate(application)? {
            return Ok(());
        }
        let container = application.container();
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
        if connection.is_sqlite() {
            test_transaction::run_sqlite(connection, work).await?
        } else if connection.get_driver_name() == "pgsql" {
            test_transaction::run_postgres(connection, work).await?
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
                "自动刷新需要独立的 SQLite 内存数据库或独立托管的测试库",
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
