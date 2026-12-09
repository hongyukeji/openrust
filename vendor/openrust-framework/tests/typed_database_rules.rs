use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
    time::Duration,
};

use openrust::{
    contracts::http::Kernel as _,
    database::{
        DatabaseManager,
        eloquent::{Column, Model, ModelMetadata, ModelState},
        query::{Conditions, IntoCondition, col},
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    prelude::*,
    validation::{Rule, RuleSet, Rules},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

fn active() -> Conditions {
    Conditions::default().r#where("active", "=", 1)
}

struct ActiveRows;

impl IntoCondition for ActiveRows {
    fn into_condition(self) -> Option<Conditions> {
        Some(col("active").eq(1))
    }
}

#[openrust::input]
#[validate(anyone)]
struct StorePost {
    #[serde(rename = "categoryId", alias = "category")]
    #[validate(required, exists("validation_categories", filter = active()))]
    category_id: u32,
    #[validate(required, unique("validation_posts", "headline", filter = active()))]
    title: String,
    #[validate(
        bail,
        max_items(20),
        each(exists("validation_categories", "category_id"))
    )]
    tags: Vec<u32>,
}

async fn create(Valid(input): Valid<StorePost>) -> Json<Value> {
    Json(json!({"category":input.category_id,"title":input.title,"tags":input.tags}))
}

#[openrust::input]
#[validate(anyone)]
struct Qualified {
    #[validate(exists("main.validation_categories", "category_id"))]
    id: u32,
}

async fn qualified(Valid(input): Valid<Qualified>) -> String {
    input.id.to_string()
}

fn configuration(base: &Path) -> BTreeMap<String, Value> {
    let connection = if let Ok(url) = std::env::var("TEST_MYSQL_URL") {
        json!({"driver":"mysql","url":url})
    } else if let Ok(url) = std::env::var("TEST_POSTGRES_URL") {
        json!({"driver":"postgres","url":url})
    } else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        json!({"driver":"sqlite","database":base.join("rules.sqlite")})
    };
    [
        ("app".into(), json!({"locale":"en","supported_locales":[]})),
        (
            "database".into(),
            json!({"default":"lookup","connections":{"lookup":connection}}),
        ),
    ]
    .into()
}

struct Category(ModelState);

impl Category {
    const ID: Column<Self, i64> = Column::new("id");
    const UNSIGNED_ID: Column<Self, u64> = Column::new("id");
    const LABEL: Column<Self, String> = Column::new("label");
}

impl Model for Category {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata =
            ModelMetadata::new("typed_model_categories").connection("catalog");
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

#[openrust::input]
#[validate(anyone)]
struct ModelLookup {
    #[serde(alias = "selected")]
    #[validate(exists(Category::ID, filter = active()))]
    category_id: Option<u32>,
    #[validate(required, unique(Category::LABEL).message("Choose another :attribute."))]
    label: String,
    #[validate(bail, max_items(4), each(exists(Category::ID)))]
    tags: Vec<i32>,
}

async fn model_lookup(Valid(input): Valid<ModelLookup>) -> Json<Value> {
    Json(json!({"category":input.category_id,"label":input.label,"tags":input.tags}))
}

fn model_builders(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = Rules::new()
            .field(
                "model",
                [Rule::exists(Category::UNSIGNED_ID).message("No model matches :attribute.")],
            )
            .field(
                "default",
                [Rule::exists_in::<u32>(
                    String::from("typed_default_categories"),
                    String::from("id"),
                )],
            )
            .field(
                "unique",
                [Rule::unique(Category::LABEL).message(":Attribute is already used here.")],
            )
            .field(
                "active_model",
                [Rule::exists(Category::UNSIGNED_ID)
                    .filter(ActiveRows)
                    .filter(None::<Conditions>)
                    .message("No active model matches.")],
            )
            .field(
                "active_unique",
                [Rule::unique(Category::LABEL)
                    .filter(Some(col("active").eq(1)))
                    .filter(col("id").gt(0))
                    .message("Active label is already used.")],
            )
            .field(
                "format",
                [Rule::exists_in::<i64>("typed_table_does_not_exist", "id")
                    .message("This only applies to lookup failures.")],
            )
            .field(
                "unique_format",
                [Rule::unique_in::<i64>("typed_table_does_not_exist", "id")
                    .message("This only applies to duplicate rows.")],
            );
        request.validate(RuleSet::try_from(rules)?).await?;
        Response::json(StatusCode::OK, json!({"verified":true}))
    })
}

