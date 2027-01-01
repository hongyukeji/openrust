use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use futures_util::TryStreamExt as _;
use openrust::{
    Application,
    config::Env,
    contracts::{container::Container as _, foundation::Application as _},
    database::{
        Connection, DatabaseError, DatabaseFuture, DatabaseManager, DatabaseResult,
        migrations::{Migration, MigrationContext, MigrationEntry},
    },
    foundation::configuration::{ApplicationBuilder, Routing},
    http::{HttpError, HttpFuture, Json},
    routing::Router,
    support::{
        ProviderResult, ServiceProvider,
        facades::{App, Db, Facade as _},
    },
    testing::{__with_application, MakesHttpRequests},
};
use serde_json::json;
#[path = "support/slot_session.rs"]
mod slot_session;
use slot_session::session;

struct ItemMigration;

impl Migration for ItemMigration {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .statement("CREATE TYPE slot_label AS ENUM ('ready')", &[])
                .await?;
            context
                .statement(
                    "CREATE TABLE slot_items (id INTEGER PRIMARY KEY, label slot_label)",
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
        Box::pin(async move {
            context.statement("DROP TABLE slot_items", &[]).await?;
            context.statement("DROP TYPE slot_label", &[]).await?;
            Ok(())
        })
    }
}

const MIGRATION: MigrationEntry = MigrationEntry::new(
    "database/migrations/2026_01_01_000001_slot_items.rs",
    &ItemMigration,
);
static MIGRATIONS: &[MigrationEntry] =
    &[MIGRATION.__with_build(openrust::database::migrations::__migration_build!())];
static CHANGED: &[MigrationEntry] = &[MIGRATION.__with_build(0)];

#[openrust::database::seeder]
async fn seed_items() -> ProviderResult {
    Db::connection(None)?
        .statement(
            "INSERT INTO slot_items (id, label) VALUES (1, 'ready')",
            &[],
        )
        .await?;
    let app = App::get_facade_root()?;
    let mut calls = OpenOptions::new()
        .create(true)
        .append(true)
        .open(app.base_path().join("seed-calls"))?;
    writeln!(calls, "seeded")?;
    Ok(())
}

fn fixture(root: &Path, url: &str, migrations: &'static [MigrationEntry]) -> ApplicationBuilder {
    Application::configure_at(root.to_path_buf())
        .replace_env(Env::from_iter([("APP_ENV", "testing"), ("TEST_DATABASE_URL", url)]))
        .with_config(|_, env| {
            Ok([
                ("app".into(), json!({"env":"testing","locale":"en"})),
                ("database".into(), json!({"default":"slot","connections":{"slot":{"driver":"pgsql","url":env.get_utf8("TEST_DATABASE_URL")?}}})),
            ].into())
        })
        .with_route_files(Routing::default().routes(|router: &mut Router| {
            router.get("/items", || async {
                Ok::<_, HttpError>(Json(Db::connection(None)?.table("slot_items").count_column("*").await?))
            });
            Ok(())
        }))
        .with_migrations(migrations)
        .refresh_database()
        .seed_once(seed_items)
}

fn postgres_url() -> Option<String> {
    let url = std::env::var("TEST_POSTGRES_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_POSTGRES").is_none());
    url
}

fn connection(app: &Application) -> Connection {
    app.container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap()
}

async fn run_slot(root: &Path, url: &str, migrations: &'static [MigrationEntry]) -> String {
    run_configured_slot(fixture(root, url, migrations)).await
}

async fn run_configured_slot(builder: ApplicationBuilder) -> String {
    __with_application(builder.create(), "postgres_slot", async |app| {
        MakesHttpRequests::get(&app, "/items")
            .await
            .assert_json_exact(1);
        let db = connection(&app);
        db.statement("INSERT INTO slot_items (id) VALUES (2)", &[])
            .await
            .unwrap();
        MakesHttpRequests::get(&app, "/items")
            .await
            .assert_json_exact(2);
        db.get_database_name().to_owned()
    })
    .await
}

fn assert_seed_calls(root: &Path, count: usize) {
    assert_eq!(
        fs::read_to_string(root.join("seed-calls"))
            .unwrap()
            .lines()
            .count(),
        count
    );
}

