use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use openrust::{
    Application,
    config::{ConfigError, Env, Environment, Value},
    contracts::{container::Container as _, foundation::Application as _, http::Kernel as _},
    database::{
        Connection, DatabaseError, DatabaseFuture, DatabaseManager, DatabaseResult,
        eloquent::{
            Attributes, Model, ModelMetadata, ModelState,
            concerns::{ModelEvent, ModelEventListener, ModelEventResponse},
            factories::Factory,
        },
        migrations::{Migration, MigrationContext, MigrationEntry},
    },
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    http::Json,
    routing::Router,
    support::facades::{App, Db, Facade as _},
    testing::{__with_application, MakesHttpRequests},
};
use serde_json::json;

struct Records;
struct Secondary;

impl Migration for Records {
    fn up<'a>(
        &'a self,
        migration: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async {
            migration
                .statement("CREATE TABLE test_records (id INTEGER PRIMARY KEY)", &[])
                .await?;
            Ok(())
        })
    }

    fn down<'a>(
        &'a self,
        migration: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async {
            migration.statement("DROP TABLE test_records", &[]).await?;
            Ok(())
        })
    }
}

impl Migration for Secondary {
    fn get_connection(
        &self,
        _: &dyn openrust::contracts::config::Repository,
    ) -> DatabaseResult<Option<String>> {
        Ok(Some("secondary".into()))
    }

    fn up<'a>(
        &'a self,
        migration: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Records.up(migration)
    }

    fn down<'a>(
        &'a self,
        migration: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Records.down(migration)
    }
}

static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
    "database/migrations/2026_01_01_000000_create_test_records.rs",
    &Records,
)];
static SECONDARY: &[MigrationEntry] = &[MigrationEntry::new(
    "database/migrations/2026_01_01_000001_create_secondary_records.rs",
    &Secondary,
)];

fn load(root: &Path, environment: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    Ok([
        (
            "app".into(),
            json!({"env":environment.get_utf8("APP_ENV")?,"locale":"en"}),
        ),
        (
            "database".into(),
            json!({
                "default":"db",
                "connections":{
                    "db":{
                        "driver":"sqlite",
                        "database":environment.get_utf8("FIXTURE_DATABASE")?.unwrap_or(":memory:"),
                        "url": environment.get_utf8("FIXTURE_URL")?
                    },
                    "secondary":{"driver":"sqlite","database":root.join("existing.sqlite")}
                },
            }),
        ),
    ]
    .into())
}

fn configure(root: &Path) -> ApplicationBuilder {
    Application::configure(root.to_owned())
        .replace_env(Env::from_iter([("APP_ENV", "testing")]))
        .with_config(load)
        .with_migrations(MIGRATIONS)
        .with_routing(Routing::default().routes(|router: &mut Router| {
            router.post("/records", || async {
                let connection = Db::connection(None)?;
                connection
                    .statement("INSERT INTO test_records (id) VALUES (?)", &[1_i64.into()])
                    .await?;
                Ok::<_, openrust::http::HttpError>(Json(
                    connection.table("test_records").count_column("*").await?,
                ))
            })?;
            router.get("/records", || async {
                Ok::<_, openrust::http::HttpError>(Json(
                    Db::connection(None)?
                        .table("test_records")
                        .count_column("*")
                        .await?,
                ))
            })?;
            Ok(())
        }))
}

fn connection(app: &Application) -> Connection {
    app.container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap()
}

#[tokio::test]
async fn migrates_before_http_and_rolls_back_an_application_test() {
    let root = tempfile::tempdir().unwrap();
    let mut app = configure(root.path()).refresh_database().create().unwrap();
    app.boot().await.unwrap();
    let conn = connection(&app);
    assert_eq!(conn.table("migrations").count_column("*").await.unwrap(), 1);
    let result = __with_application(app, "rollback", async |app| {
        app.post("/records").await.assert_ok().assert_json_exact(1);
        MakesHttpRequests::get(&app, "/records")
            .await
            .assert_json_exact(1);
        let connection = connection(&app);
        assert!(
            connection
                .statement("INSERT INTO test_records VALUES (2); COMMIT", &[],)
                .await
                .is_err()
        );
        Err::<(), _>("测试逻辑失败")
    })
    .await;
    assert_eq!(result, Err("测试逻辑失败"));
    assert_eq!(
        conn.table("test_records").count_column("*").await.unwrap(),
        0
    );
    assert_eq!(conn.table("migrations").count_column("*").await.unwrap(), 1);

    let kernel = Kernel::new(configure(root.path()).refresh_database().create().unwrap());
    assert_eq!(served_records(kernel).await, "0");
}

async fn served_records(mut kernel: Kernel) -> String {
    async fn transport(
        axum::extract::State(kernel): axum::extract::State<Arc<Kernel>>,
        request: axum::extract::Request,
    ) -> axum::response::Response {
        kernel.handle_transport(request).await
    }
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let url = format!("http://{}/records", listener.local_addr().unwrap());
    let service = axum::Router::new()
        .fallback(transport)
        .with_state(Arc::new(kernel));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let response = reqwest::get(url).await.unwrap();
    assert_eq!(response.status().as_u16(), 200);
    let body = response.text().await.unwrap();
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    body
}

