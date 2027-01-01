use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use openrust::{
    config::Repository,
    database::{
        DatabaseError, DatabaseFuture, DatabaseManager, DatabaseResult,
        migrations::{
            Migration, MigrationContext, MigrationEntry, MigrationRegistry, Migrator,
            RollbackOptions, RunOptions,
        },
    },
};
use serde_json::json;

fn migration_fixture_locale() -> (String, serde_json::Value) {
    (
        "app".into(),
        json!({"env":"testing","locale":"en","fallback_locale":"en"}),
    )
}

mod connection_migration {
    use super::{AtomicBool, DatabaseError, DatabaseResult, Ordering};
    use openrust::database::Connection;

    pub static FAIL: AtomicBool = AtomicBool::new(false);

    async fn migrate(connection: &Connection) -> DatabaseResult<()> {
        connection
            .statement(
                "CREATE TABLE IF NOT EXISTS connection_step (id BIGINT)",
                &[],
            )
            .await?;
        connection
            .scalar("SELECT COUNT(*) FROM connection_step", &[])
            .await?;
        if connection.get_driver_name() == "pgsql" {
            connection
                .statement(
                    "CREATE INDEX CONCURRENTLY IF NOT EXISTS connection_step_id ON connection_step (id)",
                    &[],
                )
                .await?;
        }
        if !connection.pretending() && FAIL.swap(false, Ordering::SeqCst) {
            return Err(DatabaseError::InvalidMigration("连接迁移测试失败"));
        }
        Ok(())
    }

    async fn rollback(connection: &Connection) -> DatabaseResult<()> {
        connection
            .get_schema_builder()
            .drop_if_exists("connection_step")
            .await
    }

    openrust::migration!(connection migrate, rollback);
}

#[tokio::test]
#[ignore = "在本机独占 PostgreSQL 临时实例上验证 Artisan 建库"]
async fn artisan_postgres_creation_prompts_before_migrating() {
    check_artisan_creation::<false>().await;
}

#[tokio::test]
#[ignore = "在本机独占 MySQL 临时实例上验证 Artisan 建库"]
async fn artisan_mysql_creation_prompts_before_migrating() {
    check_artisan_creation::<true>().await;
}

