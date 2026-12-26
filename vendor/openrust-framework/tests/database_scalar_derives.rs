use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use openrust::{
    Enum, Newtype,
    config::{ConfigError, Environment, Repository},
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    database::{
        Bindings, Connection, DatabaseError, DatabaseManager, DatabaseResult, Db, FromRow, Json,
        col, query,
    },
    foundation::Application,
    numeric::Decimal,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Deserialize, PartialEq, Serialize, Enum)]
#[serde(rename_all = "snake_case")]
enum ContactStatus {
    PendingReview,
    #[serde(rename = "enabled", alias = "old-active")]
    Active,
}

#[derive(Debug, PartialEq, Newtype)]
struct ContactId(i64);

#[derive(Debug, PartialEq, Newtype)]
struct OptionalContactId(Option<i64>);

async fn contact_status(
    connection: &Connection,
    id: &ContactId,
) -> DatabaseResult<Option<ContactStatus>> {
    let result = query!(
        connection,
        "SELECT status FROM neutral_scalar_bindings WHERE id = {id}"
    )
    .scalar::<Option<ContactStatus>>()
    .await?;
    Ok(result.flatten())
}

#[derive(Debug, PartialEq, Newtype)]
struct Email {
    value: String,
}

#[derive(Deserialize, Serialize, Enum)]
#[serde(tag = "status")]
enum JsonStatus {
    Active,
}

#[derive(FromRow)]
struct Contact {
    id: ContactId,
    email: Email,
    status: Option<ContactStatus>,
}

async fn roundtrip(connection: &Connection) -> DatabaseResult<()> {
    if matches!(connection.get_driver_name(), "pgsql" | "mysql" | "mariadb") {
        assert_eq!(
            query!(connection, "SELECT SUM(CAST(42.00 AS DECIMAL(20, 2)))")
                .scalar::<OptionalContactId>()
                .await?,
            Some(OptionalContactId(Some(42)))
        );
        assert!(
            query!(connection, "SELECT CAST(42.01 AS DECIMAL(20, 2))")
                .scalar::<i64>()
                .await
                .is_err()
        );
        assert!(
            query!(
                connection,
                "SELECT CAST(9223372036854775808 AS DECIMAL(20, 0))"
            )
            .scalar::<i64>()
            .await
            .is_err()
        );
        assert!(
            query!(connection, "SELECT '42'")
                .scalar::<ContactId>()
                .await
                .is_err()
        );
    }
    query!(connection, "CREATE TABLE neutral_scalar_bindings (id BIGINT NOT NULL, email TEXT NOT NULL, status TEXT)")
        .statement()
        .await?;
    let id = ContactId(42);
    let email = Email {
        value: "fixture@example.com".into(),
    };
    let status = ContactStatus::Active;
    query!(
        connection,
        "INSERT INTO neutral_scalar_bindings (id, email, status) VALUES ({id}, {email}, {status})"
    )
    .insert()
    .await?;
    assert_eq!(
        query!(
            connection,
            "SELECT status FROM neutral_scalar_bindings WHERE id = {id}"
        )
        .scalar::<String>()
        .await?
        .as_deref(),
        Some("enabled")
    );
    let prior_status = "old-active";
    query!(
        connection,
        "UPDATE neutral_scalar_bindings SET status = {prior_status}"
    )
    .update()
    .await?;
    assert_eq!(
        contact_status(connection, &id).await?,
        Some(ContactStatus::Active)
    );
    let row = query!(
        connection,
        "SELECT id, email, status FROM neutral_scalar_bindings"
    )
    .select_one_as::<Contact>()
    .await?
    .unwrap();
    assert_eq!(row.id, id);
    assert_eq!(row.email, email);
    assert_eq!(row.status, Some(ContactStatus::Active));

    let optional = OptionalContactId(Some(42));
    assert_eq!(
        query!(
            connection,
            "SELECT id FROM neutral_scalar_bindings WHERE id = {optional}"
        )
        .scalar::<OptionalContactId>()
        .await?,
        Some(optional),
    );

    let none = None::<ContactStatus>;
    query!(
        connection,
        "UPDATE neutral_scalar_bindings SET status = {none}"
    )
    .update()
    .await?;
    assert_eq!(
        query!(connection, "SELECT status FROM neutral_scalar_bindings")
            .scalar::<Option<ContactStatus>>()
            .await?,
        Some(None)
    );
    assert_eq!(contact_status(connection, &id).await?, None);
    let id = None::<ContactId>;
    assert_eq!(
        query!(connection, "SELECT {id}")
            .scalar::<Option<ContactId>>()
            .await?,
        Some(None)
    );

    let statuses = [ContactStatus::PendingReview, ContactStatus::Active];
    assert_eq!(
        query!(connection, "SELECT {statuses}")
            .scalar::<Json<Vec<String>>>()
            .await?
            .unwrap()
            .0,
        ["pending_review", "enabled"]
    );
    let invalid = JsonStatus::Active;
    let encode = query!(connection, "SELECT {invalid}")
        .scalar::<Json<Value>>()
        .await
        .unwrap_err();
    assert!(matches!(encode, DatabaseError::Encode { .. }));
    let json = Json(invalid);
    assert_eq!(
        query!(connection, "SELECT {json}")
            .scalar::<Json<Value>>()
            .await?
            .unwrap()
            .0,
        json!({"status": "Active"})
    );
    let unknown = "unrecognized";
    let decode = query!(connection, "SELECT {unknown}")
        .scalar::<ContactStatus>()
        .await
        .unwrap_err();
    assert!(matches!(
        decode,
        DatabaseError::ColumnDecode { source, .. }
            if matches!(*source, DatabaseError::Decode { .. })
    ));
    query!(connection, "DROP TABLE neutral_scalar_bindings")
        .statement()
        .await?;
    Ok(())
}

