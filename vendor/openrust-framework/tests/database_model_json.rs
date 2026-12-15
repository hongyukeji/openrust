use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};

use openrust::{
    config::{ConfigError, Environment, Repository},
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    contracts::http::Kernel as _,
    database::{
        self, Connection, DatabaseError, DatabaseManager, DatabaseResult, Db, Json, Value,
        eloquent::{Column, Model, ModelMetadata, ModelState},
        query,
        query::{Conditions, col},
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::HttpError,
    routing::Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value as JsonValue, json};

#[derive(Deserialize, Serialize, database::Json)]
struct Preferences {
    theme: String,
    notifications: Notifications,
    languages: Vec<String>,
}

#[derive(Deserialize, Serialize)]
struct Notifications {
    email: bool,
}

struct Account(ModelState);

impl Account {
    const PREFERENCES: Column<Self, Preferences> = Column::new("preferences");
    const ROLES: Column<Self, Option<Vec<String>>> = Column::new("roles");
}

impl Model for Account {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata =
            ModelMetadata::new("model_json_accounts").timestamps(None, None);
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}

async fn seed(connection: &Connection) -> DatabaseResult<()> {
    query!(connection, "CREATE TABLE probe_model_json_accounts (id BIGINT PRIMARY KEY, preferences JSON NOT NULL, roles JSON)")
        .statement()
        .await?;
    let first = Preferences {
        theme: "dark".into(),
        notifications: Notifications { email: true },
        languages: vec!["en".into(), "de".into()],
    };
    let second = json!({
        "theme":"dark", "notifications":{"email":"true"},
        "languages":["en"], "count":"2", "marker":null,
    });
    let third = json!({"theme":"light", "count":2, "languages":[], "marker":"null"});
    let fourth = json!({"theme":"light", "notifications":{"email":false}});
    let editors = ["editor", "reviewer"];
    let reviewer = ["reviewer"];
    let empty = Vec::<String>::new();
    let missing = None::<Json<Vec<String>>>;
    query!(connection,
        "INSERT INTO probe_model_json_accounts (id, preferences, roles) VALUES (1, {first}, {editors}), (2, {second}, {reviewer}), (3, {third}, {empty}), (4, {fourth}, {missing})"
    ).insert().await?;
    Ok(())
}

fn dark_email_subscribers() -> Conditions {
    Account::PREFERENCES.path("theme").eq("dark")
        & Account::PREFERENCES.path("notifications->email").eq(true)
        & Account::PREFERENCES.path("languages[0]").eq("en")
        & Account::ROLES.json_contains(["editor", "reviewer"])
        & Account::ROLES.json_length().gt(1)
}

async fn exercise(connection: &Connection, sqlite: bool) -> DatabaseResult<()> {
    seed(connection).await?;
    let accounts = || Account::query_on(connection);
    assert_eq!(
        accounts()
            .filter(dark_email_subscribers())
            .count_column("*")
            .await?,
        1
    );
    assert_eq!(
        accounts()
            .filter(Account::ROLES.json_length().eq(2))
            .count_column("*")
            .await?,
        1
    );
    assert_eq!(
        accounts()
            .filter(!Account::PREFERENCES.path("languages").json_contains("en"))
            .count_column("*")
            .await?,
        2
    );
    assert_eq!(
        accounts()
            .filter(
                Account::PREFERENCES
                    .path("languages")
                    .json_contains(Vec::<String>::new())
            )
            .count_column("*")
            .await?,
        3
    );
    assert_eq!(
        accounts()
            .filter(Account::PREFERENCES.path("marker").json_has_key())
            .count_column("*")
            .await?,
        2
    );
    let marker = || Account::PREFERENCES.path("marker");
    let rows = accounts()
        .select([col("id"), marker().alias("marker")])
        .order_by(col("id").asc())
        .to_base()?
        .get_rows()
        .await?;
    assert_eq!(
        rows.iter()
            .map(|row| row.try_get::<Option<String>>("marker"))
            .collect::<DatabaseResult<Vec<_>>>()?,
        [None, None, Some("null".into()), None]
    );
    let table = || connection.table("model_json_accounts");
    for predicate in [
        marker().is_not_null(),
        marker().eq("null"),
        marker().is_in(vec!["null"]),
    ] {
        assert_eq!(
            table().filter(predicate).pluck_values("id").await?,
            [Value::Integer(3)]
        );
    }
    assert_eq!(
        table()
            .filter(marker().is_null())
            .order_by(col("id").asc())
            .pluck_values("id")
            .await?,
        [Value::Integer(1), Value::Integer(2), Value::Integer(4)]
    );
    assert_eq!(
        table()
            .filter(col("roles->[0]").is_null())
            .order_by(col("id").asc())
            .pluck_values("id")
            .await?,
        [Value::Integer(3), Value::Integer(4)]
    );
    assert_eq!(
        accounts()
            .filter(!Account::PREFERENCES.path("languages[1]").json_has_key())
            .count_column("*")
            .await?,
        3
    );
    let rows = accounts()
        .select([
            col("id"),
            Account::PREFERENCES.path("->theme").alias("theme"),
        ])
        .filter(Account::ROLES.json_length().ge(1))
        .order_by_column(Account::ROLES.json_length(), "asc")
        .to_base()?
        .get_rows()
        .await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].get("id"), Some(&Value::Integer(2)));
    assert_eq!(rows[1].get("id"), Some(&Value::Integer(1)));
    assert!(
        rows.iter()
            .all(|row| row.get("theme") == Some(&"dark".into())),
        "{rows:?}"
    );
    if connection.get_driver_name() == "mysql" {
        assert_eq!(
            connection
                .scalar("SELECT CAST('dark' AS BINARY)", &[])
                .await?,
            Value::Bytes(b"dark".to_vec()),
        );
    }

    assert_eq!(
        table()
            .filter(col("preferences->theme").eq("dark"))
            .count_column("*")
            .await?,
        2
    );
    if sqlite || connection.get_driver_name() == "pgsql" {
        assert_eq!(
            table()
                .filter(col("preferences->count").eq(2))
                .pluck_values("id")
                .await?,
            [Value::Integer(3)]
        );
    }
    let object = accounts()
        .filter(Account::PREFERENCES.json_contains(json!({"theme":"dark"})))
        .count_column("*")
        .await;
    if sqlite {
        assert!(matches!(object, Err(DatabaseError::InvalidQuery(_))));
        let nested = accounts()
            .filter(Account::ROLES.json_contains(json!([["editor"]])))
            .count_column("*")
            .await;
        assert!(matches!(nested, Err(DatabaseError::InvalidQuery(_))));
        let legacy = table()
            .where_json_contains("roles", json!(["editor"]))
            .count_column("*")
            .await;
        assert!(matches!(legacy, Err(DatabaseError::InvalidQuery(_))));
    } else {
        assert_eq!(object?, 2);
    }
    let invalid = table()
        .filter(col("preferences->theme\0bad").eq("dark"))
        .count_column("*")
        .await;
    assert!(matches!(invalid, Err(DatabaseError::InvalidQuery(_))));
    query!(connection, "DROP TABLE probe_model_json_accounts")
        .statement()
        .await?;
    Ok(())
}