async fn check_artisan_creation<const MYSQL: bool>() {
    use openrust::testing::MakesConsoleRequests;

    let mut app = openrust::testing::TestApp::create(|builder| {
        builder.with_config(|_, _| {
            let (driver, user, prefix) = if MYSQL {
                ("mysql", "root", "TEST_MYSQL_CREATION")
            } else {
                ("pgsql", "postgres", "TEST_POSTGRES_CREATION")
            };
            let port: u16 = std::env::var(format!("{prefix}_PORT"))
                .unwrap()
                .parse()
                .unwrap();
            let password = std::env::var(format!("{prefix}_PASSWORD")).unwrap();
            let settings = |database: &str| {
                let mut config = json!({
                    "driver": driver, "database": database, "host": "127.0.0.1",
                    "port": port, "username": user, "password": password
                });
                if MYSQL {
                    config["ssl_mode"] = json!("required");
                } else {
                    config["sslmode"] = json!("disable");
                }
                config
            };
            Ok(BTreeMap::from([
                migration_fixture_locale(),
                (
                    "database".into(),
                    json!({
                        "default":"primary",
                        "connections":{
                            "primary":settings("test_artisan_creation"),
                            "forced":settings("test_artisan_forced")
                        },
                        "migrations":{"table":"artisan_history"}
                    }),
                ),
            ]))
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    let app = app.app();
    app.command("migrate -n")
        .await
        .assert_failed()
        .assert_error_output_contains("--force");
    app.command("migrate")
        .expects_confirmation("Would you like to create it?", false)
        .await
        .assert_exit_code(1)
        .assert_error_output_contains(
            "Database `test_artisan_creation` doesn't exist on connection `primary`.",
        )
        .assert_error_output_contains("Command cancelled.");
    app.command("migrate")
        .expects_confirmation("Would you like to create it?", true)
        .await
        .assert_successful()
        .assert_error_output_contains("Database `test_artisan_creation` created.");
    app.command("migrate --database=forced -n --force")
        .await
        .assert_successful();
    let manager = app.make::<DatabaseManager>().await.unwrap();
    for name in ["primary", "forced"] {
        let db = manager.connection(Some(name)).unwrap();
        assert!(db.uses_native_driver());
        assert_eq!(
            db.table("artisan_history").count_column("*").await.unwrap(),
            0
        );
    }
}

#[tokio::test]
async fn artisan_runs_connection_migrations_in_autocommit_and_previews_both_directions() {
    static CONNECTION_ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_connection_step.rs",
        &connection_migration::Definition,
    )];
    let mut app = openrust::testing::TestApp::create(|builder| {
        builder
            .with_config(|root, _| {
                let read_database = root.join("migration-read.sqlite");
                std::fs::write(&read_database, []).unwrap();
                let mut connections = serde_json::Map::from_iter([(
                    "sqlite".into(),
                    json!({
                        "driver":"sqlite", "database":":memory:", "max_connections":1,
                        "read":{"database":read_database}, "sticky":false
                    }),
                )]);
                for (name, var, required) in [
                    (
                        "pgsql",
                        "TEST_CONNECTION_MIGRATION_POSTGRES_URL",
                        "REQUIRE_POSTGRES",
                    ),
                    (
                        "mysql",
                        "TEST_CONNECTION_MIGRATION_MYSQL_URL",
                        "REQUIRE_MYSQL",
                    ),
                ] {
                    match std::env::var(var) {
                        Ok(url) => {
                            connections.insert(name.into(), json!({"url":url}));
                        }
                        Err(_) => assert!(std::env::var_os(required).is_none(), "{var}"),
                    }
                }
                Ok(BTreeMap::from([
                    migration_fixture_locale(),
                    (
                        "database".into(),
                        json!({
                            "default": "sqlite",
                            "connections": connections,
                            "migrations": {"table":"connection_migration_history"}
                        }),
                    ),
                ]))
            })
            .with_migrations(CONNECTION_ENTRIES)
    })
    .unwrap();
    app.boot().await.unwrap();
    let manager = app.app().make::<DatabaseManager>().await.unwrap();
    for name in ["sqlite", "pgsql", "mysql"] {
        if name != "sqlite"
            && std::env::var_os(if name == "pgsql" {
                "TEST_CONNECTION_MIGRATION_POSTGRES_URL"
            } else {
                "TEST_CONNECTION_MIGRATION_MYSQL_URL"
            })
            .is_none()
        {
            continue;
        }
        let connection = manager.connection(Some(name)).unwrap();
        let preview = app
            .artisan(["migrate", "--database", name, "--pretend"])
            .await;
        preview.assert_successful();
        assert!(
            preview
                .stdout
                .contains("CREATE TABLE IF NOT EXISTS connection_step")
        );
        if name == "pgsql" {
            assert!(preview.stdout.contains("CREATE INDEX CONCURRENTLY"));
        }
        assert!(
            !connection
                .get_schema_builder()
                .has_table("connection_step")
                .await
                .unwrap()
        );

        connection_migration::FAIL.store(true, Ordering::SeqCst);
        app.artisan(["migrate", "--database", name])
            .await
            .assert_exit_code(1);
        assert!(
            connection
                .get_schema_builder()
                .has_table("connection_step")
                .await
                .unwrap()
        );
        assert_eq!(
            connection
                .table("connection_migration_history")
                .use_write_pdo()
                .count_column("*")
                .await
                .unwrap(),
            0
        );
        app.artisan(["migrate", "--database", name])
            .await
            .assert_successful();
        assert_eq!(
            connection
                .table("connection_migration_history")
                .use_write_pdo()
                .count_column("*")
                .await
                .unwrap(),
            1
        );
        let preview = app
            .artisan(["migrate:rollback", "--database", name, "--pretend"])
            .await;
        preview.assert_successful();
        assert!(
            preview
                .stdout
                .to_ascii_lowercase()
                .contains("drop table if exists")
        );
        assert!(
            connection
                .get_schema_builder()
                .has_table("connection_step")
                .await
                .unwrap()
        );
        app.artisan(["migrate:rollback", "--database", name])
            .await
            .assert_successful();
        assert!(
            !connection
                .get_schema_builder()
                .has_table("connection_step")
                .await
                .unwrap()
        );
        assert_eq!(
            connection
                .table("connection_migration_history")
                .use_write_pdo()
                .count_column("*")
                .await
                .unwrap(),
            0
        );
    }
}

#[tokio::test]
async fn migrate_reports_an_invalid_locale_before_creating_the_repository() {
    let mut app = openrust::testing::TestApp::create(|builder| {
        builder.with_config(|root, _| {
            let path = root.join("migrations.sqlite");
            std::fs::write(&path, []).unwrap();
            Ok(BTreeMap::from([
                ("app".into(), json!({"env":"testing","locale":"en_US","fallback_locale":"en"})),
                ("database".into(), json!({"default":"test","connections":{"test":{"driver":"sqlite","database":path}}})),
            ]))
        })
    })
    .unwrap();

    let command = app.artisan(["migrate", "--force"]).await;
    command.assert_exit_code(1);
    assert!(command.stderr.contains("BCP 47"), "{}", command.stderr);
    let db = app.app().make::<DatabaseManager>().await.unwrap();
    assert!(
        !db.connection(None)
            .unwrap()
            .get_schema_builder()
            .has_table("migrations")
            .await
            .unwrap()
    );
}

struct Definition {
    name: &'static str,
    fail: AtomicBool,
    skip: bool,
}

impl Migration for Definition {
    fn should_run<'a>(
        &'a self,
        _: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<bool>> {
        Box::pin(async { Ok(!self.skip) })
    }

    fn up<'a>(
        &'a self,
        connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async {
            if self.fail.swap(false, Ordering::SeqCst) {
                return Err(DatabaseError::InvalidMigration("test failure"));
            }
            connection
                .get_schema_builder()
                .create(self.name, |table| {
                    table.id();
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async { connection.get_schema_builder().drop(self.name).await })
    }
}

static FIRST: Definition = Definition {
    name: "first",
    fail: AtomicBool::new(false),
    skip: false,
};
static SECOND: Definition = Definition {
    name: "second",
    fail: AtomicBool::new(true),
    skip: false,
};
static THIRD: Definition = Definition {
    name: "third",
    fail: AtomicBool::new(false),
    skip: false,
};
static SKIP: Definition = Definition {
    name: "skipped",
    fail: AtomicBool::new(false),
    skip: true,
};
static ENTRIES: &[MigrationEntry] = &[
    MigrationEntry::new("database/migrations/0002_second.rs", &SECOND),
    MigrationEntry::new("database/migrations/0001_first.rs", &FIRST),
    MigrationEntry::new("database/migrations/0003_third.rs", &THIRD),
    MigrationEntry::new("database/migrations/0004_skipped.rs", &SKIP),
];

#[tokio::test]
async fn registrar_migrations_share_the_ledger_and_override_publishable_packages() {
    use openrust::{
        Application,
        db::Migrations,
        http::HttpFuture,
        support::{ProviderResult, ServiceProvider},
        testing::TestApp,
    };

    const fn table(name: &'static str) -> Definition {
        Definition {
            name,
            fail: AtomicBool::new(false),
            skip: false,
        }
    }
    static BASE: Definition = table("registrar_base");
    static CUSTOM: Definition = table("registrar_custom");
    static ORIGINAL: Definition = table("registrar_original");
    static APP: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0100_base.rs",
        &BASE,
    )];
    static EXTENSION: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0200_custom.rs",
        &CUSTOM,
    )];
    const PATH: &str = "package/migrations/0200_custom.rs";
    static PACKAGE: &[MigrationEntry] = &[MigrationEntry::new(PATH, &ORIGINAL)];

    struct Publishable;
    impl ServiceProvider for Publishable {
        fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
            self.load_migrations_with_application_overrides(app, PACKAGE)
        }
    }
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                let mut connections = serde_json::Map::from_iter([(
                    "sqlite".into(),
                    json!({"driver":"sqlite","database":":memory:","max_connections":1}),
                )]);
                for (name, key) in [("mysql", "MYSQL"), ("pgsql", "POSTGRES")] {
                    match std::env::var(format!("TEST_MIGRATION_{key}_URL")) {
                        Ok(url) => {
                            connections.insert(name.into(), json!({"url": url}));
                        }
                        Err(_) => {
                            let required = format!("REQUIRE_MIGRATION_{key}");
                            assert!(std::env::var_os(required).is_none());
                        }
                    }
                }
                let database = json!({
                    "default": "sqlite",
                    "connections": connections,
                    "migrations": {"table": "registrar_history"}
                });
                Ok(BTreeMap::from([
                    migration_fixture_locale(),
                    ("database".into(), database),
                ]))
            })
            .with_migrations(APP)
            .with_services(|services| {
                let mut group = Migrations::default();
                group.add(EXTENSION);
                services.migrations().add(group);
            })
            .with_providers(vec![Box::new(Publishable)])
    })
    .unwrap();
    app.boot().await.unwrap();
    let migrator = app.app().make::<Migrator>().await.unwrap();
    let paths: Vec<_> = migrator
        .application_entries()
        .map(|entry| entry.path)
        .collect();
    assert_eq!(paths, [APP[0].path, EXTENSION[0].path]);
    let manager = app.app().make::<DatabaseManager>().await.unwrap();
    for (name, key) in [
        ("sqlite", None),
        ("mysql", Some("MYSQL")),
        ("pgsql", Some("POSTGRES")),
    ] {
        if key.is_some_and(|key| std::env::var_os(format!("TEST_MIGRATION_{key}_URL")).is_none()) {
            continue;
        }
        let db = manager.connection(Some(name)).unwrap();
        let mut schema = db.get_schema_builder();
        for table in ["registrar_history", BASE.name, CUSTOM.name, ORIGINAL.name] {
            assert!(!schema.has_table(table).await.unwrap(), "{name}.{table}");
        }
        app.artisan(["migrate", "--database", name, "--path", PATH])
            .await
            .assert_successful();
        assert!(schema.has_table(CUSTOM.name).await.unwrap());
        assert!(!schema.has_table(ORIGINAL.name).await.unwrap());
        assert!(!schema.has_table(BASE.name).await.unwrap());
        app.artisan(["migrate:status", "--database", name])
            .await
            .assert_successful()
            .expects_output("0100_base Pending")
            .expects_output("0200_custom [1] Ran");
        app.artisan(["migrate", "--database", name])
            .await
            .assert_successful();
        app.artisan(["migrate", "--database", name])
            .await
            .assert_successful();
        assert!(schema.has_table(BASE.name).await.unwrap());
        assert_eq!(
            db.table("registrar_history")
                .count_column("*")
                .await
                .unwrap(),
            2
        );
        app.artisan(["migrate:rollback", "--database", name])
            .await
            .assert_successful();
        assert!(!schema.has_table(BASE.name).await.unwrap());
        assert!(schema.has_table(CUSTOM.name).await.unwrap());
        app.artisan(["migrate:rollback", "--database", name, "--path", PATH])
            .await
            .assert_successful();
        assert!(!schema.has_table(CUSTOM.name).await.unwrap());
        assert_eq!(
            db.table("registrar_history")
                .count_column("*")
                .await
                .unwrap(),
            0
        );
        schema.drop("registrar_history").await.unwrap();
    }
}

