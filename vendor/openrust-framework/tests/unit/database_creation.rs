use std::sync::Arc;

use serde_json::json;
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::TcpListener,
};

use super::{DatabaseCreation, DatabaseError, MissingDatabase, Pool, create_sqlite_database};
use crate::{config::Repository, database::DatabaseManager};

#[tokio::test]
async fn missing_database_rejects_legacy_writers_before_confirmation() {
    let root = tempfile::tempdir().unwrap();
    for (driver, missing) in [
        ("pgsql", MissingDatabase::Postgres),
        ("mysql", MissingDatabase::Mysql),
        ("mariadb", MissingDatabase::Mysql),
    ] {
        let manager = DatabaseManager::new(
            Arc::new(Repository::new(
                [(
                    "database".into(),
                    json!({"default":"main","connections":{"main":{
                        "driver":driver, "database":"missing_fixture", "native_driver":false
                    }}}),
                )]
                .into(),
            )),
            root.path(),
        );
        let db = manager.connection(None).unwrap();
        assert!(matches!(
            missing.prepare(&db),
            Err(DatabaseError::InvalidConfiguration("native_driver"))
        ));
    }
}

#[tokio::test]
async fn concurrent_sqlite_creation_preserves_the_winning_file() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("database.sqlite");
    let (first, second) = tokio::join!(
        create_sqlite_database(path.clone()),
        create_sqlite_database(path.clone()),
    );
    first.unwrap();
    second.unwrap();
    std::fs::write(&path, b"existing database bytes").unwrap();
    create_sqlite_database(path.clone()).await.unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"existing database bytes");
}

#[tokio::test]
#[ignore = "仅在独占的临时 PostgreSQL 实例上创建数据库"]
async fn postgres_creation_requires_confirmation_and_retries_the_repository() {
    use crate::database::migrations::{MigrationRegistry, Migrator, RunOptions};

    let port: u16 = std::env::var("TEST_POSTGRES_CREATION_PORT")
        .unwrap()
        .parse()
        .unwrap();
    let root = tempfile::tempdir().unwrap();
    let manager = Arc::new(DatabaseManager::new(
        Arc::new(Repository::new(
            [(
                "database".into(),
                json!({"default":"pgsql","connections":{"pgsql":{
                    "driver":"pgsql", "database":"test_migration_creation",
                    "host":"127.0.0.1", "port":port, "username":"postgres",
                    "password":std::env::var("TEST_POSTGRES_CREATION_PASSWORD").unwrap(),
                    "sslmode":"disable"
                }}}),
            )]
            .into(),
        )),
        root.path(),
    ));
    let db = manager.connection(None).unwrap();
    assert!(db.uses_native_driver());
    let migrator = Migrator::new(
        manager,
        Arc::new(MigrationRegistry(&[])),
        "migration_history".into(),
        root.path().to_owned(),
    );
    let declined = migrator
        .run_with_schema(
            None,
            &[],
            RunOptions::default(),
            None,
            Some(Box::new(|_| Box::pin(async { Ok(false) }))),
        )
        .await;
    assert!(matches!(
        declined,
        Err(DatabaseError::DatabaseCreationDeclined)
    ));
    let Err(error) = db.acquire(false).await else {
        panic!("未确认前不应创建数据库");
    };
    assert!(matches!(
        MissingDatabase::from_error(&error),
        Some(MissingDatabase::Postgres)
    ));
    migrator
        .run_with_schema(
            None,
            &[],
            RunOptions::default(),
            None,
            Some(Box::new(|_| Box::pin(async { Ok(true) }))),
        )
        .await
        .unwrap();
    assert_eq!(
        db.table("migration_history")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
}

async fn postgres_startup_error(code: &str) -> DatabaseError {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let response = format!("SFATAL\0C{code}\0Mstartup rejected\0\0");
    let startup = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let length = socket.read_u32().await.unwrap();
        let mut startup = vec![0; (length - 4) as usize];
        socket.read_exact(&mut startup).await.unwrap();
        socket.write_u8(b'E').await.unwrap();
        socket.write_u32((response.len() + 4) as u32).await.unwrap();
        socket.write_all(response.as_bytes()).await.unwrap();
    };
    let manager = DatabaseManager::new(
        Arc::new(Repository::new(
            [(
                "database".into(),
                json!({"default":"pgsql","connections":{"pgsql":{
                    "driver":"pgsql", "database":"app", "host":"127.0.0.1",
                    "port":port, "username":"tester", "sslmode":"disable"
                }}}),
            )]
            .into(),
        )),
        ".",
    );
    let connection = manager.connection(None).unwrap();
    assert!(connection.uses_native_driver());
    let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(connection.acquire(false), startup)
    })
    .await
    .unwrap();
    let Err(error) = result else {
        panic!("PostgreSQL startup unexpectedly succeeded");
    };
    error
}

#[tokio::test]
async fn postgres_missing_database_selects_the_configured_direct_writer_only() {
    let missing = postgres_startup_error("3D000").await;
    let Some(missing @ MissingDatabase::Postgres) = MissingDatabase::from_error(&missing) else {
        panic!("PostgreSQL invalid catalog was not recognized");
    };
    for code in ["28P01", "42501", "08006"] {
        assert!(MissingDatabase::from_error(&postgres_startup_error(code).await).is_none());
    }

    for native_driver in [true, false] {
        assert_postgres_database_creation_target(missing, native_driver);
    }
}

fn assert_postgres_database_creation_target(missing: MissingDatabase, native_driver: bool) {
    let manager = DatabaseManager::new(
        Arc::new(Repository::new(
            [(
                "database".into(),
                json!({"default":"pgsql","connections":{"pgsql":{
                    "driver":"pgsql", "database":"app\"quoted", "host":"runtime",
                    "username":"migrator", "sslmode":"require",
                    "native_driver":true,
                    "read":{"host":"reader"},
                    "write":{"database":"override"},
                    "direct":{"host":"direct", "port":5433, "native_driver":native_driver}
                }}}),
            )]
            .into(),
        )),
        ".",
    );
    if !native_driver {
        assert!(matches!(
            manager.migration_connection(None),
            Err(DatabaseError::InvalidConfiguration("native_driver"))
        ));
        return;
    }
    let direct = manager.migration_connection(None).unwrap();
    let Some(DatabaseCreation::Server { generation, sql }) = missing.prepare(&direct).unwrap()
    else {
        panic!("expected a server creation request");
    };
    assert_eq!(sql, "create database \"app\"\"quoted\"");
    let writer = generation.writer.last();
    assert!(matches!(&writer.pool, Pool::NativePostgres(_)));
    let target = writer.postgres_schema_target.as_ref().unwrap();
    assert_eq!(target.host, "direct");
    assert_eq!(target.port, 5433);
    assert_eq!(target.username, "migrator");
    assert_eq!(target.sslmode, "require");
    assert_eq!(target.database, "app\"quoted");
    for name in ["pgsql::read", "pgsql::write"] {
        assert!(
            missing
                .prepare(&manager.connection(Some(name)).unwrap())
                .unwrap()
                .is_none()
        );
    }
}
