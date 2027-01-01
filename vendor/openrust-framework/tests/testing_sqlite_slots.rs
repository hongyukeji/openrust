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
        Connection, DatabaseFuture, DatabaseManager, DatabaseResult, Value,
        migrations::{Migration, MigrationContext, MigrationEntry},
    },
    foundation::configuration::ApplicationBuilder,
    http::HttpFuture,
    support::{
        ProviderResult, ServiceProvider,
        facades::{App, Db, Facade as _},
    },
    testing::__with_application,
};
use serde_json::json;

struct ItemMigration;

impl Migration for ItemMigration {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async {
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
        Box::pin(async {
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
static CHANGED_BUILD: &[MigrationEntry] = &[MIGRATION.__with_build(0)];

#[openrust::database::seeder]
async fn seeds_slot_items() -> ProviderResult {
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

fn fixture(root: &Path, migrations: &'static [MigrationEntry]) -> ApplicationBuilder {
    Application::configure_at(root.to_path_buf())
        .replace_env(Env::from_iter([("APP_ENV", "testing")]))
        .with_config(|_, _| {
            Ok([
                ("app".into(), json!({"env":"testing","locale":"en"})),
                (
                    "database".into(),
                    json!({"default":"slot","connections":{"slot":{
                        "driver":"sqlite","database":"source.sqlite"
                    }}}),
                ),
            ]
            .into())
        })
        .with_migrations(migrations)
        .refresh_database()
        .seed_once(seeds_slot_items)
}

fn connection(app: &Application) -> Connection {
    let connection = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    assert!(connection.uses_native_driver());
    connection
}

async fn observe_slot(
    root: &Path,
    migrations: &'static [MigrationEntry],
    expected_schema: Option<&str>,
) -> PathBuf {
    observe_configured_slot(fixture(root, migrations), expected_schema).await
}

async fn observe_configured_slot(
    builder: ApplicationBuilder,
    expected_schema: Option<&str>,
) -> PathBuf {
    let app = builder.create();
    __with_application(app, "test_sqlite_slot", async |app| {
        let database = connection(&app);
        assert_eq!(
            database
                .table("slot_items")
                .count_column("*")
                .await
                .unwrap(),
            1
        );
        let schema = database
            .get_schema_builder()
            .has_table("slot_schema_version")
            .await
            .unwrap();
        assert_eq!(schema, expected_schema.is_some());
        if let Some(version) = expected_schema {
            assert_eq!(
                database
                    .table("slot_schema_version")
                    .value_untyped("label")
                    .await
                    .unwrap(),
                Value::Text(version.to_owned())
            );
        }
        database
            .statement("INSERT INTO slot_items (id) VALUES (2)", &[])
            .await
            .unwrap();
        PathBuf::from(database.get_database_name())
    })
    .await
}

fn seed_calls(root: &Path) -> usize {
    fs::read_to_string(root.join("seed-calls"))
        .unwrap()
        .lines()
        .count()
}

fn schema_sql(version: &str) -> String {
    format!(
        "CREATE TABLE slot_schema_version (label TEXT);\nINSERT INTO slot_schema_version VALUES ('{version}');\n"
    )
}

#[tokio::test]
async fn reuses_slots_and_rebuilds_when_a_snapshot_or_migration_build_changes() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source.sqlite");
    fs::write(&source, b"unmodified application file").unwrap();
    let snapshot_dir = root.path().join("database/schema");
    fs::create_dir_all(&snapshot_dir).unwrap();
    let snapshot = snapshot_dir.join("slot-schema.sql");
    fs::write(&snapshot, schema_sql("initial")).unwrap();

    let first = observe_slot(root.path(), MIGRATIONS, Some("initial")).await;
    assert!(first.is_file());
    assert_ne!(first, source);
    assert_eq!(
        observe_slot(root.path(), MIGRATIONS, Some("initial")).await,
        first
    );
    assert_eq!(seed_calls(root.path()), 1);

    {
        let raw = rusqlite::Connection::open_with_flags(
            &first,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
        )
        .unwrap();
        raw.execute_batch(
            "DELETE FROM __test_database_refresh; INSERT INTO slot_items (id) VALUES (99);",
        )
        .unwrap();
    }
    assert_eq!(
        observe_slot(root.path(), MIGRATIONS, Some("initial")).await,
        first
    );
    assert_eq!(seed_calls(root.path()), 2);

    fs::write(&snapshot, schema_sql("updated")).unwrap();
    assert_eq!(
        observe_slot(root.path(), MIGRATIONS, Some("updated")).await,
        first
    );
    assert_eq!(seed_calls(root.path()), 3);

    assert_eq!(
        observe_slot(root.path(), CHANGED_BUILD, Some("updated")).await,
        first
    );
    assert_eq!(seed_calls(root.path()), 4);

    fs::remove_file(snapshot).unwrap();
    assert_eq!(observe_slot(root.path(), CHANGED_BUILD, None).await, first);
    assert_eq!(seed_calls(root.path()), 5);
    for (entries, seeds) in [(CHANGED_BUILD, 5), (MIGRATIONS, 6), (MIGRATIONS, 6)] {
        let builder = fixture(root.path(), &[]).with_services(move |services| {
            services.migrations().add(entries);
        });
        assert_eq!(observe_configured_slot(builder, None).await, first);
        assert_eq!(seed_calls(root.path()), seeds);
    }
    assert_eq!(fs::read(&source).unwrap(), b"unmodified application file");
    fs::remove_dir_all(first.parent().unwrap()).unwrap();
}

#[tokio::test]
async fn simultaneous_applications_hold_different_slots() {
    let root = tempfile::tempdir().unwrap();
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let run = || {
        let barrier = barrier.clone();
        let app = fixture(root.path(), MIGRATIONS).create();
        __with_application(app, "parallel_sqlite_slot", async move |app| {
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
            PathBuf::from(database.get_database_name())
        })
    };
    let (first, second) =
        tokio::time::timeout(Duration::from_secs(5), async { tokio::join!(run(), run()) })
            .await
            .unwrap();
    assert_ne!(first, second);
    assert_eq!(first.parent(), second.parent());
    assert_eq!(seed_calls(root.path()), 2);
    fs::remove_dir_all(first.parent().unwrap()).unwrap();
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
async fn preserves_an_already_resolved_private_connection() {
    let root = tempfile::tempdir().unwrap();
    let app = fixture(root.path(), MIGRATIONS)
        .with_providers(vec![Box::new(ResolvesConnectionEarly)])
        .create();
    let path = __with_application(app, "resolved_sqlite", async |app| {
        let database = connection(&app);
        assert_eq!(
            database
                .table("slot_items")
                .count_column("*")
                .await
                .unwrap(),
            1
        );
        PathBuf::from(database.get_database_name())
    })
    .await;
    assert!(!path.exists());
}

#[tokio::test]
async fn a_dropped_application_cannot_offer_a_slot_with_unverified_connections() {
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(root.path(), MIGRATIONS).create();
    app.boot().await.unwrap();
    let connection = connection(&app);
    let first = PathBuf::from(connection.get_database_name());
    drop(app);

    let second = observe_slot(root.path(), MIGRATIONS, None).await;
    assert_ne!(first, second);
    assert_eq!(first.parent(), second.parent());
    assert!(first.with_extension("blocked").is_file());

    connection.close().await;
    fs::remove_dir_all(second.parent().unwrap()).unwrap();
}

#[tokio::test]
async fn a_killed_test_releases_the_slot_and_rolls_back_its_writes() {
    const CHILD_ROOT: &str = "SQLITE_SLOT_CHILD_ROOT";
    if let Some(root) = std::env::var_os(CHILD_ROOT).map(PathBuf::from) {
        let app = fixture(&root, MIGRATIONS).create();
        __with_application(app, "terminated_sqlite_slot", async |app| {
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
        .arg("a_killed_test_releases_the_slot_and_rolls_back_its_writes")
        .env(CHILD_ROOT, root.path())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let ready = root.path().join("ready");
    let first = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(path) = fs::read_to_string(&ready)
                && !path.is_empty()
            {
                break PathBuf::from(path);
            }
            assert!(
                child.try_wait().unwrap().is_none(),
                "测试子进程在写入就绪文件前退出"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    child.kill().await.unwrap();
    assert!(!child.wait().await.unwrap().success());
    assert_eq!(observe_slot(root.path(), MIGRATIONS, None).await, first);
    assert_eq!(seed_calls(root.path()), 1);
    fs::remove_dir_all(first.parent().unwrap()).unwrap();
}