struct TransactionProbe {
    table: &'static str,
    transactional: bool,
    fail_up: AtomicBool,
    fail_down: AtomicBool,
}

impl Migration for TransactionProbe {
    fn within_transaction(&self) -> bool {
        self.transactional
    }

    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create(self.table, |table| {
                    table.integer("id");
                })
                .await?;
            context
                .statement(
                    &format!("insert into {} (id) values (?)", self.table),
                    &[7.into()],
                )
                .await?;
            if self.fail_up.swap(false, Ordering::SeqCst) {
                return Err(DatabaseError::InvalidMigration(
                    "transaction probe up failure",
                ));
            }
            Ok(())
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context.get_schema_builder().drop(self.table).await?;
            if self.fail_down.swap(false, Ordering::SeqCst) {
                return Err(DatabaseError::InvalidMigration(
                    "transaction probe down failure",
                ));
            }
            Ok(())
        })
    }
}

static PG_ATOMIC: TransactionProbe = TransactionProbe {
    table: "migration_atomic_probe",
    transactional: true,
    fail_up: AtomicBool::new(true),
    fail_down: AtomicBool::new(true),
};
static PG_AUTOCOMMIT: TransactionProbe = TransactionProbe {
    table: "migration_autocommit_probe",
    transactional: false,
    fail_up: AtomicBool::new(true),
    fail_down: AtomicBool::new(false),
};
static PG_ENTRIES: &[MigrationEntry] = &[
    MigrationEntry::new("database/migrations/0001_atomic.rs", &PG_ATOMIC),
    MigrationEntry::new("database/migrations/0002_autocommit.rs", &PG_AUTOCOMMIT),
];

