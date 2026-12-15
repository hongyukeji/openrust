use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use openrust::{
    Application,
    config::Env,
    contracts::{container::Container as _, foundation::Application as _},
    database::{
        Connection, DatabaseFuture, DatabaseManager, DatabaseResult,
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
use sqlx::{Connection as _, MySqlConnection, mysql::MySqlConnectOptions};

struct ItemMigration;

impl Migration for ItemMigration {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .statement("CREATE TABLE slot_items (id INTEGER PRIMARY KEY)", &[])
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
        .statement("INSERT INTO slot_items (id) VALUES (1)", &[])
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
    let native = std::env::var("DB_MYSQL_NATIVE_DRIVER").as_deref() == Ok("true");
    Application::configure(root.to_path_buf())
        .replace_env(Env::from_iter([
            ("APP_ENV", "testing"),
            ("TEST_DATABASE_URL", url),
            (
                "DB_MYSQL_NATIVE_DRIVER",
                if native { "true" } else { "false" },
            ),
        ]))
        .with_config(|_, env| {
            Ok([
                ("app".into(), json!({"env":"testing","locale":"en"})),
                (
                    "database".into(),
                    json!({"default":"slot","connections":{"slot":{
                        "driver":"mysql",
                        "url":env.get_utf8("TEST_DATABASE_URL")?,
                        "native_driver":env.get_utf8("DB_MYSQL_NATIVE_DRIVER")? == Some("true")
                    }}}),
                ),
            ]
            .into())
        })
        .with_routing(Routing::default().routes(|router: &mut Router| {
            router.get("/items", || async {
                Ok::<_, HttpError>(Json(
                    Db::connection(None)?
                        .table("slot_items")
                        .count_column("*")
                        .await?,
                ))
            })?;
            Ok(())
        }))
        .with_migrations(migrations)
        .refresh_database()
        .seed_once(seed_items)
}

fn mysql_url() -> Option<String> {
    let url = std::env::var("TEST_MYSQL_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_MYSQL").is_none());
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
    __with_application(
        fixture(root, url, migrations).create().unwrap(),
        "mysql_slot",
        async |app| {
            MakesHttpRequests::get(&app, "/items")
                .await
                .assert_json_exact(1);
            let db = connection(&app);
            assert_eq!(
                db.typed::<sqlx::MySql>().is_err(),
                std::env::var("DB_MYSQL_NATIVE_DRIVER").as_deref() == Ok("true")
            );
            db.statement("INSERT INTO slot_items (id) VALUES (2)", &[])
                .await
                .unwrap();
            MakesHttpRequests::get(&app, "/items")
                .await
                .assert_json_exact(2);
            db.get_database_name().to_owned()
        },
    )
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

async fn raw_slot(url: &str, database: &str) -> MySqlConnection {
    let options = url
        .parse::<MySqlConnectOptions>()
        .unwrap()
        .database(database);
    MySqlConnection::connect_with(&options).await.unwrap()
}

async fn cleanup(url: &str, database: &str) {
    assert!(database.strip_prefix("test_db_").is_some_and(|suffix| {
        suffix.len() == 32 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
    }));
    let mut admin = MySqlConnection::connect(url).await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("DROP DATABASE `{database}`")))
        .execute(&mut admin)
        .await
        .unwrap();
}

#[tokio::test]
async fn reuses_mysql_and_rebuilds_after_implicit_commit_or_changed_build() {
    let Some(url) = mysql_url() else { return };
    let root = tempfile::tempdir().unwrap();
    let first = run_slot(root.path(), &url, MIGRATIONS).await;
    assert_eq!(run_slot(root.path(), &url, MIGRATIONS).await, first);
    assert_seed_calls(root.path(), 1);

    let app = fixture(root.path(), &url, MIGRATIONS).create().unwrap();
    __with_application(app, "mysql_implicit_commit", async |app| {
        let database = connection(&app);
        assert_eq!(database.get_database_name(), first);
        database
            .statement("INSERT INTO slot_items (id) VALUES (99)", &[])
            .await
            .unwrap();
        let error = database
            .statement("CREATE TABLE committed_ddl (id INTEGER PRIMARY KEY)", &[])
            .await
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("requires a prepared transactional statement")
        );
    })
    .await;
    let mut raw = raw_slot(&url, &first).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT CAST(COUNT(*) AS SIGNED) FROM slot_items")
            .fetch_one(&mut raw)
            .await
            .unwrap(),
        1,
    );
    // 使用独立驱动会话模拟外部操作在隐式提交时留下的真实槽位状态。
    sqlx::raw_sql("START TRANSACTION; DELETE FROM __test_database_refresh; INSERT INTO slot_items (id) VALUES (99); CREATE TABLE committed_ddl (id INTEGER PRIMARY KEY); ROLLBACK")
        .execute(&mut raw).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT CAST(COUNT(*) AS SIGNED) FROM slot_items")
            .fetch_one(&mut raw)
            .await
            .unwrap(),
        2,
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) FROM __test_database_refresh"
        )
        .fetch_one(&mut raw)
        .await
        .unwrap(),
        0,
    );
    raw.close().await.unwrap();
    assert_eq!(run_slot(root.path(), &url, MIGRATIONS).await, first);
    let mut raw = raw_slot(&url, &first).await;
    let ddl_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = 'committed_ddl')",
    ).fetch_one(&mut raw).await.unwrap();
    assert!(!ddl_exists);
    raw.close().await.unwrap();
    assert_seed_calls(root.path(), 2);
    assert_eq!(run_slot(root.path(), &url, CHANGED).await, first);
    assert_seed_calls(root.path(), 3);
    cleanup(&url, &first).await;
}