fn model_configuration(base: &Path) -> BTreeMap<String, Value> {
    let mut setup = configuration(base);
    let database = setup.get_mut("database").unwrap();
    let catalog = database["connections"]["lookup"].clone();
    database["connections"]["catalog"] = catalog;
    database["connections"]["lookup"] =
        json!({"driver":"sqlite", "database":base.join("default.sqlite")});
    setup
}

#[tokio::test]
async fn typed_model_columns_bind_values_on_the_models_named_connection() {
    let data = tempfile::tempdir().unwrap();
    for file in ["rules.sqlite", "default.sqlite"] {
        std::fs::File::create(data.path().join(file)).unwrap();
    }
    let setup = model_configuration(data.path());
    let databases = DatabaseManager::new(
        Arc::new(openrust::config::Repository::new(setup)),
        data.path(),
    );
    let catalog = databases.connection(Some("catalog")).unwrap();
    let default = databases.connection(None).unwrap();
    for stmt in [
        "CREATE TABLE typed_model_categories (id BIGINT PRIMARY KEY, label VARCHAR(120) NOT NULL, active INTEGER NOT NULL)",
        "INSERT INTO typed_model_categories VALUES (1, 'taken', 1), (2, 'archived', 0)",
    ] {
        catalog.statement(stmt, &[]).await.unwrap();
    }
    for stmt in [
        "CREATE TABLE typed_default_categories (id BIGINT PRIMARY KEY)",
        "INSERT INTO typed_default_categories VALUES (8)",
        "CREATE TABLE typed_model_categories (id BIGINT PRIMARY KEY, label VARCHAR(120) NOT NULL, active INTEGER NOT NULL)",
        "INSERT INTO typed_model_categories VALUES (4, 'default', 1)",
    ] {
        default.statement(stmt, &[]).await.unwrap();
    }

    let app = Application::configure(data.path().into())
        .with_config(|base, _| Ok(model_configuration(base)))
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.post("/lookup", model_lookup)?;
            router.post("/builders", model_builders)?;
            Ok(())
        }))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/api", listener.local_addr().unwrap());
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap();
    let post = |path| {
        client
            .post(format!("{endpoint}/{path}"))
            .header("accept", "application/json")
    };

    let accepted = json!({"selected":1,"label":"unused","tags":[1,2]});
    let form = [
        ("selected", "1"),
        ("label", "unused"),
        ("tags[]", "1"),
        ("tags[]", "2"),
    ];
    for request in [post("lookup").json(&accepted), post("lookup").form(&form)] {
        let response = request.send().await.unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body, json!({"category":1,"label":"unused","tags":[1,2]}));
    }
    let absent = post("lookup")
        .json(&json!({"label":"unused","tags":[]}))
        .send()
        .await
        .unwrap();
    assert_eq!(absent.status(), 200, "{}", absent.text().await.unwrap());
    for id in [2, 4] {
        let response = post("lookup")
            .json(&json!({"selected":id,"label":"taken","tags":[2,4]}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 422);
        let body: Value = response.json().await.unwrap();
        assert_eq!(
            body["errors"]
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(["selected", "label", "tags.1"]),
            "{body}"
        );
        assert_eq!(body["errors"]["label"][0], "Choose another label.");
    }

    for response in [
        post("builders")
            .form(&[("model", "2"), ("default", "8"), ("unique", "default")])
            .send()
            .await
            .unwrap(),
        post("builders")
            .json(&json!({"model": 1}))
            .send()
            .await
            .unwrap(),
        post("builders")
            .json(&json!({"active_model":1,"active_unique":"archived"}))
            .send()
            .await
            .unwrap(),
        post("builders")
            .json(&json!({"unique":"not\0a PostgreSQL text binding"}))
            .send()
            .await
            .unwrap(),
    ] {
        assert_eq!(response.status(), 200, "{}", response.text().await.unwrap());
    }
    for (payload, key, expected) in [
        (
            json!({"model":u64::MAX}),
            "model",
            "No model matches model.",
        ),
        (
            json!({"model":[1]}),
            "model",
            "The model field must be an integer.",
        ),
        (
            json!({"format":"not an integer"}),
            "format",
            "The format field must be an integer.",
        ),
        (
            json!({"unique_format":"not an integer"}),
            "unique_format",
            "The unique format field must be an integer.",
        ),
        (
            json!({"default":"eight"}),
            "default",
            "The default field must be an integer.",
        ),
        (
            json!({"unique":"taken"}),
            "unique",
            "Unique is already used here.",
        ),
        (
            json!({"active_model":2}),
            "active_model",
            "No active model matches.",
        ),
        (
            json!({"active_unique":"taken"}),
            "active_unique",
            "Active label is already used.",
        ),
    ] {
        let response = post("builders").json(&payload).send().await.unwrap();
        assert_eq!(response.status(), 422);
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["errors"][key][0], expected, "{body}");
    }
    let missing = post("builders")
        .json(&json!({"format":1}))
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), 500);

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    catalog
        .statement("DROP TABLE typed_model_categories", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn declared_lookups_use_typed_values_inferred_columns_and_bound_filters() {
    let storage = tempfile::tempdir().unwrap();
    std::fs::File::create(storage.path().join("rules.sqlite")).unwrap();
    let config = configuration(storage.path());
    let sqlite = config["database"]["connections"]["lookup"]["driver"] == "sqlite";
    let db = DatabaseManager::new(
        Arc::new(openrust::config::Repository::new(config.clone())),
        storage.path(),
    )
    .connection(None)
    .unwrap();
    for statement in [
        "CREATE TABLE validation_categories (category_id INTEGER PRIMARY KEY, active INTEGER NOT NULL)",
        "CREATE TABLE validation_posts (headline VARCHAR(120) NOT NULL, active INTEGER NOT NULL)",
        "INSERT INTO validation_categories VALUES (1,1), (2,0)",
        "INSERT INTO validation_posts VALUES ('taken',1), ('archived',0)",
    ] {
        db.statement(statement, &[]).await.unwrap();
    }

    let app = Application::configure(storage.path().into())
        .with_config(|base, _| Ok(configuration(base)))
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.post("/posts", create)?;
            router.post("/qualified", qualified)?;
            Ok(())
        }))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api", listener.local_addr().unwrap());
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap();
    let post = |path| {
        client
            .post(format!("{base}/{path}"))
            .header("accept", "application/json")
    };

    let accepted = json!({"category":1,"title":"archived","tags":[2]});
    let form = [("categoryId", "1"), ("title", "archived"), ("tags[]", "2")];
    for request in [post("posts").json(&accepted), post("posts").form(&form)] {
        let response = request.send().await.unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body, accepted);
    }
    let response = post("posts")
        .json(&json!({"category":2,"title":"taken","tags":[1,99]}))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Value = response.json().await.unwrap();
    assert_eq!(status, 422, "{body}");
    for field in ["category", "title", "tags.1"] {
        assert!(body["errors"][field].is_array(), "{field}: {body}");
    }
    assert_eq!(body["errors"].as_object().unwrap().len(), 3);
    if sqlite {
        let response = post("qualified")
            .json(&json!({"id":2}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.text().await.unwrap(), "2");
    }

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    for table in ["validation_posts", "validation_categories"] {
        db.statement(&format!("DROP TABLE {table}"), &[])
            .await
            .unwrap();
    }
}
