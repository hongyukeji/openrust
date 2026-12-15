use std::{
    collections::BTreeMap,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    path::Path,
    sync::Arc,
};

use futures_util::TryStreamExt as _;
use openrust::{
    config::{ConfigError, Environment, Repository},
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    database::{Connection, DatabaseManager, DatabaseResult, FromRow, query, raw},
    foundation::Application,
    support::facades::Db,
};
use serde_json::{Value, json};
use ulid::Ulid;
use uuid::Uuid;

#[derive(Debug, PartialEq, FromRow)]
struct ContactAddress {
    id: Uuid,
    previous_id: Option<Uuid>,
    reference: Ulid,
    address: IpAddr,
    ipv4: Ipv4Addr,
    ipv6: Ipv6Addr,
}

async fn save_address(connection: &Connection, address: &ContactAddress) -> DatabaseResult<()> {
    query!(
        connection,
        "INSERT INTO neutral_contacts (id, previous_id, reference, address, ipv4, ipv6)
         VALUES ({address.id}, {address.previous_id}, {address.reference}, {address.address},
                 {address.ipv4}, {address.ipv6})"
    )
    .insert()
    .await?;
    Ok(())
}

async fn load_address(connection: &Connection, id: Uuid) -> DatabaseResult<Option<ContactAddress>> {
    query!(
        connection,
        "SELECT id, previous_id, reference, address, ipv4, ipv6 FROM neutral_contacts
         WHERE id = {id}"
    )
    .select_one_as::<ContactAddress>()
    .await
}

pub async fn load_contact_id(
    connection: &Connection,
    reference: Ulid,
) -> DatabaseResult<Option<Uuid>> {
    query!(
        connection,
        "SELECT id FROM neutral_contacts WHERE reference = {reference}"
    )
    .scalar::<Uuid>()
    .await
}

fn connection(root: &Path, configuration: Value) -> DatabaseResult<Connection> {
    let repository = Repository::new(BTreeMap::from([(
        "database".to_owned(),
        json!({"default":"main","connections":{"main":configuration}}),
    )]));
    DatabaseManager::new(Arc::new(repository), root).connection(None)
}

async fn exercise(connection: &Connection, postgres: bool) -> DatabaseResult<()> {
    let uuid_type = if postgres { "UUID" } else { "VARCHAR(36)" };
    connection
        .statement(
            &format!(
                "CREATE TABLE neutral_contacts (
                  id {uuid_type} PRIMARY KEY, previous_id {uuid_type}, reference VARCHAR(26),
                  address VARCHAR(45), ipv4 VARCHAR(15), ipv6 VARCHAR(45))"
            ),
            &[],
        )
        .await?;
    let contact = ContactAddress {
        id: "00000000-0000-4000-8000-000000000001".parse().unwrap(),
        previous_id: None,
        reference: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
        address: "2001:db8::1".parse().unwrap(),
        ipv4: "192.0.2.1".parse().unwrap(),
        ipv6: "2001:db8::2".parse().unwrap(),
    };
    save_address(connection, &contact).await?;
    let id = contact.id;
    assert_eq!(
        load_contact_id(connection, contact.reference).await?,
        Some(id)
    );
    assert_eq!(load_address(connection, id).await?, Some(contact));
    assert_eq!(
        connection
            .table("neutral_contacts")
            .filter(raw!("id = {id}"))
            .value_untyped("id")
            .await?,
        id.to_string().into()
    );

    connection.enable_query_log();
    let sample = "00000000-0000-4000-8000-000000000002";
    let uuid: Uuid = sample.parse().unwrap();
    assert_eq!(
        query!(connection, "SELECT {sample}")
            .scalar::<Uuid>()
            .await?,
        Some(uuid)
    );
    assert_eq!(
        query!(connection, "SELECT {uuid}")
            .scalar::<openrust::database::Value>()
            .await?,
        Some(openrust::database::Value::from(sample))
    );
    let missing = None::<Uuid>;
    if postgres {
        let small_id = 23_i32;
        let large_id = i64::from(i32::MAX) + 1;
        assert_eq!(
            query!(connection, "SELECT {small_id}")
                .scalar::<i64>()
                .await?,
            Some(i64::from(small_id))
        );
        assert_eq!(
            query!(connection, "SELECT {large_id}")
                .scalar::<i64>()
                .await?,
            Some(large_id)
        );
        let mut cursor = query!(connection, "SELECT {uuid}").cursor();
        let first = cursor.try_next().await?.unwrap();
        assert_eq!(first.try_get::<Uuid>(0_usize)?, uuid);
        assert!(cursor.try_next().await?.is_none());
        drop(cursor);
        let mut cursor = query!(connection, "SELECT {sample}").cursor();
        let first = cursor.try_next().await?.unwrap();
        assert_eq!(first.try_get::<String>(0_usize)?, sample);
        assert!(cursor.try_next().await?.is_none());
        drop(cursor);
        assert_eq!(
            connection
                .get_query_log()
                .iter()
                .filter(|entry| entry.query == "SELECT $1")
                .count(),
            6
        );
        assert_eq!(
            query!(connection, "SELECT pg_typeof({missing})::text")
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("uuid")
        );
        let missing_address = None::<IpAddr>;
        assert_eq!(
            query!(connection, "SELECT pg_typeof({missing_address})::text")
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("text")
        );
    }
    let invalid = "invalid";
    let row = query!(connection, "SELECT {invalid}")
        .select_one()
        .await?
        .unwrap();
    assert!(row.try_get::<Uuid>(0).is_err());
    assert!(row.try_get::<Ulid>(0).is_err());
    assert!(row.try_get::<IpAddr>(0).is_err());
    connection
        .get_schema_builder()
        .drop("neutral_contacts")
        .await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_neutral_identifiers() -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    exercise(
        &connection(
            root.path(),
            json!({"driver":"sqlite","database":":memory:"}),
        )?,
        false,
    )
    .await
}

