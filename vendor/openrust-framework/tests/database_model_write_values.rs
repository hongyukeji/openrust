use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use openrust::{
    config::{ConfigError, Environment},
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    contracts::http::Kernel as _,
    database::{
        Connection, DatabaseError, DatabaseFuture, DatabaseResult, Db, Json, Value, Values,
        eloquent::{
            Column, Model, ModelMetadata, ModelState, NamedRelations,
            casts::AttributeCast,
            concerns::{ModelEvent, ModelEventListener, ModelEventResponse},
            relations::HasMany,
        },
        query,
        query::col,
        values,
    },
    encryption::Encrypted,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, Json as ResponseJson},
    routing::Router,
};
use serde_json::{Value as JsonValue, json};

struct Document(ModelState);
struct Tag(ModelState);

impl Document {
    const PRIVATE_NOTE: Column<Self, Option<Encrypted<String>>> = Column::new("private_note");
}

impl Model for Document {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata =
            ModelMetadata::new("write_documents").timestamps(None, Some("updated_at"));
        &META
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

    fn named_relations() -> NamedRelations<Self> {
        NamedRelations::default().nested("tags", || HasMany::<Self, Tag>::new("id", "document_id"))
    }

    fn casts() -> &'static [(&'static str, AttributeCast)] {
        const CASTS: &[(&str, AttributeCast)] = &[Document::PRIVATE_NOTE.encrypted_cast()];
        CASTS
    }
}

impl Model for Tag {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("write_tags").timestamps(None, None);
        &META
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

struct Events(Arc<AtomicUsize>);

impl ModelEventListener<Document> for Events {
    fn handle<'a>(
        &'a self,
        _: ModelEvent,
        _: &'a mut Document,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Box::pin(async { Ok(ModelEventResponse::Continue) })
    }
}

fn store_config(root: &Path, mut connection: JsonValue) {
    connection["prefix"] = json!("case_");
    std::fs::write(
        root.join("fixture-settings.json"),
        json!({
            "app":{"locale":"en"},
            "database":{"default":"update","connections":{"update":connection}},
        })
        .to_string(),
    )
    .unwrap();
}

fn config(root: &Path, _: &Environment) -> Result<BTreeMap<String, JsonValue>, ConfigError> {
    Ok(
        serde_json::from_slice(&std::fs::read(root.join("fixture-settings.json")).unwrap())
            .unwrap(),
    )
}

async fn seed(connection: &Connection) -> DatabaseResult<()> {
    let table = "CREATE TABLE case_write_documents (id BIGINT PRIMARY KEY, score BIGINT NOT NULL, preferences JSON NOT NULL, updated_at VARCHAR(32) NOT NULL, private_note TEXT)";
    let statement = if connection.get_driver_name() == "sqlite" {
        format!("{table} WITHOUT ROWID")
    } else {
        table.to_owned()
    };
    connection.statement(&statement, &[]).await?;
    query!(
        connection,
        "CREATE TABLE case_write_tags (id BIGINT PRIMARY KEY, document_id BIGINT, label TEXT)"
    )
    .statement()
    .await?;
    let preferences =
        Json(json!({"theme":"light", "settings":{"alerts":false}, "languages":["en","fr"]}));
    let initial = "2000-01-01 00:00:00";
    query!(connection, "INSERT INTO case_write_documents (id, score, preferences, updated_at) VALUES (1, 10, {preferences}, {initial}), (2, 20, {preferences}, {initial}), (3, 30, {preferences}, {initial}), (4, 40, {preferences}, {initial})").insert().await?;
    query!(
        connection,
        "INSERT INTO case_write_tags VALUES (1, 1, 'first'), (2, 2, 'selected'), (3, 3, 'selected')"
    )
    .insert()
    .await?;
    Ok(())
}

async fn dark_mode(document: &mut Document) -> DatabaseResult<()> {
    document
        .update_values(values! {
            "preferences->theme": "dark",
            "preferences->settings->alerts": true,
            "preferences->settings->note": Value::Null,
            "preferences->languages[1]": "de",
            score: (col("score") * 2) + 3,
        })
        .await
}

async fn preferences(connection: &Connection, id: i64) -> DatabaseResult<JsonValue> {
    let value = query!(
        connection,
        "SELECT preferences FROM case_write_documents WHERE id = {id}"
    )
    .scalar::<Json<JsonValue>>()
    .await?
    .unwrap();
    Ok(value.0)
}