#[tokio::test]
async fn refuses_production_and_never_migrates_an_existing_database() {
    let root = tempfile::tempdir().unwrap();
    let existing = root.path().join("existing.sqlite");
    std::fs::write(&existing, b"existing database contents").unwrap();
    for (builder, diagnostic) in [
        (
            configure(root.path()).with_env("APP_ENV", "production"),
            "仅用于测试环境",
        ),
        (
            configure(root.path()).with_migrations(SECONDARY),
            "只允许默认的 SQLite 内存数据库",
        ),
    ] {
        let mut app = builder.refresh_database().create().unwrap();
        let error = app.boot().await.unwrap_err();
        assert!(error.to_string().contains(diagnostic), "{error}");
        assert_eq!(
            std::fs::read(&existing).unwrap(),
            b"existing database contents"
        );
    }
}

#[tokio::test]
async fn automatic_file_sqlite_uses_an_independent_writable_copy() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source.sqlite");
    std::fs::write(&source, b"original source bytes").unwrap();
    let url = url::Url::from_file_path(&source).unwrap();
    let readonly = url.as_str().replacen("file:", "sqlite:", 1) + "?mode=ro";
    for (key, value) in [
        ("FIXTURE_DATABASE", "source.sqlite"),
        ("FIXTURE_URL", &readonly),
    ] {
        let app = configure(root.path())
            .with_env(key, value)
            .refresh_database()
            .seed_once(compiled_default)
            .create()
            .unwrap();
        let path = __with_application(app, "owned_sqlite_file", async |app| {
            let path = std::path::PathBuf::from(connection(&app).get_database_name());
            assert!(path.is_file());
            assert_ne!(path, source);
            MakesHttpRequests::get(&app, "/records")
                .await
                .assert_json_exact(1);
            app.seed(test_only_extra).await.unwrap();
            MakesHttpRequests::get(&app, "/records")
                .await
                .assert_json_exact(2);
            path
        })
        .await;
        assert!(!path.exists());
        assert_eq!(std::fs::read(&source).unwrap(), b"original source bytes");
    }
}

async fn insert_record(id: i64) -> openrust::support::ProviderResult {
    Db::connection(None)?
        .statement("INSERT INTO test_records (id) VALUES (?)", &[id.into()])
        .await?;
    Ok(())
}

#[derive(Default)]
struct Seeded(AtomicBool);

#[tokio::test]
async fn configured_and_explicit_seeders_share_the_http_test_transaction() {
    let root = tempfile::tempdir().unwrap();
    let mut app = configure(root.path())
        .with_singletons::<Seeded, _>(|_| Ok(Arc::default()))
        .seed(|| insert_record(7))
        .refresh_database()
        .seed(|| async {
            assert_eq!(
                Db::connection(None)?
                    .table("test_records")
                    .count_column("*")
                    .await?,
                1
            );
            App::get_facade_root()?
                .container()
                .make::<Seeded>()?
                .0
                .store(true, Ordering::Relaxed);
            insert_record(9).await
        })
        .create()
        .unwrap();
    app.boot().await.unwrap();
    let conn = connection(&app);
    let secondary = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(Some("secondary"))
        .unwrap();
    assert!(!root.path().join("existing.sqlite").exists());
    assert!(app.seed(|| insert_record(10)).await.is_err());
    __with_application(app, "seed", async |app| {
        use openrust::testing::prelude::InteractsWithDatabase;

        assert!(
            app.container()
                .make::<Seeded>()
                .unwrap()
                .0
                .load(Ordering::Relaxed)
        );
        MakesHttpRequests::get(&app, "/records")
            .await
            .assert_ok()
            .assert_json_exact(2);
        InteractsWithDatabase::seed(&app, || insert_record(10)).await;
        let record = SeedRecord::query()
            .unwrap()
            .find(10_i64)
            .await
            .unwrap()
            .unwrap();
        app.assert_model_exists(&record).await;
        MakesHttpRequests::get(&app, "/records")
            .await
            .assert_ok()
            .assert_json_exact(3);
        let error = app
            .seed(|| async {
                secondary
                    .statement("CREATE TABLE unexpected (id INTEGER)", &[])
                    .await?;
                Ok(())
            })
            .await
            .unwrap_err();
        assert!(error.to_string().contains("只能访问当前测试事务"));
        connection(&app)
            .statement("DELETE FROM test_records WHERE id = 10", &[])
            .await
            .unwrap();
        app.assert_model_missing(&record).await;
    })
    .await;
    assert_eq!(
        conn.table("test_records").count_column("*").await.unwrap(),
        0
    );
    assert!(!root.path().join("existing.sqlite").exists());
}

