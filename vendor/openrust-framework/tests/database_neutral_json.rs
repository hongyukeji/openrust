use std::{collections::BTreeMap, path::Path, sync::Arc};

use openrust::{
    config::{ConfigError, Environment, Repository},
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    database::{
        self, Connection, DatabaseError, DatabaseManager, DatabaseResult, Db, FromRow, Json, query,
    },
    foundation::Application,
    validation::InputNumber,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, database::Json)]
pub struct Preferences {
    #[serde(alias = "language")]
    pub locale: String,
}

pub async fn load_preferences(
    connection: &Connection,
    id: i64,
) -> DatabaseResult<Option<Preferences>> {
    query!(
        connection,
        "SELECT preferences FROM neutral_profiles WHERE id = {id}"
    )
    .scalar::<Preferences>()
    .await
}

#[derive(Serialize, database::Json)]
struct Borrowed<'a, T> {
    description: &'a str,
    preferences: T,
}

#[derive(FromRow)]
struct Profile {
    preferences: Preferences,
    #[db(json)]
    roles: Vec<String>,
    payload: Vec<u8>,
}

#[derive(Debug, Deserialize, Serialize, database::Json)]
struct PreciseNumber {
    amount: InputNumber,
}

#[derive(database::Json)]
struct InvalidJson;

#[test]
fn json_parameters_redact_debug_but_keep_the_serialization_error() {
    use database::{QueryParameter, QueryValue};

    let explicit = database::Value::json(InvalidJson);
    let wrapped = database::Json(InvalidJson);
    let items = vec![InvalidJson];
    let derived = InvalidJson;
    for parameter in [
        explicit.query_value(),
        wrapped.query_value(),
        items.query_value(),
        derived.query_value(),
    ] {
        assert!(!format!("{parameter:?}").contains("JSON 探针拒绝序列化"));
        let QueryValue::Invalid(error) = parameter else {
            panic!("应保留序列化错误");
        };
        assert_eq!(error.to_string(), "JSON 探针拒绝序列化");
        assert!(error.source().unwrap().is::<serde_json::Error>());
    }
}

impl Serialize for InvalidJson {
    fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("JSON 探针拒绝序列化"))
    }
}

async fn exercise(
    connection: &Connection,
    json_type: &'static str,
    binary_type: &'static str,
) -> DatabaseResult<()> {
    connection
        .statement(
            &format!(
                "CREATE TABLE neutral_profiles (id BIGINT PRIMARY KEY, preferences {json_type},
                 roles {json_type}, payload {binary_type})"
            ),
            &[],
        )
        .await?;
    let preferences = Preferences {
        locale: "简体中文".into(),
    };
    let mut roles = vec![String::from("reviewer"), String::from("editor")];
    let payload = vec![0_u8, 1, 255, 0];
    let insert = query!(
        connection,
        "INSERT INTO neutral_profiles (id, preferences, roles, payload)
         VALUES (1, {preferences}, {roles}, {payload})"
    );
    roles.push(String::from("author"));
    insert.insert().await?;
    assert_eq!(
        load_preferences(connection, 1).await?,
        Some(preferences.clone())
    );
    let profile = query!(
        connection,
        "SELECT preferences, roles, payload FROM neutral_profiles"
    )
    .select_one_as::<Profile>()
    .await?
    .unwrap();
    assert_eq!(profile.preferences, preferences);
    assert_eq!(profile.roles, ["reviewer", "editor"]);
    assert_eq!(profile.payload, payload);

    let borrowed = Borrowed {
        description: "borrowed",
        preferences: &preferences,
    };
    let possibly_empty: Vec<Vec<String>> = vec![vec![], vec!["reader".into()]];
    let optional = vec![Some("editor"), None];
    let slice: &[&str] = &[];
    let fixed = [preferences.clone()];
    let row = query!(
        connection,
        "SELECT {borrowed}, {possibly_empty}, {optional}, {slice}, {fixed}"
    )
    .select_one()
    .await?
    .unwrap();
    assert_eq!(
        row.try_get::<Value>(0_usize)?,
        json!({"description":"borrowed","preferences":{"locale":"简体中文"}})
    );
    assert_eq!(row.try_get::<Value>(1_usize)?, json!([[], ["reader"]]));
    assert_eq!(
        row.try_get::<Json<Vec<Option<String>>>>(2_usize)?.0,
        [Some("editor".into()), None]
    );
    assert!(row.try_get::<Json<[String; 0]>>(3_usize)?.0.is_empty());
    assert_eq!(row.try_get::<Json<[Preferences; 1]>>(4_usize)?.0, fixed);

    let json_null = Value::Null;
    let sql_null = None::<Preferences>;
    let null_array = None::<Vec<String>>;
    let as_json = Json(vec![0_u8, 255]);
    let row = query!(
        connection,
        "SELECT {json_null}, {sql_null}, {null_array}, {as_json}"
    )
    .select_one()
    .await?
    .unwrap();
    assert_eq!(row.try_get::<Option<Value>>(0_usize)?, Some(Value::Null));
    assert_eq!(row.try_get::<Option<Preferences>>(1_usize)?, None);
    assert_eq!(row.try_get::<Option<Value>>(2_usize)?, None);
    assert_eq!(row.try_get::<Value>(3_usize)?, json!([0, 255]));

    connection
        .transaction_boxed(
            |transaction| {
                Box::pin(async move {
                    let invalid = InvalidJson;
                    let write = query!(
                        transaction,
                        "INSERT INTO neutral_profiles (id, preferences) VALUES (2, {invalid})"
                    );
                    let error = write.insert().await.unwrap_err();
                    let DatabaseError::Driver {
                        source: sqlx::Error::Encode(source),
                        ..
                    } = error
                    else {
                        panic!("应报告绑定编码错误，实际为 {error:?}");
                    };
                    assert_eq!(source.to_string(), "JSON 探针拒绝序列化");
                    let count = query!(transaction, "SELECT COUNT(*) FROM neutral_profiles")
                        .scalar::<i64>()
                        .await?;
                    assert_eq!(count, Some(1));
                    Ok(())
                })
            },
            1,
        )
        .await?;
    let raw = if json_type == "JSON" {
        "18446744073709551615"
    } else {
        "9007199254740993.2500"
    };
    let amount: InputNumber = serde_json::from_str(raw).unwrap();
    let payload = PreciseNumber { amount };
    let json_scalar = Json(payload.amount.clone());
    query!(
        connection,
        "INSERT INTO neutral_profiles (id, preferences, roles) VALUES (2, {payload}, {json_scalar})"
    )
    .insert()
    .await?;
    let row = query!(
        connection,
        "SELECT preferences, roles, payload FROM neutral_profiles WHERE id = 2"
    )
    .select_one()
    .await?
    .unwrap();
    assert_eq!(
        row.try_get::<PreciseNumber>("preferences")?.amount.as_str(),
        raw
    );
    assert_eq!(row.try_get::<Json<InputNumber>>("roles")?.0.as_str(), raw);
    assert!(
        row.try_get::<Option<Json<InputNumber>>>("payload")?
            .is_none()
    );
    connection
        .get_schema_builder()
        .drop("neutral_profiles")
        .await?;
    Ok(())
}