#[tokio::test]
async fn postgres_neutral_identifiers() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    for (capacity, native) in [(100, false), (0, true), (100, true)] {
        exercise(
            &connection(
                root.path(),
                json!({"url":url,"max_connections":1,"statement_cache_capacity":capacity,"native_driver":native}),
            )?,
            true,
        )
        .await?;
    }
    Ok(())
}

#[tokio::test]
async fn mysql_neutral_identifiers() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    exercise(&connection(root.path(), json!({"url":url}))?, false).await
}

struct IdentifierProbe(CommandDefinition);

impl Command for IdentifierProbe {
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
            exercise(&Db::connection(None)?, true).await?;
            output.stdout.push_str("neutral identifiers verified\n");
            Ok(0)
        })
    }
}

#[tokio::test]
async fn postgres_neutral_identifiers_run_through_artisan() {
    const CHILD: &str = "TEST_NEUTRAL_IDENTIFIERS_CHILD";
    if std::env::var_os("TEST_NEUTRAL_ARTISAN_POSTGRES_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    }
    if std::env::var_os(CHILD).is_some() {
        fn config(_: &Path, _: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
            let url = std::env::var("TEST_NEUTRAL_ARTISAN_POSTGRES_URL").unwrap();
            Ok(BTreeMap::from([(
                "database".into(),
                json!({"default":"primary","connections":{"primary":{"url":url,"max_connections":1}}}),
            )]))
        }
        let root = tempfile::tempdir().unwrap();
        let mut app = Application::configure(root.path().to_path_buf())
            .with_config(config)
            .with_artisan_commands(|artisan| {
                artisan.add_command(Box::new(IdentifierProbe(CommandDefinition::new(
                    clap::Command::new("db:neutral-identifiers"),
                ))))
            })
            .create()
            .unwrap();
        app.boot().await.unwrap();
        assert_eq!(
            app.handle_command(&["db:neutral-identifiers".into()])
                .await
                .unwrap(),
            0
        );
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "postgres_neutral_identifiers_run_through_artisan",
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
            .any(|line| line.ends_with("neutral identifiers verified")),
        "{stdout}"
    );
    assert!(output.stderr.is_empty());
}