#[tokio::test]
async fn refuses_unconfigured_seeding_before_calling_the_function() {
    let root = tempfile::tempdir().unwrap();
    let mut app = configure(root.path())
        .seed(|| async { panic!("不应调用测试播种函数") })
        .create()
        .unwrap();
    let error = app.boot().await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("测试播种需要启用 refresh_database")
    );
}

#[tokio::test]
async fn failed_seed_rolls_back_before_the_test_body_runs() {
    let root = tempfile::tempdir().unwrap();
    let mut app = configure(root.path())
        .refresh_database()
        .seed(|| insert_record(7))
        .seed(|| async {
            insert_record(9).await?;
            Err(std::io::Error::other("测试播种失败").into())
        })
        .create()
        .unwrap();
    app.boot().await.unwrap();
    let conn = connection(&app);
    let error = tokio::spawn(__with_application(app, "failed_seed", async |_| {
        panic!("播种失败后不应运行测试逻辑")
    }))
    .await
    .unwrap_err();
    assert!(error.to_string().contains("测试播种失败"));
    assert_eq!(
        conn.table("test_records").count_column("*").await.unwrap(),
        0
    );
    assert_eq!(conn.table("migrations").count_column("*").await.unwrap(), 1);
}
#[openrust::database::seeder]
async fn compiled_child() -> openrust::support::ProviderResult {
    Db::connection(None)?
        .statement("INSERT INTO test_records (id) VALUES (?)", &[42_i64.into()])
        .await?;
    Ok(())
}

#[openrust::database::seeder(default)]
async fn compiled_default() -> openrust::support::ProviderResult {
    compiled_child().await?;
    compiled_child().await
}

#[openrust::database::seeder]
async fn compiled_failure() -> openrust::support::ProviderResult {
    Db::connection(None)?
        .statement("INSERT INTO test_records (id) VALUES (?)", &[43_i64.into()])
        .await?;
    Err(std::io::Error::other("探针播种失败").into())
}

struct SeedRecord(ModelState);

impl Model for SeedRecord {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("test_records").timestamps(None, None);
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}

struct ObserveCreating(Arc<AtomicUsize>);

impl ModelEventListener<SeedRecord> for ObserveCreating {
    fn handle<'a>(
        &'a self,
        _: ModelEvent,
        _: &'a mut SeedRecord,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(ModelEventResponse::Continue)
        })
    }
}

#[openrust::database::seeder(without_events)]
async fn compiled_silent() -> DatabaseResult<()> {
    compiled_observed().await
}

#[openrust::database::seeder]
async fn compiled_observed() -> DatabaseResult<()> {
    Factory::<SeedRecord>::new(Attributes::new).create().await?;
    Ok(())
}