fn database(root: &Path, config: Value) -> DatabaseResult<Connection> {
    let repository = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"main","connections":{"main":config}}),
    )]));
    DatabaseManager::new(Arc::new(repository), root).connection(None)
}

#[tokio::test]
async fn sqlite_neutral_json_parameters() -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    exercise(
        &database(
            root.path(),
            json!({"driver":"sqlite","database":":memory:"}),
        )?,
        "TEXT",
        "BLOB",
    )
    .await
}

#[tokio::test]
async fn mysql_neutral_json_parameters() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    exercise(
        &database(root.path(), json!({"url":url,"max_connections":1}))?,
        "JSON",
        "BLOB",
    )
    .await
}

#[tokio::test]
async fn postgres_neutral_json_parameters() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    exercise(
        &database(root.path(), json!({"url":url,"max_connections":1}))?,
        "JSONB",
        "BYTEA",
    )
    .await
}

struct JsonProbe(CommandDefinition);

impl Command for JsonProbe {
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
            exercise(&Db::connection(None)?, "JSONB", "BYTEA").await?;
            output.stdout.push_str("neutral JSON verified\n");
            Ok(0)
        })
    }
}

#[tokio::test]
async fn postgres_neutral_json_run_through_artisan() {
    const CHILD: &str = "TEST_NEUTRAL_JSON_CHILD";
    if std::env::var_os("TEST_NEUTRAL_ARTISAN_POSTGRES_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    }
    if std::env::var_os(CHILD).is_some() {
        fn config(_: &Path, _: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
            let url = std::env::var("TEST_NEUTRAL_ARTISAN_POSTGRES_URL").unwrap();
            Ok(BTreeMap::from([(
                "database".into(),
                json!({"default":"primary","connections":{
                    "primary":{"url":url,"max_connections":1,"statement_cache_capacity":0}
                }}),
            )]))
        }
        let root = tempfile::tempdir().unwrap();
        let mut app = Application::configure(root.path().to_path_buf())
            .with_config(config)
            .with_artisan_commands(|artisan| {
                artisan.add_command(Box::new(JsonProbe(CommandDefinition::new(
                    clap::Command::new("db:neutral-json"),
                ))))
            })
            .create()
            .unwrap();
        app.boot().await.unwrap();
        assert_eq!(
            app.handle_command(&["db:neutral-json".into()])
                .await
                .unwrap(),
            0
        );
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "postgres_neutral_json_run_through_artisan",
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
    assert!(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .any(|line| line.ends_with("neutral JSON verified"))
    );
    assert!(output.stderr.is_empty());
}