#[tokio::test]
async fn simultaneous_and_externally_busy_slots_are_not_reassigned() {
    let Some(url) = mysql_url() else { return };
    let root = tempfile::tempdir().unwrap();
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let run = || {
        let barrier = barrier.clone();
        let app = fixture(root.path(), &url, MIGRATIONS).create().unwrap();
        __with_application(app, "parallel_mysql_slot", async move |app| {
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
    let mut external = raw_slot(&url, &first).await;
    let next = run_slot(root.path(), &url, MIGRATIONS).await;
    assert_ne!(next, first);
    assert!([&left, &right].contains(&&next));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT CAST(COUNT(*) AS SIGNED) FROM slot_items")
            .fetch_one(&mut external)
            .await
            .unwrap(),
        1
    );
    external.close().await.unwrap();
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
    let Some(url) = mysql_url() else { return };
    let root = tempfile::tempdir().unwrap();
    let app = fixture(root.path(), &url, MIGRATIONS)
        .with_providers(vec![Box::new(ResolvesConnectionEarly)])
        .create()
        .unwrap();
    let name = __with_application(app, "resolved_mysql", async |app| {
        MakesHttpRequests::get(&app, "/items")
            .await
            .assert_json_exact(1);
        connection(&app).get_database_name().to_owned()
    })
    .await;
    let mut admin = MySqlConnection::connect(&url).await.unwrap();
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.SCHEMATA WHERE SCHEMA_NAME = ?)",
    )
    .bind(name)
    .fetch_one(&mut admin)
    .await
    .unwrap();
    assert!(!exists);
}

#[tokio::test]
async fn killed_process_rolls_back_and_releases_mysql_slot() {
    let Some(url) = mysql_url() else { return };
    const CHILD_ROOT: &str = "MYSQL_SLOT_CHILD_ROOT";
    if let Some(root) = std::env::var_os(CHILD_ROOT).map(PathBuf::from) {
        let app = fixture(&root, &url, MIGRATIONS).create().unwrap();
        __with_application(app, "terminated_mysql_slot", async |app| {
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
        .arg("killed_process_rolls_back_and_releases_mysql_slot")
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
    let mut admin = MySqlConnection::connect(&url).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let idle: bool = sqlx::query_scalar(
                "SELECT NOT EXISTS (SELECT 1 FROM performance_schema.threads WHERE TYPE = 'FOREGROUND' AND PROCESSLIST_DB = ?)",
            )
            .bind(&first)
            .fetch_one(&mut admin)
            .await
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
    let Some(url) = mysql_url() else { return };
    let root = tempfile::tempdir().unwrap();
    let first = run_slot(root.path(), &url, MIGRATIONS).await;
    let mut admin = MySqlConnection::connect(&url).await.unwrap();
    let marker: String = sqlx::query_scalar(
        "SELECT ROUTINE_COMMENT FROM information_schema.ROUTINES WHERE ROUTINE_SCHEMA = ? AND ROUTINE_NAME = 'fixture_owner'",
    ).bind(&first).fetch_one(&mut admin).await.unwrap();
    assert!(marker.len() == 32 && marker.bytes().all(|byte| byte.is_ascii_hexdigit()));
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "ALTER PROCEDURE `{first}`.`fixture_owner` COMMENT 'changed'"
    )))
    .execute(&mut admin)
    .await
    .unwrap();
    let mut app = fixture(root.path(), &url, MIGRATIONS).create().unwrap();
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
    let mut raw = raw_slot(&url, &first).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT CAST(COUNT(*) AS SIGNED) FROM slot_items")
            .fetch_one(&mut raw)
            .await
            .unwrap(),
        1
    );
    raw.close().await.unwrap();
    assert_seed_calls(root.path(), 1);
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "ALTER PROCEDURE `{first}`.`fixture_owner` COMMENT '{marker}'"
    )))
    .execute(&mut admin)
    .await
    .unwrap();
    assert_eq!(run_slot(root.path(), &url, MIGRATIONS).await, first);
    cleanup(&url, &first).await;
}