#[tokio::test]
async fn postgres_test_transaction_recovers_from_stale_statement_plans() {
    let Some(url) = postgres_url() else { return };
    let url = url.as_str();
    let root = tempfile::tempdir().unwrap();
    let database = Box::pin(__with_application(
        fixture(root.path(), url, MIGRATIONS).create(),
        "postgres_stale_statement",
        async move |app| {
            Box::pin(async move {
                let assert_stale = |error: DatabaseError| {
                    assert_eq!(
                        error.as_server_error().unwrap().code.as_deref(),
                        Some("0A000"),
                        "{error}"
                    );
                };

                let db = connection(&app);
                assert!(db.uses_native_driver());
                const TYPED: &str = "SELECT * FROM slot_items";
                const ORDINARY: &str = "SELECT * FROM slot_items ORDER BY id";
                assert_eq!(db.query(TYPED).select().await.unwrap().len(), 1);
                db.query("ALTER TABLE slot_items ADD COLUMN display_name TEXT DEFAULT 'seed'")
                    .statement()
                    .await
                    .unwrap();
                assert_stale(db.query(TYPED).select().await.unwrap_err());
                let rows = db.query(TYPED).select().await.unwrap();
                assert_eq!(rows[0].try_get::<String>("display_name").unwrap(), "seed");

                assert_eq!(db.select(ORDINARY, &[]).await.unwrap().len(), 1);
                db.statement(
                    "ALTER TABLE slot_items ADD COLUMN rank INTEGER DEFAULT 4",
                    &[],
                )
                .await
                .unwrap();
                let mut cursor = db.cursor(ORDINARY, &[]);
                assert_stale(cursor.try_next().await.unwrap_err());
                drop(cursor);
                let rows = db.select(ORDINARY, &[]).await.unwrap();
                assert_eq!(rows[0].try_get::<i32>("rank").unwrap(), 4);

                assert_eq!(db.query(TYPED).select().await.unwrap().len(), 1);
                db.query("ALTER TABLE slot_items ADD COLUMN active BOOLEAN DEFAULT TRUE")
                    .statement()
                    .await
                    .unwrap();
                let mut cursor = db.query(TYPED).cursor();
                assert_stale(cursor.try_next().await.unwrap_err());
                drop(cursor);
                let mut cursor = db.query(TYPED).cursor();
                let row = cursor.try_next().await.unwrap().unwrap();
                assert!(row.try_get::<bool>("active").unwrap());
                assert!(cursor.try_next().await.unwrap().is_none());
                drop(cursor);

                assert!(db.query("SELECT 1 / 0").select().await.is_err());
                MakesHttpRequests::get(&app, "/items")
                    .await
                    .assert_json_exact(1);
                db.get_database_name().to_owned()
            })
            .await
        },
    ))
    .await;
    cleanup(url, &database).await;
}

async fn cleanup(url: &str, database: &str) {
    assert!(database.strip_prefix("test_db_").is_some_and(|suffix| {
        suffix.len() == 32 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
    }));
    let admin = session(url, None).await;
    admin
        .unprepared(&format!("DROP DATABASE \"{database}\""))
        .await
        .unwrap();
}

#[tokio::test]
async fn reuses_postgres_and_rebuilds_dirty_or_changed_baselines() {
    let Some(url) = postgres_url() else { return };
    let root = tempfile::tempdir().unwrap();
    let first = run_slot(root.path(), &url, MIGRATIONS).await;
    assert_eq!(run_slot(root.path(), &url, MIGRATIONS).await, first);
    assert_seed_calls(root.path(), 1);

    let raw = session(&url, Some(&first)).await;
    raw.unprepared("DELETE FROM __test_database_refresh; INSERT INTO slot_items (id) VALUES (99);")
        .await
        .unwrap();
    raw.close().await;
    assert_eq!(run_slot(root.path(), &url, MIGRATIONS).await, first);
    assert_seed_calls(root.path(), 2);
    assert_eq!(run_slot(root.path(), &url, CHANGED).await, first);
    assert_seed_calls(root.path(), 3);
    // 注册来源变化时复用同一构建，只有迁移构建标识变化才重建。
    for (entries, seeds) in [(CHANGED, 3), (MIGRATIONS, 4), (MIGRATIONS, 4)] {
        let builder = fixture(root.path(), &url, &[]).with_services(move |services| {
            services.migrations().add(entries);
        });
        assert_eq!(run_configured_slot(builder).await, first);
        assert_seed_calls(root.path(), seeds);
    }
    cleanup(&url, &first).await;
}

#[tokio::test]
async fn simultaneous_and_externally_busy_slots_are_not_reassigned() {
    let Some(url) = postgres_url() else { return };
    let root = tempfile::tempdir().unwrap();
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let run = || {
        let barrier = barrier.clone();
        let app = fixture(root.path(), &url, MIGRATIONS).create();
        __with_application(app, "parallel_postgres_slot", async move |app| {
            let database = connection(&app);
            assert_eq!(
                database
                    .table("slot_items")
                    .count_column("*")
                    .await
                    .unwrap(),
                1
            );
            barrier.wait().await;
            database.get_database_name().to_owned()
        })
    };
    let (left, right) = tokio::time::timeout(Duration::from_secs(20), async {
        tokio::join!(run(), run())
    })
    .await
    .unwrap();
    assert_ne!(left, right);
    let first = run_slot(root.path(), &url, MIGRATIONS).await;
    let external = session(&url, Some(&first)).await;
    let next = run_slot(root.path(), &url, MIGRATIONS).await;
    assert_ne!(next, first);
    assert!([&left, &right].contains(&&next));
    assert_eq!(
        external
            .query("SELECT count(*) FROM slot_items")
            .scalar::<i64>()
            .await
            .unwrap()
            .unwrap(),
        1
    );
    external.close().await;
    assert_seed_calls(root.path(), 2);
    cleanup(&url, &left).await;
    cleanup(&url, &right).await;
}

