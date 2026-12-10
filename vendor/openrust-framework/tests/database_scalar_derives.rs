use std::{collections::BTreeMap, path::Path, sync::Arc};

use openrust::{
    Enum, Newtype,
    config::{ConfigError, Environment, Repository},
    console::{Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
    database::{
        Connection, DatabaseError, DatabaseManager, DatabaseResult, Db, FromRow, Json, query, sqlx,
    },
    foundation::Application,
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
    assert!(matches!(
        encode,
        DatabaseError::Driver {
            source: sqlx::Error::Encode(_),
            ..
        }
    ));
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
            if matches!(*source, DatabaseError::Driver { source: sqlx::Error::Decode(_), .. })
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
            if matches!(*source, DatabaseError::Driver { source: sqlx::Error::Decode(_), .. })
    ));
    let rejected = tx
        .statement(
            "UPDATE native_scalar_bindings SET status = $1 WHERE id = 2",
            &["invalid".into()],
        )
        .await
        .unwrap_err();
    assert!(matches!(
        rejected,
        DatabaseError::Driver {
            source: sqlx::Error::Database(error),
            ..
        } if error.code().as_deref() == Some("22P02")
    ));
    tx.roll_back(None).await
}

fn configuration(config: Value) -> BTreeMap<String, Value> {
    [(
        "database".into(),
        json!({"default":"main","connections":{"main":config}}),
    )]
    .into()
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
        let mut app = Application::configure(root.path().to_path_buf())
            .with_config(config)
            .with_commands(|artisan| {
                artisan.add_command(Box::new(ScalarProbe(CommandDefinition::new(
                    clap::Command::new("db:neutral-scalars"),
                ))))
            })
            .create()
            .unwrap();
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