async fn exercise(connection: &Connection, events: &AtomicUsize) -> DatabaseResult<()> {
    seed(connection).await?;
    let statements = Arc::new(AtomicUsize::new(0));
    let observed = statements.clone();
    connection.before_executing_with_transaction(move |_, _, _, _| {
        observed.fetch_add(1, Ordering::Relaxed);
        Box::pin(async { Ok(()) })
    });
    assert_eq!(Document::query()?.update_values(Values::new()).await?, 0);
    assert_eq!(statements.load(Ordering::Relaxed), 0);
    assert!(matches!(
        Document::query()?
            .update_values(values! { private_note: "plaintext" })
            .await,
        Err(DatabaseError::InvalidQuery(_))
    ));
    assert_eq!(statements.load(Ordering::Relaxed), 0);

    let mut document = Document::query()?
        .with_paths(&["tags"])?
        .find_or_fail(1)
        .await?;
    assert_eq!(document.to_array()?["tags"][0]["label"], "first");
    query!(
        connection,
        "UPDATE case_write_tags SET label = 'changed' WHERE id = 1"
    )
    .update()
    .await?;
    let previous_events = events.load(Ordering::Relaxed);
    dark_mode(&mut document).await?;
    assert_eq!(events.load(Ordering::Relaxed), previous_events);
    assert_eq!(document.get_raw_original("score"), Some(&23.into()));
    assert_eq!(document.get_attribute("score"), Some(&23.into()));
    assert_ne!(
        document.get_attribute("updated_at"),
        Some(&"2000-01-01 00:00:00".into())
    );
    assert_eq!(document.to_array()?["tags"][0]["label"], "changed");
    assert_eq!(
        preferences(connection, 1).await?,
        json!({
            "theme":"dark", "settings":{"alerts":true,"note":null}, "languages":["en","de"],
        })
    );

    let before = document.to_array()?;
    assert!(
        document
            .update_values(values! { missing_column: "bad", score: 999 })
            .await
            .is_err()
    );
    assert_eq!(document.to_array()?, before);
    assert!(document.update_values(values! { id: 99 }).await.is_err());
    assert_eq!(document.to_array()?, before);
    assert!(Document::find(99).await?.is_none());
    assert!(Document::find(1).await?.is_some());
    query!(
        connection,
        "UPDATE case_write_documents SET score = 26 WHERE id = 1"
    )
    .update()
    .await?;
    document.update_values(Values::new()).await?;
    assert_eq!(document.get_attribute("score"), Some(&26.into()));

    let rollback = Db::transaction::<()>(
        |_| {
            Box::pin(async {
                let mut current = Document::find_or_fail(1).await?;
                current.update_values(values! { score: 71 }).await?;
                assert_eq!(current.get_attribute("score"), Some(&71.into()));
                Err(DatabaseError::InvalidQuery("fixture rollback"))
            })
        },
        1,
    )
    .await;
    assert!(matches!(
        rollback,
        Err(DatabaseError::InvalidQuery("fixture rollback"))
    ));
    assert_eq!(
        Document::find_or_fail(1).await?.get_attribute("score"),
        Some(&26.into())
    );

    let affected = Document::query()?
        .join_columns("write_tags", "write_documents.id", "=", "write_tags.document_id")
        .filter(col("write_tags.label").eq("selected"))
        .order_by_column("write_documents.id", "asc").offset(1).limit(1)
        .update_values(values! { score: col("score") + 7, "preferences->theme": "selected", updated_at: "2001-01-01 00:00:00" }).await?;
    assert_eq!(affected, 1);
    assert_eq!(
        Document::find_or_fail(2).await?.get_attribute("score"),
        Some(&20.into())
    );
    let selected = Document::find_or_fail(3).await?;
    assert_eq!(selected.get_attribute("score"), Some(&37.into()));
    assert_eq!(
        selected.get_attribute("updated_at"),
        Some(&"2001-01-01 00:00:00".into())
    );
    assert_eq!(preferences(connection, 3).await?["theme"], "selected");

    let mut keys = connection
        .table("write_documents")
        .select(["id"])
        .filter(col("score").gt(36));
    let mut bulk = Document::query()?;
    bulk.where_in_sub("id", &mut keys)?;
    assert_eq!(
        bulk.update_values(values! { score: col("score") + 1 })
            .await?,
        2
    );
    assert_eq!(
        Document::find_or_fail(3).await?.get_attribute("score"),
        Some(&38.into())
    );
    assert_eq!(
        Document::find_or_fail(4).await?.get_attribute("score"),
        Some(&41.into())
    );

    let mut source = connection
        .table("write_tags")
        .select(["document_id"])
        .filter(col("id").eq(3));
    assert_eq!(
        Document::query()?
            .filter(col("id").eq(2))
            .update_values(values! { score: source.scalar_subquery()? })
            .await?,
        1
    );
    assert_eq!(
        Document::find_or_fail(2).await?.get_attribute("score"),
        Some(&3.into())
    );

    let invocations = Arc::new(AtomicUsize::new(0));
    let called = invocations.clone();
    assert_eq!(
        Document::query()?
            .before_query(move |query| {
                called.fetch_add(1, Ordering::Relaxed);
                Ok(query.order_by_column("id", "desc").offset(1).limit(1))
            })
            .update_values(values! { score: col("score") + 4 })
            .await?,
        1
    );
    assert_eq!(invocations.load(Ordering::Relaxed), 1);
    assert_eq!(
        Document::find_or_fail(3).await?.get_attribute("score"),
        Some(&42.into())
    );

    assert!(
        Document::query()?
            .group_by(["id"])
            .having_column("id", ">", 1)
            .update_values(values! { score: 100 })
            .await
            .is_err()
    );
    assert_eq!(
        Document::find_or_fail(4).await?.get_attribute("score"),
        Some(&41.into())
    );
    assert_eq!(
        Document::query()?
            .order_by_column("id", "asc")
            .offset(2)
            .update_values(values! { "preferences->theme": "after-offset" })
            .await?,
        2
    );
    assert_eq!(preferences(connection, 1).await?["theme"], "dark");
    assert_eq!(preferences(connection, 3).await?["theme"], "after-offset");
    assert_eq!(preferences(connection, 4).await?["theme"], "after-offset");
    query!(connection, "DROP TABLE case_write_tags")
        .statement()
        .await?;
    query!(connection, "DROP TABLE case_write_documents")
        .statement()
        .await?;
    Ok(())
}

