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
        Connection, DatabaseFuture, DatabaseManager, DatabaseResult,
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
                    "db":{"driver":"sqlite","database":environment.get_utf8("FIXTURE_DATABASE")?.unwrap_or(":memory:")},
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
                    connection.table("test_records").count("*").await?,
                ))
            })?;
            router.get("/records", || async {
                Ok::<_, openrust::http::HttpError>(Json(
                    Db::connection(None)?
                        .table("test_records")
                        .count("*")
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
    assert_eq!(conn.table("migrations").count("*").await.unwrap(), 1);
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
    assert_eq!(conn.table("test_records").count("*").await.unwrap(), 0);
    assert_eq!(conn.table("migrations").count("*").await.unwrap(), 1);

    async fn transport(
        axum::extract::State(kernel): axum::extract::State<Arc<Kernel>>,
        request: axum::extract::Request,
    ) -> axum::response::Response {
        kernel.handle_transport(request).await
    }
    let mut kernel = Kernel::new(configure(root.path()).refresh_database().create().unwrap());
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
    assert_eq!(response.text().await.unwrap(), "0");
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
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
            configure(root.path()).with_env("FIXTURE_DATABASE", "existing.sqlite"),
            "需要独立的 SQLite 内存数据库",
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
        .with_scoped_singletons::<Seeded, _>(|_| Ok(Arc::default()))
        .seed(|| insert_record(7))
        .refresh_database()
        .seed(|| async {
            assert_eq!(
                Db::connection(None)?
                    .table("test_records")
                    .count("*")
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
        app.seed(|| insert_record(10)).await.unwrap();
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
    })
    .await;
    assert_eq!(conn.table("test_records").count("*").await.unwrap(), 0);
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
    assert_eq!(conn.table("test_records").count("*").await.unwrap(), 0);
    assert_eq!(conn.table("migrations").count("*").await.unwrap(), 1);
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
                            .count("*")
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
    app.artisan(["db:seed", "--force"])
        .await
        .assert_successful();
    app.get("/records").await.unwrap().assert_json_exact(1);
    let failure = app
        .artisan(["db:seed", "compiled_failure", "--force"])
        .await;
    failure.assert_exit_code(1);
    assert!(failure.stderr.contains("探针播种失败"));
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
}
