use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};

use openrust::{
    contracts::http::Kernel as _,
    database::{
        DatabaseManager, DatabaseResult, Value,
        eloquent::{ModelMetadata, ModelState},
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, Json},
    model::{Column, Fill, FillValue, Model, create, update_filled},
    routing::Router,
    testing::TestApp,
    validation::{Sometimes, Valid},
};
use serde_json::{Value as JsonValue, json};

struct Post(ModelState);

impl Post {
    const ID: Column<Self, i64> = Column::new("id");
    const HEADLINE: Column<Self, String> = Column::new("headline");
    const SUMMARY: Column<Self, Option<String>> = Column::new("summary");
    const SOURCE: Column<Self, String> = Column::new("source");
}

impl Model for Post {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static MODEL: ModelMetadata = ModelMetadata::new("validation_fill_posts")
            .incrementing(false)
            .timestamps(None, None)
            .fillable(&["id", "headline", "summary", "source"]);
        &MODEL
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

#[openrust::input(fills = Post)]
#[validate(anyone)]
struct StorePost {
    #[serde(alias = "heading")]
    #[fill(column = "headline")]
    #[validate(required, max_length(60))]
    #[transform(lowercase)]
    title: String,
    summary: Sometimes<Option<String>>,
    source: String,
    #[fill(skip)]
    #[validate(required)]
    confirm: bool,
}

#[openrust::input(fills = Post)]
#[validate(anyone)]
struct PatchPost {
    summary: Sometimes<Option<String>>,
}

#[derive(Fill)]
#[fills(Post)]
struct Headline {
    headline: OwnedHeadline,
}

struct OwnedHeadline(String);

impl FillValue<String> for OwnedHeadline {
    fn fill_value(self) -> DatabaseResult<Value> {
        Ok(self.0.into())
    }
}

async fn store(Valid(form): Valid<StorePost>) -> Result<Json<JsonValue>, HttpError> {
    let accepted = form.confirm;
    let post = create!(Post {
        id: 7,
        source: "web",
        ..&form
    })
    .await?;
    assert_eq!(
        post.get_attribute_value("headline")?,
        Some(Value::from(form.title.as_str()))
    );
    Ok(Json(json!({"title":form.title,"confirmed":accepted})))
}

async fn patch(Valid(form): Valid<PatchPost>) -> Result<Json<JsonValue>, HttpError> {
    let mut post = Post::find_or_fail(7).await?;
    let changed = update_filled(&mut post, form).await?;
    Ok(Json(json!({"saved":changed})))
}

async fn rename(Valid(form): Valid<StorePost>) -> Result<Json<JsonValue>, HttpError> {
    let mut post = Post::find_or_fail(7).await?;
    let update = Headline {
        headline: OwnedHeadline(form.title),
    };
    update_filled(&mut post, update).await?;
    Ok(Json(json!({"saved":true})))
}

fn settings(base: &Path) -> BTreeMap<String, JsonValue> {
    let connection = if let Ok(url) = std::env::var("TEST_MYSQL_URL") {
        json!({"driver":"mysql","url":url})
    } else if let Ok(url) = std::env::var("TEST_POSTGRES_URL") {
        json!({"driver":"postgres","url":url})
    } else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        json!({"driver":"sqlite","database":base.join("fill.sqlite")})
    };
    [
        ("app".into(), json!({"locale":"en","supported_locales":[]})),
        (
            "database".into(),
            json!({"default":"db","connections":{"db":connection}}),
        ),
    ]
    .into()
}

fn configure(
    app: openrust::foundation::configuration::ApplicationBuilder,
) -> openrust::foundation::configuration::ApplicationBuilder {
    app.with_config(|base, _| Ok(settings(base)))
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.post("/posts", store)?;
            router.patch("/posts", patch)?;
            router.put("/posts", rename)?;
            Ok(())
        }))
}

#[tokio::test]
async fn typed_fill_writes_only_declared_model_fields_over_http() {
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("fill.sqlite")).unwrap();
    let manager = DatabaseManager::new(
        Arc::new(openrust::config::Repository::new(settings(root.path()))),
        root.path(),
    );
    let db = manager.connection(None).unwrap();
    db.statement(
        "CREATE TABLE validation_fill_posts (id BIGINT PRIMARY KEY, headline VARCHAR(60) NOT NULL, summary VARCHAR(60), source VARCHAR(20) NOT NULL, is_admin INTEGER NOT NULL DEFAULT 0)",
        &[],
    ).await.unwrap();

    let app = configure(Application::configure(root.path().into()))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/posts", listener.local_addr().unwrap());
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap();
    let records = || {
        db.select(
            "SELECT headline, summary, source, is_admin FROM validation_fill_posts",
            &[],
        )
    };

    let invalid = client
        .post(&url)
        .header("accept", "application/json")
        .json(&json!({"summary":"not written","source":"request","confirm":true}))
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), 422);
    assert!(records().await.unwrap().is_empty());
    let created = client.post(&url).header("accept", "application/json")
        .json(&json!({"heading":"MERGED","summary":"original","source":"request","confirm":true,"is_admin":1}))
        .send().await.unwrap();
    let status = created.status();
    let body: JsonValue = created.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body, json!({"title":"merged","confirmed":true}));
    let rows = records().await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get("headline"), Some(&Value::from("merged")));
    assert_eq!(rows[0].get("summary"), Some(&Value::from("original")));
    assert_eq!(rows[0].get("source"), Some(&Value::from("web")));
    assert_eq!(rows[0].get("is_admin"), Some(&Value::Integer(0)));

    let unchanged = client
        .patch(&url)
        .json(&json!({"is_admin":1}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        unchanged.status(),
        200,
        "{}",
        unchanged.text().await.unwrap()
    );
    assert_eq!(
        records().await.unwrap()[0].get("summary"),
        Some(&Value::from("original"))
    );
    let cleared = client
        .patch(&url)
        .json(&json!({"summary":null}))
        .send()
        .await
        .unwrap();
    assert_eq!(cleared.status(), 200, "{}", cleared.text().await.unwrap());
    assert_eq!(
        records().await.unwrap()[0].get("summary"),
        Some(&Value::Null)
    );

    let renamed = client
        .put(&url)
        .form(&[("heading", "FORM"), ("source", "form"), ("confirm", "true")])
        .send()
        .await
        .unwrap();
    assert_eq!(renamed.status(), 200, "{}", renamed.text().await.unwrap());
    assert_eq!(
        records().await.unwrap()[0].get("headline"),
        Some(&Value::from("form"))
    );

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    let mut app = TestApp::create(configure).unwrap();
    let output = app.artisan(["route:list", "--json"]).await;
    output.assert_successful();
    assert!(output.stdout.contains("api/posts"));
}