#[tokio::test]
async fn postgres_migration_transactions_roll_back_schema_and_data_before_updating_the_ledger() {
    let Ok(url) = std::env::var("TEST_MIGRATION_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_MIGRATION_POSTGRES").is_none());
        return;
    };
    assert_migration_transaction_rollback("pgsql", &url, PG_ENTRIES).await;
}

static SQL_SERVER_ATOMIC: TransactionProbe = TransactionProbe {
    table: "migration_atomic_probe",
    transactional: true,
    fail_up: AtomicBool::new(true),
    fail_down: AtomicBool::new(true),
};
static SQL_SERVER_AUTOCOMMIT: TransactionProbe = TransactionProbe {
    table: "migration_autocommit_probe",
    transactional: false,
    fail_up: AtomicBool::new(true),
    fail_down: AtomicBool::new(false),
};
static SQL_SERVER_ENTRIES: &[MigrationEntry] = &[
    MigrationEntry::new("database/migrations/0001_atomic.rs", &SQL_SERVER_ATOMIC),
    MigrationEntry::new(
        "database/migrations/0002_autocommit.rs",
        &SQL_SERVER_AUTOCOMMIT,
    ),
];

#[tokio::test]
async fn sql_server_migration_transactions_roll_back_schema_and_data_before_updating_the_ledger() {
    let Ok(url) = std::env::var("TEST_SQL_SERVER_URL") else {
        assert!(std::env::var_os("REQUIRE_SQL_SERVER").is_none());
        return;
    };
    assert_migration_transaction_rollback("sqlsrv", &url, SQL_SERVER_ENTRIES).await;
}

async fn assert_migration_transaction_rollback(
    connection: &str,
    url: &str,
    entries: &'static [MigrationEntry],
) {
    let root = tempfile::tempdir().unwrap();
    let manager = Arc::new(DatabaseManager::new(
        Arc::new(Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":connection,"connections":{(connection):{"url":url}}}),
        )]))),
        root.path(),
    ));
    let db = manager.connection(None).unwrap();
    let migrator = Migrator::new(
        manager,
        Arc::new(MigrationRegistry(entries)),
        "transaction_history".into(),
        root.path().to_path_buf(),
    );
    let mut schema = db.get_schema_builder();
    let atomic = [root.path().join(entries[0].path)];
    let autocommit = [root.path().join(entries[1].path)];

    let failed_up = migrator
        .run(None, &atomic, RunOptions::default())
        .await
        .err()
        .expect("atomic migration must fail");
    assert!(
        matches!(failed_up, DatabaseError::MigrationFailed { .. }),
        "{failed_up:?}"
    );
    assert!(!schema.has_table("migration_atomic_probe").await.unwrap());
    assert_eq!(
        db.table("transaction_history")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    migrator
        .run(None, &atomic, RunOptions::default())
        .await
        .unwrap();
    assert_eq!(
        db.table("migration_atomic_probe")
            .count_column("*")
            .await
            .unwrap(),
        1
    );

    assert!(matches!(
        migrator
            .rollback(None, &atomic, RollbackOptions::default())
            .await,
        Err(DatabaseError::MigrationFailed { .. })
    ));
    assert_eq!(
        db.table("migration_atomic_probe")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.table("transaction_history")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    migrator
        .rollback(None, &atomic, RollbackOptions::default())
        .await
        .unwrap();
    assert!(!schema.has_table("migration_atomic_probe").await.unwrap());

    assert!(matches!(
        migrator.run(None, &autocommit, RunOptions::default()).await,
        Err(DatabaseError::MigrationFailed { .. })
    ));
    assert_eq!(
        db.table("migration_autocommit_probe")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.table("transaction_history")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    schema.drop("migration_autocommit_probe").await.unwrap();
    schema.drop("transaction_history").await.unwrap();
}

#[tokio::test]
async fn mysql_migration_repository_projects_history_and_selects_the_latest_batch_on_the_writer() {
    use openrust::database::{
        events::QueryRole,
        migrations::{DatabaseMigrationRepository, MigrationRepositoryInterface},
    };

    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let mut reader = url::Url::parse(&url).unwrap();
    reader.set_path("/missing_ledger_replica");
    let manager = Arc::new(DatabaseManager::new(
        Arc::new(Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"mysql","connections":{"mysql":{
                "url":url, "read":{"url":reader.as_str()}, "prefix":"repo_"
            }}}),
        )]))),
        ".",
    ));
    let connection = manager.connection(None).unwrap();
    assert!(connection.select("select 1", &[]).await.is_err());
    let mut repository = DatabaseMigrationRepository::new(manager, None, "history");
    repository.create_repository().await.unwrap();
    assert!(repository.get_last().await.unwrap().is_empty());
    for (migration, batch) in [("alpha", 2), ("older", 1), ("zeta", 2)] {
        repository.log(migration, batch).await.unwrap();
    }

    connection.enable_query_log();
    let latest = repository.get_last().await.unwrap();
    assert_eq!(
        latest
            .iter()
            .map(|row| (row.migration.as_str(), row.batch))
            .collect::<Vec<_>>(),
        [("zeta", 2), ("alpha", 2)]
    );
    assert!(latest.iter().all(|row| row.id > 0));
    let history = repository.get_ran().await.unwrap();
    assert_eq!(history, ["older", "alpha", "zeta"]);
    let batches = repository.get_migration_batches().await.unwrap();
    assert_eq!(
        batches
            .iter()
            .map(|(name, batch)| (name.as_str(), *batch))
            .collect::<Vec<_>>(),
        [("older", 1), ("alpha", 2), ("zeta", 2)]
    );
    let log = connection.get_query_log();
    assert_eq!(log.len(), 3);
    assert!(
        log.iter()
            .all(|entry| entry.read_write_type == QueryRole::Write)
    );
    assert!(log[0].query.contains("`batch` = (select max(batch)"));
    assert!(
        log[1]
            .query
            .starts_with("select `migration` from `repo_history`")
    );
    assert!(
        log[2]
            .query
            .starts_with("select `migration`, `batch` from `repo_history`")
    );
}

