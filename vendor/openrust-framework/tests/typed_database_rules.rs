use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};

use openrust::{
    contracts::http::Kernel as _,
    database::{DatabaseManager, query::Conditions},
    foundation::{Application, configuration::Routing, http::Kernel},
    prelude::*,
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

fn active() -> Conditions {
    Conditions::default().r#where("active", "=", 1)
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