#[tokio::test]
async fn compiled_seeders_are_discovered_by_artisan_and_rollback_failure() {
    let creating = Arc::new(AtomicUsize::new(0));
    let recorded = creating.clone();
    let mut app = openrust::testing::TestApp::create(move |builder| {
        builder
            .with_config(load)
            .with_migrations(MIGRATIONS)
            .discover_services(env!("CARGO_CRATE_NAME"))
            .registered(move |app| {
                SeedRecord::register_model_event(
                    app,
                    ModelEvent::Creating,
                    ObserveCreating(recorded),
                )?;
                Ok(())
            })
            .with_routing(Routing::default().routes(|router: &mut Router| {
                router.get("/records", || async {
                    Ok::<_, openrust::http::HttpError>(Json(
                        Db::connection(None)?
                            .table("test_records")
                            .count_column("*")
                            .await?,
                    ))
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let seeded = app.artisan(["db:seed", "--force"]).await;
    seeded.assert_successful();
    let child = seeded.stdout.find("compiled_child 完成").unwrap();
    let parent = seeded.stdout.find("compiled_default 完成").unwrap();
    let committed = seeded.stdout.find("数据库播种完成。").unwrap();
    assert!(child < parent && parent < committed);
    assert_eq!(seeded.stdout.matches("compiled_child 完成").count(), 1);
    app.get("/records").await.unwrap().assert_json_exact(1);
    let failure = app
        .artisan(["db:seed", "compiled_failure", "--force"])
        .await;
    failure.assert_exit_code(1);
    assert!(failure.stdout.contains("compiled_failure 失败"));
    assert!(failure.stderr.contains("探针播种失败"));
    assert!(!failure.stdout.contains("数据库播种完成。"));
    app.get("/records").await.unwrap().assert_json_exact(1);
    app.artisan(["db:seed", "compiled_silent", "--force"])
        .await
        .assert_successful();
    assert_eq!(creating.load(Ordering::Relaxed), 0);
    app.artisan(["db:seed", "--class=compiled_observed", "--force"])
        .await
        .assert_successful();
    assert_eq!(creating.load(Ordering::Relaxed), 1);
    app.get("/records").await.unwrap().assert_json_exact(3);

    let missing = app
        .artisan(["migrate:fresh", "--seeder=missing_records", "--force"])
        .await;
    missing.assert_exit_code(1);
    assert!(missing.stderr.contains("missing_records"));
    assert!(missing.stderr.contains("可用播种器：compiled_child"));
    app.get("/records").await.unwrap().assert_json_exact(3);

    app.artisan(["migrate", "--seeder=compiled_observed", "--force"])
        .await
        .assert_successful();
    assert_eq!(creating.load(Ordering::Relaxed), 2);
    app.get("/records").await.unwrap().assert_json_exact(4);
}

#[openrust::database::seeder]
async fn test_only_extra() -> openrust::support::ProviderResult {
    compiled_child().await?;
    insert_record(44).await
}

#[tokio::test]
async fn seed_once_commits_rows_and_deduplicates_test_seed_calls() {
    let root = tempfile::tempdir().unwrap();
    let mut app = configure(root.path())
        .refresh_database()
        .seed_once(compiled_failure)
        .seed_once(compiled_default)
        .seed(compiled_child)
        .seed(test_only_extra)
        .create()
        .unwrap();
    app.boot().await.unwrap();
    let conn = connection(&app);
    assert_eq!(
        conn.table("test_records").count_column("*").await.unwrap(),
        1
    );
    __with_application(app, "seed_once_deduplicates", async |app| {
        app.seed(test_only_extra).await.unwrap();
        app.seed(compiled_default).await.unwrap();
        MakesHttpRequests::get(&app, "/records")
            .await
            .assert_json_exact(2);
    })
    .await;
    assert_eq!(
        conn.table("test_records").count_column("*").await.unwrap(),
        1
    );
    assert_eq!(
        conn.table("test_records")
            .r#where("id", "=", 42_i64)
            .count_column("*")
            .await
            .unwrap(),
        1
    );
}

#[test]
#[should_panic(expected = "seed_once 需要 #[seeder]")]
fn seed_once_requires_registered_function() {
    let root = tempfile::tempdir().unwrap();
    let _ = configure(root.path()).seed_once(|| async { Ok::<_, std::io::Error>(()) });
}

#[test]
fn seed_once_without_refresh_cannot_create_an_application() {
    let root = tempfile::tempdir().unwrap();
    let error = configure(root.path()).seed_once(compiled_child).create();
    assert!(
        error
            .err()
            .unwrap()
            .to_string()
            .contains("refresh_database")
    );
}

#[tokio::test]
async fn failed_seed_does_not_leave_rows_or_a_completed_graph() {
    let root = tempfile::tempdir().unwrap();
    let app = configure(root.path()).refresh_database().create().unwrap();
    __with_application(app, "failed_seed_graph", async |app| {
        for _ in 0..2 {
            let error = app.seed(compiled_failure).await.unwrap_err();
            assert!(error.to_string().contains("探针播种失败"));
            MakesHttpRequests::get(&app, "/records")
                .await
                .assert_json_exact(0);
        }
        app.seed(test_only_extra).await.unwrap();
        app.seed(test_only_extra).await.unwrap();
        MakesHttpRequests::get(&app, "/records")
            .await
            .assert_json_exact(2);
    })
    .await;
}

#[tokio::test]
async fn failed_baseline_seeder_rolls_back_before_application_boot_finishes() {
    let root = tempfile::tempdir().unwrap();
    let mut app = configure(root.path())
        .refresh_database()
        .seed_once(compiled_failure)
        .create()
        .unwrap();
    let error = app.boot().await.unwrap_err();
    assert!(error.to_string().contains("探针播种失败"));
    assert_eq!(
        connection(&app)
            .table("test_records")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn cancelled_seed_cannot_leave_an_open_savepoint_in_use() {
    let root = tempfile::tempdir().unwrap();
    let app = configure(root.path()).refresh_database().create().unwrap();
    let cancelled = tokio::spawn(__with_application(app, "cancelled_seed", async |app| {
        let inserted = tokio::sync::Notify::new();
        tokio::select! {
            biased;
            result = app.seed(|| async {
                insert_record(45).await?;
                inserted.notify_one();
                std::future::pending().await
            }) => panic!("播种不应完成：{result:?}"),
            () = inserted.notified() => {}
        };
        assert!(matches!(
            connection(&app)
                .table("test_records")
                .count_column("*")
                .await,
            Err(DatabaseError::TransactionInterrupted)
        ));
    }))
    .await
    .unwrap_err();
    assert!(
        cancelled
            .to_string()
            .contains(&DatabaseError::TransactionInterrupted.to_string())
    );
}

#[tokio::test]
async fn compiled_artisan_seeding_uses_a_savepoint_in_an_owned_mysql_transaction() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let mut app = openrust::testing::TestApp::mysql(&url, |builder| {
        builder
            .with_migrations(MIGRATIONS)
            .discover_services(env!("CARGO_CRATE_NAME"))
    })
    .await
    .unwrap();
    app.refresh_database(Default::default(), |fixture| {
        Box::pin(async move {
            fixture.artisan(["db:seed"]).await.assert_successful();
            fixture
                .artisan(["db:seed", "compiled_failure"])
                .await
                .assert_exit_code(1);
            fixture.assert_database_count("test_records", 1).await?;
            Ok(())
        })
    })
    .await
    .unwrap();
    app.assert_database_count("test_records", 0).await.unwrap();
    app.close().await.unwrap();
}

#[tokio::test]
async fn compiled_seeders_can_be_discovered_with_final_configuration() {
    for enabled in [false, true] {
        let mut app = openrust::testing::TestApp::create(move |builder| {
            builder
                .with_config(load)
                .with_migrations(MIGRATIONS)
                .registered(move |app| {
                    app.config()?
                        .set("fixtures.install_compiled", json!(enabled))?;
                    Ok(())
                })
                .with_compiled_seeders(|seeders, config| {
                    seeders.discover("empty_fixture_package");
                    if config.get("fixtures.install_compiled") == Some(json!(true)) {
                        seeders
                            .discover(env!("CARGO_CRATE_NAME"))
                            .discover(env!("CARGO_CRATE_NAME"));
                    }
                })
                .with_compiled_seeders(|seeders, _| {
                    seeders.discover("another_empty_fixture_package");
                })
        })
        .unwrap();
        app.artisan(["migrate"]).await.assert_successful();
        let result = app.artisan(["db:seed", "compiled_child"]).await;
        if enabled {
            result.assert_successful();
            app.assert_database_count("test_records", 1).await.unwrap();
        } else {
            result.assert_exit_code(1);
            assert!(result.stderr.contains("compiled_child"));
            app.assert_database_count("test_records", 0).await.unwrap();
        }
    }
}

#[tokio::test]
async fn configured_compiled_seeder_cannot_shadow_an_existing_class() {
    use openrust::database::seeder::{Seeder, SeederContext, SeederEntry};

    struct ExistingClass;

    impl Seeder for ExistingClass {
        fn run<'a>(
            &'a self,
            _: &'a mut SeederContext<'_>,
        ) -> DatabaseFuture<'a, DatabaseResult<()>> {
            panic!("冲突的播种器不应执行")
        }
    }

    static CLASSES: &[SeederEntry] = &[SeederEntry::new("compiled_child", &ExistingClass)];
    let root = tempfile::tempdir().unwrap();
    let mut app = configure(root.path())
        .with_seeders(CLASSES)
        .with_compiled_seeders(|seeders, _| {
            seeders.discover(env!("CARGO_CRATE_NAME"));
        })
        .create()
        .unwrap();
    let error = app.boot().await.unwrap_err();
    let cause = std::error::Error::source(&error).unwrap().to_string();
    assert!(cause.contains("compiled_child") && cause.contains("同名 Seeder 类冲突"));
}

#[tokio::test]
async fn managed_mysql_app_refreshes_and_keeps_only_the_committed_seed_baseline() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let mut fixture = openrust::testing::TestApp::mysql(&url, |builder| {
        builder
            .with_migrations(MIGRATIONS)
            .refresh_database()
            .seed_once(compiled_default)
            .seed(|| insert_record(41))
            .with_routing(Routing::default().routes(|router: &mut Router| {
                router.get("/records", || async {
                    Ok::<_, openrust::http::HttpError>(Json(
                        Db::connection(None)?
                            .table("test_records")
                            .count_column("*")
                            .await?,
                    ))
                })?;
                Ok(())
            }))
    })
    .await
    .unwrap();
    assert_eq!(served_records(fixture.http_kernel()).await, "1");
    fixture
        .database_transaction(|fixture| {
            Box::pin(async move {
                fixture.get("/records").await?.assert_json_exact(2);
                fixture.app().seed(test_only_extra).await?;
                fixture.app().seed(compiled_default).await?;
                fixture.get("/records").await?.assert_json_exact(3);
                assert_eq!(served_records(fixture.http_kernel()).await, "1");
                fixture
                    .artisan(["migrate:status"])
                    .await
                    .assert_successful();
                Ok(())
            })
        })
        .await
        .unwrap();
    assert_eq!(served_records(fixture.http_kernel()).await, "1");
    fixture.close().await.unwrap();
}

fn mysql_source(_: &Path, env: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    let url = std::env::var("TEST_MYSQL_URL").unwrap();
    Ok([
        (
            "app".into(),
            json!({"env":env.get_utf8("APP_ENV")?, "locale":"en"}),
        ),
        (
            "database".into(),
            json!({"default":"mysql", "connections":{"mysql":{
                "url":url,
                "read":{"host":"unreachable.invalid"},
                "write":{"host":"unreachable.invalid"},
            }}}),
        ),
    ]
    .into())
}

async fn schema_exists(db: &mut sqlx::MySqlConnection, schema: &str) -> bool {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM information_schema.schemata WHERE schema_name = ?",
    )
    .bind(schema)
    .fetch_one(db)
    .await
    .unwrap()
        > 0
}

#[tokio::test]
async fn automatic_refresh_creates_and_removes_its_own_mysql_schema() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    use sqlx::Connection as _;
    let mut db = sqlx::MySqlConnection::connect(&url).await.unwrap();
    let original: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&mut db)
        .await
        .unwrap();
    let original_catalog = || {
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = 'test_records'",
        )
    };
    let existing = original_catalog().fetch_one(&mut db).await.unwrap();
    let root = tempfile::tempdir().unwrap();
    let app = configure(root.path())
        .with_config(mysql_source)
        .refresh_database()
        .seed_once(compiled_default)
        .create()
        .unwrap();

    let owned = __with_application(app, "auto_mysql", async |app| {
        let owned = connection(&app).get_database_name().to_owned();
        assert_ne!(owned, original);
        assert!(schema_exists(&mut db, &owned).await);
        MakesHttpRequests::get(&app, "/records")
            .await
            .assert_json_exact(1);
        app.seed(test_only_extra).await.unwrap();
        MakesHttpRequests::get(&app, "/records")
            .await
            .assert_json_exact(2);
        assert_eq!(
            app.handle_command(&["migrate:status".into()])
                .await
                .unwrap(),
            0
        );
        owned
    })
    .await;
    assert!(!schema_exists(&mut db, &owned).await);
    assert_eq!(
        original_catalog().fetch_one(&mut db).await.unwrap(),
        existing
    );
    let mut production = configure(root.path())
        .with_config(mysql_source)
        .with_env("APP_ENV", "production")
        .refresh_database()
        .create()
        .unwrap();
    let error = production.boot().await.unwrap_err();
    assert!(error.to_string().contains("仅用于测试环境"));
    let config = production.config().unwrap();
    assert!(config.get("database.connections.mysql.url") == Some(Value::String(url)));
}

#[tokio::test]
async fn automatic_mysql_cleanup_runs_on_boot_failure_and_test_panic() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    use sqlx::Connection as _;
    let mut db = sqlx::MySqlConnection::connect(&url).await.unwrap();
    let root = tempfile::tempdir().unwrap();
    for (boot_failure, boot_panic, diagnostic) in [
        (false, false, "测试故意失败"),
        (true, false, "探针播种失败"),
        (false, true, "引导故意失败"),
    ] {
        let recorded = Arc::new(std::sync::OnceLock::new());
        let output = Arc::clone(&recorded);
        let builder = configure(root.path())
            .with_config(mysql_source)
            .refresh_database()
            .registered(move |app| {
                output
                    .set(connection(app).get_database_name().to_owned())
                    .unwrap();
                assert!(!boot_panic, "引导故意失败");
                Ok(())
            });
        let builder = if boot_failure {
            builder.seed_once(compiled_failure)
        } else {
            builder.seed_once(compiled_child)
        };
        let app = builder.create().unwrap();
        let panic = tokio::spawn(__with_application(
            app,
            "auto_mysql_error",
            async move |_| {
                assert!(!(boot_failure || boot_panic), "启动失败时不应运行测试");
                panic!("测试故意失败");
            },
        ))
        .await
        .unwrap_err();
        assert!(panic.to_string().contains(diagnostic));
        assert!(!schema_exists(&mut db, recorded.get().unwrap()).await);
    }
}