async fn postgres_native_enum_roundtrip(connection: &Connection) -> DatabaseResult<()> {
    let mut tx = connection.begin_transaction().await?;
    tx.query("CREATE TYPE contact_status AS ENUM ('pending_review', 'enabled', 'unrecognized')")
        .statement()
        .await?;
    tx.query("CREATE TABLE native_scalar_bindings (id BIGINT PRIMARY KEY, status contact_status)")
        .statement()
        .await?;

    for (id, status) in [
        (1_i64, Some(ContactStatus::Active)),
        (2, Some(ContactStatus::PendingReview)),
        (3, None),
    ] {
        query!(
            tx,
            "INSERT INTO native_scalar_bindings (id, status) VALUES ({id}, {status})"
        )
        .insert()
        .await?;
        assert_eq!(
            query!(
                tx,
                "SELECT status FROM native_scalar_bindings WHERE id = {id}"
            )
            .scalar::<Option<ContactStatus>>()
            .await?,
            Some(status)
        );
    }

    let enabled = ContactStatus::Active;
    assert_eq!(
        query!(
            tx,
            "SELECT id FROM native_scalar_bindings WHERE status = {enabled}"
        )
        .scalar::<i64>()
        .await?,
        Some(1)
    );
    tx.statement(
        "UPDATE native_scalar_bindings SET status = $1 WHERE id = $2",
        &["enabled".into(), 2_i64.into()],
    )
    .await?;
    let row = tx
        .select_one(
            "SELECT status FROM native_scalar_bindings WHERE id = $1",
            &[2_i64.into()],
        )
        .await?
        .unwrap();
    assert_eq!(row.try_get::<String>("status")?, "enabled");

    let unknown = query!(tx, "SELECT 'unrecognized'::contact_status")
        .scalar::<ContactStatus>()
        .await
        .unwrap_err();
    assert!(matches!(
        unknown,
        DatabaseError::ColumnDecode { source, .. }
            if matches!(*source, DatabaseError::Decode { .. })
    ));
    let rejected = tx
        .statement(
            "UPDATE native_scalar_bindings SET status = $1 WHERE id = 2",
            &["invalid".into()],
        )
        .await
        .unwrap_err();
    assert_eq!(
        rejected.as_server_error().unwrap().code.as_deref(),
        Some("22P02")
    );
    tx.roll_back(None).await
}

fn configuration(config: Value) -> BTreeMap<String, Value> {
    [(
        "database".into(),
        json!({"default":"main","connections":{"main":config}}),
    )]
    .into()
}