struct ResolvesConnectionEarly;

impl ServiceProvider for ResolvesConnectionEarly {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            Db::connection(None)?;
            Ok(())
        })
    }
}

#[tokio::test]
async fn already_resolved_connection_preserves_ephemeral_cleanup() {
    let Some(url) = postgres_url() else { return };
    let root = tempfile::tempdir().unwrap();
    let app = fixture(root.path(), &url, MIGRATIONS)
        .with_providers(vec![Box::new(ResolvesConnectionEarly)])
        .create();
    let name = __with_application(app, "resolved_postgres", async |app| {
        MakesHttpRequests::get(&app, "/items")
            .await
            .assert_json_exact(1);
        connection(&app).get_database_name().to_owned()
    })
    .await;
    let admin = session(&url, None).await;
    let exists: bool = admin
        .query("SELECT EXISTS (SELECT FROM pg_database WHERE datname = $1)")
        .bind(name)
        .scalar::<bool>()
        .await
        .unwrap()
        .unwrap();
    assert!(!exists);
}

#[tokio::test]
async fn killed_process_rolls_back_and_releases_postgres_slot() {
    let Some(url) = postgres_url() else { return };
    const CHILD_ROOT: &str = "POSTGRES_SLOT_CHILD_ROOT";
    if let Some(root) = std::env::var_os(CHILD_ROOT).map(PathBuf::from) {
        let app = fixture(&root, &url, MIGRATIONS).create();
        __with_application(app, "terminated_postgres_slot", async |app| {
            let database = connection(&app);
            database
                .statement("INSERT INTO slot_items (id) VALUES (2)", &[])
                .await
                .unwrap();
            fs::write(root.join("ready.tmp"), database.get_database_name()).unwrap();
            fs::rename(root.join("ready.tmp"), root.join("ready")).unwrap();
            std::future::pending::<()>().await;
        })
        .await;
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let mut child = tokio::process::Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("killed_process_rolls_back_and_releases_postgres_slot")
        .env(CHILD_ROOT, root.path())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let ready = root.path().join("ready");
    let first = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Ok(name) = fs::read_to_string(&ready) {
                break name;
            }
            assert!(child.try_wait().unwrap().is_none());
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    child.kill().await.unwrap();
    assert!(!child.wait().await.unwrap().success());
    let admin = session(&url, None).await;
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let idle: bool = admin
                .query("SELECT NOT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = $1)")
                .bind(&first)
                .scalar::<bool>()
                .await
                .unwrap()
                .unwrap();
            if idle {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(run_slot(root.path(), &url, MIGRATIONS).await, first);
    assert_seed_calls(root.path(), 1);
    cleanup(&url, &first).await;
}

#[tokio::test]
async fn rejects_changed_database_identity_without_modifying_its_rows() {
    let Some(url) = postgres_url() else { return };
    let root = tempfile::tempdir().unwrap();
    let first = run_slot(root.path(), &url, MIGRATIONS).await;
    let admin = session(&url, None).await;
    let marker: String = admin.query("SELECT pg_catalog.shobj_description(oid, 'pg_database') FROM pg_database WHERE datname = $1").bind(&first).scalar::<String>().await.unwrap().unwrap();
    assert!(marker.len() == 32 && marker.bytes().all(|byte| byte.is_ascii_hexdigit()));
    admin
        .unprepared(&format!("COMMENT ON DATABASE \"{first}\" IS 'changed'"))
        .await
        .unwrap();
    let mut app = fixture(root.path(), &url, MIGRATIONS).create();
    let failure = app.boot().await.unwrap_err();
    let mut source: Option<&dyn std::error::Error> = Some(&failure);
    let mut identity_error = false;
    while let Some(error) = source {
        if error.to_string().contains("所有权标记已改变") {
            identity_error = true;
            break;
        }
        source = error.source();
    }
    assert!(identity_error, "{failure:?}");
    drop(app);
    let raw = session(&url, Some(&first)).await;
    assert_eq!(
        raw.query("SELECT count(*) FROM slot_items")
            .scalar::<i64>()
            .await
            .unwrap()
            .unwrap(),
        1
    );
    raw.close().await;
    assert_seed_calls(root.path(), 1);
    admin
        .unprepared(&format!("COMMENT ON DATABASE \"{first}\" IS '{marker}'"))
        .await
        .unwrap();
    assert_eq!(run_slot(root.path(), &url, MIGRATIONS).await, first);
    cleanup(&url, &first).await;
}