fn postgres_source(_: &Path, env: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    let url = std::env::var("TEST_POSTGRES_URL").unwrap();
    Ok([
        (
            "app".into(),
            json!({"env":env.get_utf8("APP_ENV")?, "locale":"en"}),
        ),
        (
            "database".into(),
            json!({"default":"pgsql", "connections":{"pgsql":{
                "url":url,
                "acquire_timeout":2,
                "read":{"host":"unreachable.invalid"},
                "write":{"host":"unreachable.invalid"},
                "direct":{"host":"unreachable.invalid"},
            }}}),
        ),
    ]
    .into())
}

async fn postgres_database_exists(db: &mut sqlx::PgConnection, name: &str) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_database WHERE datname = $1)")
        .bind(name)
        .fetch_one(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn automatic_postgres_rejects_sqlx_before_provisioning() {
    let mut fixture = openrust::testing::TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"env":"testing"})),
                    (
                        "database".into(),
                        json!({"default":"pgsql","connections":{"pgsql":{
                            "url":"postgres://localhost:1/source?native_driver=false"
                        }}}),
                    ),
                ]
                .into())
            })
            .refresh_database()
    })
    .unwrap();
    let error = fixture.boot().await.unwrap_err();
    assert!(format!("{error:?}").contains("native_driver"), "{error:?}");
}