#[tokio::test]
async fn typed_numeric_aggregates_decode_aliased_pages_inside_transactions() -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let mut configs = vec![json!({"driver":"sqlite","database":":memory:"})];
    for (variable, required) in [
        ("TEST_TYPED_MYSQL_URL", "REQUIRE_MYSQL"),
        ("TEST_TYPED_POSTGRES_URL", "REQUIRE_POSTGRES"),
    ] {
        match std::env::var(variable) {
            Ok(url) => configs.push(json!({"url":url})),
            Err(_) => assert!(std::env::var_os(required).is_none()),
        }
    }
    for config in configs {
        let repository = Arc::new(Repository::new(configuration(config)));
        let db = DatabaseManager::new(repository, root.path()).connection(None)?;
        db.unprepared("create table typed_paged_amounts (id integer primary key, amount decimal(20, 2) not null)").await?;
        db.unprepared("insert into typed_paged_amounts values (1,4.25)")
            .await?;
        let mut tx = db.begin_transaction().await?;
        tx.query("insert into typed_paged_amounts values (2,18.00),(3,24.00)")
            .statement()
            .await?;

        let fractional = tx.table("typed_paged_amounts").filter(col("id").eq(1));
        let expected: Decimal = "4.25".parse().unwrap();
        assert_eq!(
            fractional.sum::<Decimal>("amount").await?,
            Some(expected.clone())
        );
        assert!(matches!(
            fractional
                .sum::<ContactId>("amount")
                .await
                .unwrap_err()
                .original(),
            DatabaseError::ColumnDecode { .. }
        ));

        let page = tx
            .table("typed_paged_amounts as r")
            .select([col("r.amount").alias("reported")])
            .order_by_column("r.id", "desc")
            .limit(2);
        assert_eq!(
            page.sum::<ContactId>("r.amount").await?,
            Some(ContactId(42))
        );
        assert_eq!(
            page.sum::<OptionalContactId>("reported").await?,
            Some(OptionalContactId(Some(42)))
        );
        assert_eq!(page.avg("reported").await?, Some(21.0));
        let stale = page.sum::<ContactId>("reported");
        tx.roll_back(None).await?;
        assert!(matches!(
            stale.await.unwrap_err().original(),
            DatabaseError::TransactionClosed | DatabaseError::TransactionInterrupted
        ));
        let rows = db.table("typed_paged_amounts");
        assert_eq!(rows.sum::<Decimal>("amount").await?, Some(expected));
        assert_eq!(
            rows.filter(col("id").gt(1))
                .sum::<ContactId>("amount")
                .await?,
            None
        );
        db.unprepared("drop table typed_paged_amounts").await?;
    }
    Ok(())
}

async fn exercise(config: Value) -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let repository = Arc::new(Repository::new(configuration(config)));
    let connection = DatabaseManager::new(repository, root.path()).connection(None)?;
    roundtrip(&connection).await?;
    if connection.get_driver_name() == "pgsql" {
        postgres_native_enum_roundtrip(&connection).await?;
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_scalar_derives() -> DatabaseResult<()> {
    exercise(json!({"driver":"sqlite","database":":memory:"})).await
}

#[tokio::test]
async fn mysql_scalar_derives() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    exercise(json!({"url":url,"max_connections":1})).await
}

#[tokio::test]
async fn postgres_scalar_derives() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    exercise(json!({"url":url,"max_connections":1})).await
}

#[tokio::test]
async fn postgres_uncached_queries_share_pgbouncer_backend() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_POSTGRES_PGBOUNCER_URL") else {
        assert!(std::env::var_os("REQUIRE_PGBOUNCER").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    let config = json!({"url": url, "max_connections": 1});
    let repository = Arc::new(Repository::new(configuration(config)));
    let writer = DatabaseManager::new(repository.clone(), root.path()).connection(None)?;
    let reader = DatabaseManager::new(repository, root.path()).connection(None)?;

    const TYPES: &str = "SELECT pg_typeof($1)::text AS nullable_type, pg_typeof($2)::text AS visible_type, pg_typeof($3)::text AS decimal_type, $3 AS amount";
    let called = Arc::new(AtomicBool::new(false));
    let hook = called.clone();
    writer.before_executing_with_transaction(move |sql, bindings, _, _| {
        if sql == TYPES {
            let Bindings::Typed(arguments) = bindings else {
                panic!("类型化查询钩子应只收到诊断参数");
            };
            assert_eq!(arguments.len(), 3);
            assert_eq!(arguments[0].type_name, std::any::type_name::<Option<i32>>());
            assert_eq!(arguments[0].value, None);
            assert!(
                arguments[1]
                    .value
                    .as_deref()
                    .is_some_and(|value| value.contains("17"))
            );
            assert_eq!(arguments[2].value, None);
            hook.store(true, Ordering::Relaxed);
        }
        Box::pin(async { Ok(()) })
    });
    let amount: Decimal = "1.00001230".parse().unwrap();
    let types = writer
        .query(TYPES)
        .bind(None::<i32>)
        .bind_visible(17_i16)
        .bind(amount.clone())
        .select_one()
        .await?
        .unwrap();
    assert_eq!(types.try_get::<String>("nullable_type")?, "integer");
    assert_eq!(types.try_get::<String>("visible_type")?, "smallint");
    assert_eq!(types.try_get::<String>("decimal_type")?, "numeric");
    assert_eq!(types.try_get::<Decimal>("amount")?, amount);
    assert!(called.load(Ordering::Relaxed));
    assert_eq!(
        writer
            .table("pg_catalog.pg_type as probe_types")
            .select(["probe_types.*", "probe_types.typname as type_name"])
            .r#where(
                "probe_types.typname",
                "=",
                "openrust_missing_pool_probe_type"
            )
            .value::<String>("probe_types.typname")
            .await?,
        None
    );

    let writer_backend: i32 = writer
        .query("SELECT pg_backend_pid()")
        .scalar()
        .await?
        .unwrap();
    let reader_backend: i32 = reader
        .query("SELECT pg_backend_pid()")
        .scalar()
        .await?
        .unwrap();
    assert_eq!(writer_backend, reader_backend);

    let prepared: i64 = reader
        .query("SELECT count(*) FROM pg_prepared_statements")
        .scalar()
        .await?
        .unwrap();
    assert_eq!(prepared, 0);

    let mut tx = writer.begin_transaction().await?;
    tx.query("CREATE TYPE pool_probe_status AS ENUM ('enabled')")
        .statement()
        .await?;
    tx.query("CREATE DOMAIN pool_probe_amount AS numeric(20,8) CHECK (VALUE >= 0)")
        .statement()
        .await?;
    tx.query("CREATE TABLE pool_probe_rows (status pool_probe_status, amount pool_probe_amount)")
        .statement()
        .await?;
    let label = "enabled";
    let amount = "0.00001230";
    query!(tx, "INSERT INTO pool_probe_rows VALUES ({label}, {amount})")
        .insert()
        .await?;
    assert_eq!(
        query!(
            tx,
            "SELECT status FROM pool_probe_rows WHERE status = {label}"
        )
        .scalar::<ContactStatus>()
        .await?,
        Some(ContactStatus::Active)
    );
    assert_eq!(
        tx.query("SELECT amount::text FROM pool_probe_rows")
            .scalar::<String>()
            .await?
            .as_deref(),
        Some(amount)
    );
    assert_eq!(
        tx.table("pool_probe_rows")
            .select(["status"])
            .r#where("status", "=", label)
            .into_query()
            .scalar::<ContactStatus>()
            .await?,
        Some(ContactStatus::Active)
    );
    tx.roll_back(None).await?;
    assert_eq!(
        reader
            .query("SELECT to_regclass('pool_probe_rows')::text")
            .scalar::<Option<String>>()
            .await?,
        Some(None)
    );
    Ok(())
}