async fn run(config_json: JsonValue) -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    store_config(root.path(), config_json);
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(config)
        .create()
        .unwrap();
    app.boot().await.unwrap();
    let events = Arc::new(AtomicUsize::new(0));
    for event in [
        ModelEvent::Saving,
        ModelEvent::Updating,
        ModelEvent::Updated,
        ModelEvent::Saved,
        ModelEvent::Retrieved,
    ] {
        Document::register_model_event(&app, event, Events(events.clone()))?;
    }
    app.scope(async { exercise(&Db::connection(None)?, &events).await })
        .await
}

#[tokio::test]
async fn sqlite_model_write_values() -> DatabaseResult<()> {
    run(json!({"driver":"sqlite","database":":memory:"})).await
}

#[tokio::test]
async fn postgres_model_write_values() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    for capacity in [100, 0] {
        run(json!({"url":url,"max_connections":2,"statement_cache_capacity":capacity})).await?;
    }
    Ok(())
}

#[tokio::test]
async fn mysql_model_write_values() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    run(json!({"url":url,"max_connections":2})).await
}

#[tokio::test]
async fn sqlite_model_write_values_through_http() {
    async fn update() -> Result<ResponseJson<JsonValue>, HttpError> {
        let mut document = Document::find_or_fail(1).await?;
        dark_mode(&mut document).await?;
        Ok(ResponseJson(json!({"document": document.to_array()?})))
    }

    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("updates.sqlite")).unwrap();
    store_config(
        root.path(),
        json!({"driver":"sqlite","database":"updates.sqlite"}),
    );
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(config)
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.patch("/document", update)?;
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
    let url = format!("http://{}/api/document", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
            kernel.clone().handle_transport(request)
        });
        axum::serve(listener, router).await.unwrap();
    });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    for expected_score in [23, 49] {
        let response = client.patch(&url).send().await.unwrap();
        let status = response.status();
        let body: JsonValue = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["document"]["score"], expected_score);
    }
    server.abort();
}

struct Probe(CommandDefinition);

impl Command for Probe {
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
            exercise(&Db::connection(None)?, &AtomicUsize::new(0)).await?;
            output.stdout.push_str("model value updates verified\n");
            Ok(0)
        })
    }
}

#[tokio::test]
async fn postgres_model_write_values_through_artisan() {
    const CHILD: &str = "TEST_MODEL_WRITE_VALUES_CHILD";
    if std::env::var_os("TEST_NEUTRAL_ARTISAN_POSTGRES_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    }
    if std::env::var_os(CHILD).is_some() {
        let url = std::env::var("TEST_NEUTRAL_ARTISAN_POSTGRES_URL").unwrap();
        let root = tempfile::tempdir().unwrap();
        store_config(root.path(), json!({"url":url,"max_connections":2}));
        let mut app = Application::configure(root.path().to_path_buf())
            .with_config(config)
            .with_artisan_commands(|artisan| {
                artisan.add_command(Box::new(Probe(CommandDefinition::new(clap::Command::new(
                    "db:update-model-values",
                )))))
            })
            .create()
            .unwrap();
        app.boot().await.unwrap();
        assert_eq!(
            app.handle_command(&["db:update-model-values".into()])
                .await
                .unwrap(),
            0
        );
        return;
    }
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "postgres_model_write_values_through_artisan",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        String::from_utf8_lossy(&result.stdout)
            .lines()
            .any(|line| line == "model value updates verified")
    );
    assert!(result.stderr.is_empty());
}