fn configuration(mut config: JsonValue) -> BTreeMap<String, JsonValue> {
    config["prefix"] = "probe_".into();
    [(
        "database".into(),
        json!({"default":"main","connections":{"main":config}}),
    )]
    .into()
}

async fn connect_and_exercise(config: JsonValue, sqlite: bool) -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let repository = Arc::new(Repository::new(configuration(config)));
    let connection = DatabaseManager::new(repository, root.path()).connection(None)?;
    exercise(&connection, sqlite).await
}

#[tokio::test]
async fn sqlite_model_json() -> DatabaseResult<()> {
    connect_and_exercise(json!({"driver":"sqlite","database":":memory:"}), true).await
}

#[tokio::test]
async fn postgres_model_json() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    connect_and_exercise(json!({"url":url,"max_connections":1}), false).await
}

#[tokio::test]
async fn mysql_model_json() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    connect_and_exercise(json!({"url":url,"max_connections":1}), false).await
}

struct ModelJsonProbe(CommandDefinition);

impl Command for ModelJsonProbe {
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
            exercise(&Db::connection(None)?, false).await?;
            output.stdout.push_str("model JSON queries verified\n");
            Ok(0)
        })
    }
}

#[tokio::test]
async fn postgres_model_json_through_artisan() {
    const CHILD: &str = "TEST_MODEL_JSON_CHILD";
    if std::env::var_os("TEST_NEUTRAL_ARTISAN_POSTGRES_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    }
    if std::env::var_os(CHILD).is_some() {
        fn config(_: &Path, _: &Environment) -> Result<BTreeMap<String, JsonValue>, ConfigError> {
            let url = std::env::var("TEST_NEUTRAL_ARTISAN_POSTGRES_URL").unwrap();
            Ok(configuration(json!({"url":url,"max_connections":1})))
        }
        let root = tempfile::tempdir().unwrap();
        let mut app = Application::configure(root.path().to_path_buf())
            .with_config(config)
            .with_artisan_commands(|artisan| {
                artisan.add_command(Box::new(ModelJsonProbe(CommandDefinition::new(
                    clap::Command::new("db:model-json"),
                ))))
            })
            .create()
            .unwrap();
        app.boot().await.unwrap();
        assert_eq!(
            app.handle_command(&["db:model-json".into()]).await.unwrap(),
            0
        );
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "postgres_model_json_through_artisan",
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
            .any(|line| line.ends_with("model JSON queries verified")),
        "{stdout}"
    );
    assert!(output.stderr.is_empty());
}

#[tokio::test]
async fn sqlite_model_json_through_http() {
    fn config(_: &Path, _: &Environment) -> Result<BTreeMap<String, JsonValue>, ConfigError> {
        let mut config = configuration(json!({"driver":"sqlite","database":"accounts.sqlite"}));
        config.insert("app".into(), json!({"locale":"en", "debug":true}));
        Ok(config)
    }

    async fn matches() -> Result<String, HttpError> {
        let count = Account::query()?
            .filter(dark_email_subscribers())
            .count_column("*")
            .await?;
        Ok(count.to_string())
    }

    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("accounts.sqlite")).unwrap();
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(config)
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.get("/json-accounts", matches)?;
            Ok(())
        }))
        .create()
        .unwrap();
    app.boot().await.unwrap();
    app.scope(async { seed(&Db::connection(None).unwrap()).await.unwrap() })
        .await;
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/api/json-accounts",
        listener.local_addr().unwrap()
    );
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let response = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap()
        .get(url)
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body, "1");
    server.abort();
}