#[tokio::test]
async fn mysql_artisan_excludes_named_pending_migrations_per_application() {
    use openrust::{
        contracts::{container::Container as _, foundation::Application as _},
        testing::TestApp,
    };

    if std::env::var_os("TEST_MYSQL_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    }
    const FIRST_PATH: &str = "database/migrations/0001_create_first.rs";
    static EXCLUSIONS: &[MigrationEntry] = &[
        MigrationEntry::new(FIRST_PATH, &FIRST),
        MigrationEntry::new("database/migrations/0002_create_third.rs", &THIRD),
    ];
    let create = || {
        TestApp::create(|builder| {
            builder
                .with_config(|_, _| {
                    let url = std::env::var("TEST_MYSQL_URL").unwrap();
                    Ok([
                        migration_fixture_locale(),
                        (
                            "database".into(),
                            json!({
                                "default": "mysql",
                                "connections": {"mysql": {"url": url, "prefix": "excluded_"}},
                                "migrations": {"table": "history"}
                            }),
                        ),
                    ]
                    .into())
                })
                .with_migrations(EXCLUSIONS)
        })
        .unwrap()
    };
    let mut app = create();
    app.boot().await.unwrap();
    let migrator = app.app().container().get::<Migrator>("migrator").unwrap();
    migrator.without_migrations(&[FIRST_PATH]);

    let planned = app.artisan(["migrate", "--pretend"]).await;
    planned.assert_successful();
    assert!(planned.stdout.contains("0002_create_third"));
    assert!(!planned.stdout.contains("0001_create_first"));
    let mut other = create();
    let independent = other
        .artisan(["migrate", "--pretend", "--path", FIRST_PATH])
        .await;
    independent.assert_successful();
    assert!(independent.stdout.contains("0001_create_first"));

    migrator.without_migrations(&["0001_create_first"]);
    let excluded = app.artisan(["migrate", "--path", FIRST_PATH]).await;
    excluded.assert_successful();
    assert!(excluded.stdout.contains("Nothing to migrate"));
    app.artisan(["migrate"])
        .await
        .assert_successful()
        .expects_output("0002_create_third DONE");
    app.artisan(["migrate:status"])
        .await
        .assert_successful()
        .expects_output("0001_create_first Pending")
        .expects_output("0002_create_third [1] Ran");
    migrator.without_migrations(&[]);
    app.artisan(["migrate", "--path", FIRST_PATH])
        .await
        .assert_successful()
        .expects_output("0001_create_first DONE");
    migrator.without_migrations(&["0001_create_first"]);
    app.artisan(["migrate:rollback", "--step=1"])
        .await
        .assert_successful()
        .expects_output("0001_create_first DONE");
    app.artisan(["migrate:status"])
        .await
        .assert_successful()
        .expects_output("0001_create_first Pending")
        .expects_output("0002_create_third [1] Ran");
}

#[tokio::test]
async fn mysql_artisan_status_distinguishes_initial_skips_from_pending() {
    use openrust::testing::TestApp;

    if std::env::var_os("TEST_MYSQL_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    }
    const FIRST_PATH: &str = "database/migrations/0001_initial_skip.rs";
    const SECOND_PATH: &str = "database/migrations/0002_ready.rs";
    static STATUS_ENTRIES: &[MigrationEntry] = &[
        MigrationEntry::new(FIRST_PATH, &SKIP),
        MigrationEntry::new(SECOND_PATH, &FIRST),
        MigrationEntry::new("database/migrations/0003_later_skip.rs", &SKIP),
    ];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                let url = std::env::var("TEST_MYSQL_URL").unwrap();
                Ok([
                    migration_fixture_locale(),
                    (
                        "database".into(),
                        json!({
                            "default": "mysql",
                            "connections": {"mysql": {"url": url, "prefix": "status_"}},
                            "migrations": {"table": "history"}
                        }),
                    ),
                ]
                .into())
            })
            .with_migrations(STATUS_ENTRIES)
    })
    .unwrap();

    app.artisan(["migrate:status", "--pending=17"])
        .await
        .assert_exit_code(1);
    app.artisan(["migrate:install"]).await.assert_exit_code(0);
    let status = app.artisan(["migrate:status"]).await;
    status
        .assert_exit_code(0)
        .expects_output("0001_initial_skip Skipped")
        .expects_output("0002_ready Pending")
        .expects_output("0003_later_skip Pending");
    let pending = app.artisan(["migrate:status", "--pending=17"]).await;
    pending
        .assert_exit_code(17)
        .expects_output("0002_ready Pending");
    assert!(!pending.stdout.contains("0001_initial_skip"));
    let filtered = app
        .artisan(["migrate:status", "--pending=17", "--path", FIRST_PATH])
        .await;
    filtered.assert_exit_code(0);
    assert!(filtered.stdout.contains("No pending migrations"));
    app.artisan(["migrate", "--path", SECOND_PATH])
        .await
        .assert_exit_code(0);
    app.artisan(["migrate:status"])
        .await
        .assert_exit_code(0)
        .expects_output("0002_ready [1] Ran")
        .expects_output("0003_later_skip Skipped");
    let finished = app.artisan(["migrate:status", "--pending=17"]).await;
    finished.assert_exit_code(0);
    assert!(finished.stdout.contains("No pending migrations"));
}