#[tokio::test]
async fn automatic_refresh_isolates_postgres_and_checks_reconnections() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    use sqlx::Connection as _;
    let mut db = sqlx::PgConnection::connect(&url).await.unwrap();
    let original: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&mut db)
        .await
        .unwrap();
    let original_table = || {
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = 'public' AND table_name = 'test_records')",
        )
    };
    let existed = original_table().fetch_one(&mut db).await.unwrap();
    let root = tempfile::tempdir().unwrap();

    let app = configure(root.path())
        .with_config(postgres_source)
        .refresh_database()
        .seed_once(compiled_default)
        .create()
        .unwrap();
    let owned = __with_application(app, "auto_postgres", async |app| {
        let owned = connection(&app).get_database_name().to_owned();
        assert_ne!(owned, original);
        assert!(postgres_database_exists(&mut db, &owned).await);
        MakesHttpRequests::get(&app, "/records")
            .await
            .assert_json_exact(1);
        app.seed(test_only_extra).await.unwrap();
        app.seed(compiled_default).await.unwrap();
        MakesHttpRequests::get(&app, "/records")
            .await
            .assert_json_exact(2);
        assert_eq!(
            app.handle_command(&["migrate:status".into()])
                .await
                .unwrap(),
            0
        );
        owned
    })
    .await;
    assert!(!postgres_database_exists(&mut db, &owned).await);
    assert_eq!(original_table().fetch_one(&mut db).await.unwrap(), existed);

    let mut fixture = openrust::testing::TestApp::create(|builder| {
        builder
            .with_config(postgres_source)
            .with_migrations(MIGRATIONS)
            .refresh_database()
            .with_routing(Routing::default().routes(|router: &mut Router| {
                router.get("/records", || async {
                    Ok::<_, openrust::http::HttpError>(Json(
                        Db::connection(None)?
                            .table("test_records")
                            .count_column("*")
                            .await?,
                    ))
                })?;
                Ok(())
            }))
    })
    .unwrap();
    assert_eq!(served_records(fixture.http_kernel()).await, "0");
    let connection = fixture.database().await.unwrap();
    let name = connection.get_database_name().to_owned();
    let config = fixture.app().config().unwrap();
    assert!(connection.uses_native_driver());
    config
        .set("database.connections.pgsql.native_driver", false.into())
        .unwrap();
    connection.disconnect();
    assert!(matches!(
        connection
            .select("SELECT current_database()", &[])
            .await
            .unwrap_err()
            .original(),
        DatabaseError::InvalidConfiguration("native_driver")
    ));
    config
        .set("database.connections.pgsql.native_driver", true.into())
        .unwrap();
    config
        .set(
            "database.connections.pgsql.database",
            original.clone().into(),
        )
        .unwrap();
    connection.disconnect();
    assert!(
        connection
            .select("SELECT current_database()", &[])
            .await
            .is_err()
    );
    config
        .set("database.connections.pgsql.database", name.clone().into())
        .unwrap();
    let marker: String = sqlx::query_scalar(
        "SELECT pg_catalog.shobj_description(oid, 'pg_database') FROM pg_catalog.pg_database WHERE datname = $1",
    )
    .bind(&name)
    .fetch_one(&mut db)
    .await
    .unwrap();
    assert!(name.strip_prefix("test_db_").is_some_and(|suffix| {
        suffix.len() == 32 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
    }));
    assert!(marker.len() == 32 && marker.bytes().all(|byte| byte.is_ascii_hexdigit()));
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "COMMENT ON DATABASE \"{name}\" IS 'different ownership marker'"
    )))
    .execute(&mut db)
    .await
    .unwrap();
    connection.disconnect();
    assert!(
        connection
            .select("SELECT current_database()", &[])
            .await
            .is_err()
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "COMMENT ON DATABASE \"{name}\" IS '{marker}'"
    )))
    .execute(&mut db)
    .await
    .unwrap();
    connection.disconnect();
    assert!(
        connection
            .select("SELECT current_database()", &[])
            .await
            .is_ok()
    );
    fixture.close().await.unwrap();
    assert!(!postgres_database_exists(&mut db, &name).await);
}

