use std::{collections::BTreeMap, path::Path, sync::Arc};

use openrust::{
    Application,
    config::{ConfigError, Env, Environment, Value},
    contracts::{container::Container as _, foundation::Application as _, http::Kernel as _},
    database::{
        Connection, DatabaseFuture, DatabaseManager, DatabaseResult,
        migrations::{Migration, MigrationContext, MigrationEntry},
    },
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    http::Json,
    routing::Router,
    support::facades::Db,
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