#[tokio::test]
async fn failed_migration_leaves_prior_batch_and_retry_is_serialized() {
    let manager = Arc::new(DatabaseManager::new(
        Arc::new(Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"memory","connections":{"memory":{"driver":"sqlite","database":":memory:"}}}),
        )]))),
        ".",
    ));
    let db = manager.connection(None).unwrap();
    let migrator = Migrator::new(
        manager,
        Arc::new(MigrationRegistry(ENTRIES)),
        "history".into(),
        ".".into(),
    );
    assert!(
        matches!(migrator.run(None, &[], RunOptions::default()).await, Err(DatabaseError::MigrationFailed { migration, .. }) if migration == "0002_second")
    );
    let batch = || db.table("history").order_by_column("migration", "asc");
    assert_eq!(
        batch().pluck_values("migration").await.unwrap(),
        ["0001_first".into()]
    );
    let options = || RunOptions {
        step: true,
        ..RunOptions::default()
    };
    let (one, two) = tokio::join!(
        migrator.run(None, &[], options()),
        migrator.run(None, &[], options())
    );
    let mut ran: Vec<_> = one
        .unwrap()
        .into_iter()
        .chain(two.unwrap())
        .filter(|result| result.name != "0004_skipped")
        .map(|result| result.name)
        .collect();
    ran.sort();
    assert_eq!(ran, ["0002_second", "0003_third"]);
    assert_eq!(
        batch().pluck_values("batch").await.unwrap(),
        [1.into(), 2.into(), 3.into()]
    );
    migrator
        .rollback(
            None,
            &[],
            RollbackOptions {
                batch: Some(2),
                ..RollbackOptions::default()
            },
        )
        .await
        .unwrap();
    assert!(!db.get_schema_builder().has_table("second").await.unwrap());
    assert!(db.get_schema_builder().has_table("third").await.unwrap());
    assert!(!db.get_schema_builder().has_table("skipped").await.unwrap());
    assert_eq!(
        batch().pluck_values("batch").await.unwrap(),
        [1.into(), 3.into()]
    );
}