#[tokio::test]
async fn automatic_postgres_cleanup_runs_when_baseline_seeding_fails() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    use sqlx::Connection as _;
    let mut db = sqlx::PgConnection::connect(&url).await.unwrap();
    let root = tempfile::tempdir().unwrap();
    let name = Arc::new(std::sync::OnceLock::new());
    let output = name.clone();
    let app = configure(root.path())
        .with_config(postgres_source)
        .refresh_database()
        .seed_once(compiled_failure)
        .registered(move |app| {
            output
                .set(connection(app).get_database_name().to_owned())
                .unwrap();
            Ok(())
        })
        .create()
        .unwrap();
    let failure = tokio::spawn(__with_application(
        app,
        "auto_postgres_failure",
        async |_| {
            panic!("基线失败后不应执行测试");
        },
    ))
    .await
    .unwrap_err();
    assert!(failure.to_string().contains("探针播种失败"));
    assert!(!postgres_database_exists(&mut db, name.get().unwrap()).await);
}

struct PackageRecords;

impl Migration for PackageRecords {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async {
            context
                .statement(
                    "CREATE TABLE package_test_records (
                        id INTEGER PRIMARY KEY,
                        enabled BOOLEAN,
                        total DECIMAL(12, 2),
                        metadata TEXT
                    )",
                    &[],
                )
                .await?;
            Ok(())
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async {
            context
                .statement("DROP TABLE package_test_records", &[])
                .await?;
            Ok(())
        })
    }
}