#[tokio::test]
async fn postgres_uncached_rejects_invalid_tls_identity() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_POSTGRES_PGBOUNCER_TLS_REJECT_URL") else {
        assert!(std::env::var_os("REQUIRE_PGBOUNCER_TLS").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    let repository = Arc::new(Repository::new(configuration(json!({
        "url": url,
        "max_connections": 1
    }))));
    let connection = DatabaseManager::new(repository, root.path()).connection(None)?;
    let failure = connection
        .query("SELECT 1")
        .scalar::<i32>()
        .await
        .unwrap_err();
    let mut current: &dyn std::error::Error = &failure;
    loop {
        if let Some(rustls::Error::InvalidCertificate(certificate)) =
            current.downcast_ref::<rustls::Error>()
        {
            assert!(matches!(
                certificate,
                rustls::CertificateError::NotValidForName
                    | rustls::CertificateError::NotValidForNameContext { .. }
            ));
            break;
        }
        current = current
            .downcast_ref::<std::io::Error>()
            .and_then(|error| {
                error
                    .get_ref()
                    .map(|source| source as &dyn std::error::Error)
            })
            .or_else(|| current.source())
            .unwrap_or_else(|| panic!("TLS 错误应保留证书名称校验失败原因: {current:?}"));
    }
    Ok(())
}

struct ScalarProbe(CommandDefinition);

impl Command for ScalarProbe {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let connection = Db::connection(None)?;
            roundtrip(&connection).await?;
            postgres_native_enum_roundtrip(&connection).await?;
            output.stdout.push_str("neutral scalar bindings verified\n");
            Ok(0)
        })
    }
}

#[tokio::test]
async fn postgres_scalar_derives_through_artisan() {
    const CHILD: &str = "TEST_SCALAR_BINDINGS_CHILD";
    if std::env::var_os("TEST_NEUTRAL_ARTISAN_POSTGRES_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    }
    if std::env::var_os(CHILD).is_some() {
        fn config(_: &Path, _: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
            let url = std::env::var("TEST_NEUTRAL_ARTISAN_POSTGRES_URL").unwrap();
            Ok(configuration(json!({"url":url,"max_connections":1})))
        }
        let root = tempfile::tempdir().unwrap();
        let mut app = Application::configure_at(root.path().to_path_buf())
            .with_config(config)
            .with_artisan_commands(|artisan| {
                artisan.add_command(Box::new(ScalarProbe(CommandDefinition::new(
                    clap::Command::new("db:neutral-scalars"),
                ))))
            })
            .create();
        app.boot().await.unwrap();
        assert_eq!(
            app.handle_command(&["db:neutral-scalars".into()])
                .await
                .unwrap(),
            0
        );
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "postgres_scalar_derives_through_artisan",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout
            .lines()
            .any(|line| line.ends_with("neutral scalar bindings verified")),
        "{stdout}"
    );
    assert!(output.stderr.is_empty());
}