#[tokio::test]
async fn destructive_migration_prohibition_is_local_to_the_application() {
    use openrust::{
        foundation::Application,
        http::HttpFuture,
        support::{ProviderResult, ServiceProvider, facades::Db},
        testing::TestApp,
    };

    struct ProhibitDestructiveCommands;

    impl ServiceProvider for ProhibitDestructiveCommands {
        fn boot(&mut self, _: &Application) -> HttpFuture<'_, ProviderResult> {
            Box::pin(async {
                Db::prohibit_destructive_commands(true)?;
                Ok(())
            })
        }
    }

    let create = |prohibit| {
        TestApp::create(|builder| {
            let builder =
                builder.with_config(|_, _| {
                    Ok([
                    ("app".into(), json!({"env":"testing","locale":"en","fallback_locale":"en"})),
                    (
                        "database".into(),
                        json!({
                            "default": "sqlite",
                            "connections": {"sqlite": {"driver": "sqlite", "database": ":memory:"}},
                        }),
                    ),
                ]
                .into())
                });
            if prohibit {
                builder.with_providers(vec![Box::new(ProhibitDestructiveCommands)])
            } else {
                builder
            }
        })
        .unwrap()
    };

    let mut protected = create(true);
    protected
        .artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let mut independent = create(false);
    independent
        .artisan(["migrate", "--force"])
        .await
        .assert_successful();
    for command in [
        "db:wipe",
        "migrate:fresh",
        "migrate:refresh",
        "migrate:reset",
        "migrate:rollback",
    ] {
        let result = protected.artisan([command, "--force"]).await;
        result.assert_exit_code(1);
        assert!(result.stdout.contains("This command is prohibited"));
    }
    independent
        .artisan(["db:wipe", "--force"])
        .await
        .assert_successful();
    protected
        .artisan(["migrate:status"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn mysql_artisan_dispatches_migration_and_schema_lifecycle_events() {
    use std::{path::Path, sync::Mutex};

    use openrust::{
        config::{ConfigError, Environment, Value},
        contracts::{
            database::events::MigrationEvent,
            events::{Event as EventPayload, Listener},
        },
        database::events::{
            DatabaseRefreshed, MigrationEnded, MigrationMethod, MigrationOptions, MigrationSkipped,
            MigrationStarted, MigrationsEnded, MigrationsPruned, MigrationsStarted,
            NoPendingMigrations, SchemaDumped, SchemaLoaded,
        },
        events::{Delivery, EventContext, EventFuture, EventResult, ListenerResponse},
        foundation::Application,
        http::HttpFuture,
        support::{
            ProviderResult, ServiceProvider,
            facades::{Db, Event},
        },
    };

    if std::env::var_os("TEST_MIGRATION_EVENTS").is_none() {
        return;
    }

    static FIRST: Definition = Definition {
        name: "events_first",
        fail: AtomicBool::new(false),
        skip: false,
    };
    static SECOND: Definition = Definition {
        name: "events_second",
        fail: AtomicBool::new(true),
        skip: false,
    };
    static SKIPPED: Definition = Definition {
        name: "events_skipped",
        fail: AtomicBool::new(false),
        skip: true,
    };
    const FIRST_PATH: &str = "database/migrations/0001_events_first.rs";
    static ENTRIES: &[MigrationEntry] = &[
        MigrationEntry::new(FIRST_PATH, &FIRST),
        MigrationEntry::new("database/migrations/0002_events_second.rs", &SECOND),
        MigrationEntry::new("database/migrations/0003_events_skipped.rs", &SKIPPED),
    ];

    fn config(_: &Path, _: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
        let mysql = std::env::var("TEST_MYSQL_URL").unwrap();
        Ok(BTreeMap::from([
            migration_fixture_locale(),
            (
                "database".into(),
                json!({
                    "default": "mysql", "connections": {"mysql":{"url":mysql}}, "migrations":{"table":"history"}
                }),
            ),
        ]))
    }

    #[derive(Clone)]
    struct Observer(Arc<Mutex<Vec<String>>>);

    impl ServiceProvider for Observer {
        fn boot(&mut self, _: &Application) -> HttpFuture<'_, ProviderResult> {
            Box::pin(async move {
                let listener = Arc::new(self.clone());
                for event in [
                    MigrationEvent::NAME,
                    SchemaDumped::NAME,
                    SchemaLoaded::NAME,
                    MigrationsPruned::NAME,
                ] {
                    Event::listen(event, listener.clone(), Delivery::Sync)?;
                }
                Ok(())
            })
        }
    }

    impl Listener for Observer {
        fn handle<'a>(
            &'a self,
            event: &'a dyn EventPayload,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                let receipt = match event.name() {
                    MigrationsStarted::NAME => {
                        let e = event.downcast_ref::<MigrationsStarted>().unwrap();
                        let pretend = match e.options {
                            MigrationOptions::Up(options) => options.pretend,
                            MigrationOptions::Down(options) => options.pretend,
                        };
                        format!("batch:start:{:?}:{pretend}", e.method)
                    }
                    MigrationsEnded::NAME => {
                        let e = event.downcast_ref::<MigrationsEnded>().unwrap();
                        format!("batch:end:{:?}", e.method)
                    }
                    MigrationStarted::NAME => {
                        let e = event.downcast_ref::<MigrationStarted>().unwrap();
                        let config = <openrust::support::facades::Config as openrust::support::facades::Facade>::get_facade_root().unwrap();
                        assert!(
                            e.migration
                                .get_connection(config.as_ref())
                                .unwrap()
                                .is_none()
                        );
                        format!("start:{:?}:{}", e.method, e.name)
                    }
                    MigrationEnded::NAME => {
                        let e = event.downcast_ref::<MigrationEnded>().unwrap();
                        let db = Db::connection(None).unwrap();
                        let found = db
                            .table("history")
                            .r#where("migration", "=", e.name.as_str())
                            .exists()
                            .await
                            .unwrap();
                        assert_eq!(found, e.method == MigrationMethod::Down);
                        format!("end:{:?}:{}", e.method, e.name)
                    }
                    MigrationSkipped::NAME => {
                        let e = event.downcast_ref::<MigrationSkipped>().unwrap();
                        format!("skip:{}", e.migration_name)
                    }
                    NoPendingMigrations::NAME => {
                        let e = event.downcast_ref::<NoPendingMigrations>().unwrap();
                        format!("empty:{:?}", e.method)
                    }
                    DatabaseRefreshed::NAME => {
                        let e = event.downcast_ref::<DatabaseRefreshed>().unwrap();
                        let db = Db::connection(None).unwrap();
                        assert_eq!(db.table("history").count_column("*").await.unwrap(), 2);
                        format!(
                            "refresh:{}:{}",
                            e.database.as_deref().unwrap_or("default"),
                            e.seeding
                        )
                    }
                    SchemaDumped::NAME => {
                        let e = event.downcast_ref::<SchemaDumped>().unwrap();
                        assert_eq!(e.connection.get_name(), "mysql");
                        assert!(e.path.is_file());
                        format!("dump:{}", e.connection_name)
                    }
                    SchemaLoaded::NAME => {
                        let e = event.downcast_ref::<SchemaLoaded>().unwrap();
                        assert_eq!(
                            e.connection
                                .table("history")
                                .count_column("*")
                                .await
                                .unwrap(),
                            2
                        );
                        assert!(e.path.is_file());
                        format!("load:{}", e.connection_name)
                    }
                    MigrationsPruned::NAME => {
                        let e = event.downcast_ref::<MigrationsPruned>().unwrap();
                        assert!(e.path.join("mod.rs").is_file());
                        assert!(!e.path.join("0001_events_first.rs").exists());
                        assert_eq!(e.connection.get_name(), "mysql");
                        format!("prune:{}", e.connection_name)
                    }
                    name => panic!("unexpected event {name}"),
                };
                self.0.lock().unwrap().push(receipt);
                Ok(None)
            })
        }
    }

    let root = tempfile::tempdir().unwrap();
    let received = Arc::new(Mutex::new(Vec::new()));
    let run = |args: &[&str]| {
        let application = Application::configure_at(root.path().to_owned())
            .with_config(config)
            .with_migrations(ENTRIES)
            .with_providers(vec![Box::new(Observer(received.clone()))])
            .create();
        let arguments: Vec<_> = args.iter().map(std::ffi::OsString::from).collect();
        async move { application.handle_command(&arguments).await.unwrap() }
    };
    let take = || std::mem::take(&mut *received.lock().unwrap());

    assert_eq!(
        run(&["migrate", "--pretend", "--path", FIRST_PATH]).await,
        0
    );
    assert_eq!(take(), ["batch:start:Up:true", "batch:end:Up"]);
    assert_eq!(run(&["migrate"]).await, 1);
    assert_eq!(
        take(),
        [
            "batch:start:Up:false",
            "start:Up:0001_events_first",
            "end:Up:0001_events_first",
            "start:Up:0002_events_second",
        ]
    );
    assert_eq!(run(&["migrate"]).await, 0);
    assert_eq!(
        take(),
        [
            "batch:start:Up:false",
            "start:Up:0002_events_second",
            "end:Up:0002_events_second",
            "skip:0003_events_skipped",
            "batch:end:Up",
        ]
    );
    assert_eq!(run(&["migrate", "--path", FIRST_PATH]).await, 0);
    assert_eq!(take(), ["empty:Up"]);

    let migrations = root.path().join("database/migrations");
    std::fs::create_dir_all(&migrations).unwrap();
    std::fs::write(root.path().join(FIRST_PATH), "fixture").unwrap();
    std::fs::write(migrations.join("mod.rs"), "fixture").unwrap();
    assert_eq!(run(&["schema:dump", "--prune"]).await, 0);
    assert_eq!(take(), ["dump:mysql", "prune:mysql"]);
    assert_eq!(run(&["migrate:rollback", "--pretend"]).await, 0);
    assert_eq!(take(), ["batch:start:Down:true", "batch:end:Down"]);
    assert_eq!(run(&["migrate:rollback", "--step=2"]).await, 0);
    assert_eq!(
        take(),
        [
            "batch:start:Down:false",
            "start:Down:0002_events_second",
            "end:Down:0002_events_second",
            "start:Down:0001_events_first",
            "end:Down:0001_events_first",
            "batch:end:Down",
        ]
    );
    assert_eq!(run(&["migrate:rollback"]).await, 0);
    assert_eq!(take(), ["empty:Down"]);

    assert_eq!(run(&["migrate", "--path", FIRST_PATH]).await, 0);
    assert_eq!(take(), ["load:mysql", "empty:Up"]);
    assert_eq!(
        run(&["migrate:fresh", "--database=mysql", "--path", FIRST_PATH]).await,
        0
    );
    assert_eq!(take(), ["load:mysql", "empty:Up", "refresh:mysql:false"]);
    assert_eq!(
        run(&[
            "migrate:refresh",
            "--path",
            FIRST_PATH,
            "--seeder=MissingSeeder"
        ])
        .await,
        1
    );
    assert_eq!(take().last().unwrap(), "refresh:default:true");
}