struct BootMigrationProvider;

impl openrust::support::ServiceProvider for BootMigrationProvider {
    fn boot<'a>(
        &'a mut self,
        app: &'a Application,
    ) -> openrust::http::HttpFuture<'a, openrust::support::ProviderResult> {
        static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
            "packages/records/migrations/2026_01_01_000001_create_package_records.rs",
            &PackageRecords,
        )];
        self.load_migrations_from(app, ENTRIES)
    }
}

#[openrust::database::seeder]
async fn seed_boot_registered_package() -> DatabaseResult<()> {
    Db::connection(None)?
        .statement("INSERT INTO package_test_records (id) VALUES (1)", &[])
        .await?;
    Ok(())
}

fn package_application(root: &Path, url: Option<&str>) -> Application {
    let mut builder = configure(root);
    if let Some(url) = url {
        builder = builder.with_env("FIXTURE_URL", url);
    }
    builder
        .refresh_database()
        .with_providers(vec![Box::new(BootMigrationProvider)])
        .seed_once(seed_boot_registered_package)
        .with_routing(Routing::default().routes(|router: &mut Router| {
            router.get("/package/records", || async {
                Ok::<_, openrust::http::HttpError>(Json(
                    Db::connection(None)?
                        .table("package_test_records")
                        .count_column("*")
                        .await?,
                ))
            })?;
            Ok(())
        }))
        .create()
        .unwrap()
}

#[tokio::test]
async fn refresh_waits_for_provider_boot_migrations_before_baseline_seeding() {
    let root = tempfile::tempdir().unwrap();
    let mysql = std::env::var("TEST_MYSQL_URL").ok();
    let postgres = std::env::var("TEST_POSTGRES_URL").ok();
    for url in [
        Some(None),
        mysql.as_deref().map(Some),
        postgres.as_deref().map(Some),
    ]
    .into_iter()
    .flatten()
    {
        let expected_driver = match url {
            Some(url) if url.starts_with("postgres") => "pgsql",
            Some(_) => "mysql",
            None => "sqlite",
        };
        let app = package_application(root.path(), url);
        __with_application(app, "boot_registered_migrations", async |app| {
            use futures_util::FutureExt as _;
            use openrust::testing::prelude::InteractsWithDatabase as _;

            let connection = connection(&app);
            assert_eq!(connection.get_driver_name(), expected_driver);
            assert_eq!(
                connection
                    .table("migrations")
                    .count_column("*")
                    .await
                    .unwrap(),
                2
            );
            MakesHttpRequests::get(&app, "/package/records")
                .await
                .assert_ok()
                .assert_json_exact(1);
            app.assert_database_count("package_test_records", 1).await;
            app.assert_database_has("package_test_records", json!({"id": 1, "total": null}))
                .await;
            connection
                .statement(
                    "INSERT INTO package_test_records (id, enabled, total, metadata)
                        VALUES (2, TRUE, 12.50, '{\"tags\":[\"new\"]}')",
                    &[],
                )
                .await
                .unwrap();
            app.assert_database_has(
                "package_test_records",
                json!({"id": 2, "enabled": true, "total": 12.5, "metadata": {"tags": ["new"]}}),
            )
            .connection(connection.get_name())
            .await;
            app.assert_database_missing("package_test_records", json!({"id": 2, "enabled": false}))
                .await;
            let failed = std::panic::AssertUnwindSafe(async {
                app.assert_database_has("package_test_records", json!({"id": 2, "total": 12.51}))
                    .await
            })
            .catch_unwind()
            .await
            .unwrap_err();
            let message = failed.downcast_ref::<String>().unwrap();
            assert!(message.contains("12.5") && message.contains("最接近的行"));
            let unknown_column = std::panic::AssertUnwindSafe(async {
                app.assert_database_missing(
                    "package_test_records",
                    json!({"absent_column": "absent_column"}),
                )
                .await;
            })
            .catch_unwind()
            .await
            .unwrap_err();
            assert!(
                unknown_column
                    .downcast_ref::<String>()
                    .unwrap()
                    .contains("读取失败")
            );
            MakesHttpRequests::get(&app, "/package/records")
                .await
                .assert_ok()
                .assert_json_exact(2);
        })
        .await;
    }
}

#[tokio::test]
async fn http_listener_reads_the_seeded_package_table_after_boot() {
    use axum::{extract::State, handler::Handler as _};

    async fn transport(
        State(kernel): State<Arc<Kernel>>,
        request: axum::extract::Request,
    ) -> axum::response::Response {
        kernel.handle_transport(request).await
    }

    let root = tempfile::tempdir().unwrap();
    let mut kernel = Kernel::new(package_application(root.path(), None));
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let response = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap()
        .get(format!("http://{address}/package/records"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.json::<u64>().await.unwrap(), 1);
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}