#[tokio::test]
#[ignore = "仅在独占的临时 MySQL 实例上验证快照拒绝"]
async fn legacy_snapshot_rejection_preserves_empty_ledger() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("database/schema");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("mysql-schema.sql"), "SELECT 1;").unwrap();
    let url = std::env::var("TEST_MYSQL_URL").unwrap();
    let manager = Arc::new(DatabaseManager::new(Arc::new(Repository::new([(
        "database".into(), json!({"default":"mysql","connections":{"fixture":{"url":url},"mysql":{"url":url,"native_driver":false}}})
    )].into())), root.path()));
    let db = manager.connection(Some("fixture")).unwrap();
    let migrator = Migrator::new(
        manager,
        Arc::new(MigrationRegistry(&[])),
        "snapshot_guard_history".into(),
        root.path().to_owned(),
    );
    db.unprepared("CREATE TABLE snapshot_guard_history (id INT PRIMARY KEY, migration VARCHAR(255), batch INT)").await.unwrap();
    assert!(matches!(
        migrator.run(None, &[], RunOptions::default()).await,
        Err(DatabaseError::InvalidConfiguration("native_driver"))
    ));
    assert_eq!(
        db.table("snapshot_guard_history")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    db.unprepared("DROP TABLE snapshot_guard_history")
        .await
        .unwrap();
}

#[tokio::test]
async fn compiled_schema_is_resolved_by_the_application_before_the_disk_snapshot() {
    use openrust::{
        contracts::{container::Container as _, foundation::Application as _},
        database::{SchemaDumps, Value},
        foundation::Application,
    };
    use std::{fs, path::Path};

    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("database/schema");
    fs::create_dir_all(&directory).unwrap();
    fs::File::create(root.path().join("state.sqlite")).unwrap();
    fs::write(
        directory.join("sqlite-schema.dump"),
        "CREATE TABLE compiled_snapshot (id INTEGER PRIMARY KEY, label TEXT NOT NULL);\n\
         INSERT INTO compiled_snapshot (id, label) VALUES (1, 'disk');",
    )
    .unwrap();

    let snapshot = openrust::database::schema!("tests/fixtures/schema-dumps");
    let file = snapshot
        .for_connection("sqlite", root.path())
        .unwrap()
        .unwrap();
    let logical_path = Path::new("database/schema/sqlite-schema.sql");
    assert_eq!(file.path, logical_path);
    assert_eq!(
        file.display_path(root.path()),
        logical_path.to_string_lossy()
    );
    assert_eq!(
        file.contents(),
        include_bytes!("fixtures/schema-dumps/sqlite-schema.sql")
    );

    let missing = openrust::database::schema!("tests/fixtures/absent-schema-dumps");
    let disk = missing
        .for_connection("sqlite", root.path())
        .unwrap()
        .unwrap();
    assert_eq!(disk.path, directory.join("sqlite-schema.dump"));
    assert!(
        missing
            .for_connection("missing", root.path())
            .unwrap()
            .is_none()
    );

    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(|base, _| {
            Ok(BTreeMap::from([
                migration_fixture_locale(),
                (
                    "database".into(),
                    json!({
                        "default": "sqlite",
                        "connections": {"sqlite": {
                            "driver": "sqlite",
                            "database": base.join("state.sqlite"),
                        }}
                    }),
                ),
            ]))
        })
        .with_schema(snapshot)
        .create();
    app.boot().await.unwrap();
    assert_eq!(
        app.container()
            .make::<SchemaDumps>()
            .unwrap()
            .for_connection("sqlite", root.path())
            .unwrap()
            .unwrap()
            .path,
        logical_path,
    );
    let migrator = app.container().make_async::<Migrator>().await.unwrap();
    assert!(
        migrator
            .run(None, &[], RunOptions::default())
            .await
            .unwrap()
            .is_empty()
    );

    let manager = app.container().make::<DatabaseManager>().unwrap();
    let rows = manager
        .connection(None)
        .unwrap()
        .select("SELECT label FROM compiled_snapshot", &[])
        .await
        .unwrap();
    assert_eq!(rows[0].get("label"), Some(&Value::Text("embedded".into())));
}
