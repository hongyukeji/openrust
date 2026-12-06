use openrust::{
    auth::RememberToken,
    contracts::{container::Container as _, foundation::Application as _},
    database::{
        DatabaseManager, Value,
        eloquent::{ModelMetadata, ModelState},
    },
    foundation::configuration::Routing,
    hash::{self, PasswordHash},
    http::{Body, HttpError, Json},
    model::{Column, Model, create},
    routing::Router,
    testing::TestApp,
};
use serde_json::json;

const TOKEN: &str = "fixture-remember-token";

struct Credential(ModelState);

impl Credential {
    const ID: Column<Self, i64> = Column::new("id");
    const PASSWORD: Column<Self, PasswordHash> = Column::new("password");
    const REMEMBER_TOKEN: Column<Self, Option<RememberToken>> = Column::new("remember_token");
}

impl Model for Credential {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("typed_credentials")
            .incrementing(false)
            .timestamps(None, None)
            .fillable(&["id", "password", "remember_token"])
            .hidden(&["password", "remember_token"]);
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

async fn store(Json(password): Json<String>) -> Result<Json<serde_json::Value>, HttpError> {
    let password = hash::make(password).await?;
    let credential = create!(Credential {
        id: 1,
        password,
        remember_token: RememberToken::from(TOKEN),
    })
    .await?;
    Ok(Json(json!(credential.to_array()?)))
}

async fn verify(Json(password): Json<String>) -> Result<Json<serde_json::Value>, HttpError> {
    let row = Credential::find_or_fail(1).await?;
    let password_hash = PasswordHash::try_from(row.get_attribute("password").unwrap())?;
    let remember_token = RememberToken::try_from(row.get_attribute("remember_token").unwrap())?;
    assert_eq!(format!("{password_hash:?}"), "PasswordHash([redacted])");
    assert_eq!(format!("{remember_token:?}"), "RememberToken([redacted])");
    assert_eq!(remember_token.as_str(), TOKEN);
    Ok(Json(json!({
        "matches": hash::check(password, &password_hash).await,
        "needs_rehash": hash::needs_rehash(&password_hash),
        "rejects_malformed": !hash::check("anything", "invalid hash").await,
    })))
}

#[tokio::test]
async fn native_credentials_use_the_active_hasher_and_round_trip_in_text_columns() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                let database = std::env::var("TEST_MYSQL_URL")
                    .or_else(|_| std::env::var("TEST_POSTGRES_URL"))
                    .map(|url| json!({"url":url}))
                    .unwrap_or_else(|_| json!({"driver":"sqlite","database":":memory:"}));
                let driver = std::env::var("TEST_TYPED_HASH_DRIVER").unwrap_or("bcrypt".into());
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    (
                        "database".into(),
                        json!({"default":"test","connections":{"test":database}}),
                    ),
                    (
                        "hashing".into(),
                        json!({
                            "driver":driver,"bcrypt":{"rounds":4},
                            "argon":{"memory":1024,"time":2,"threads":1}
                        }),
                    ),
                ]
                .into())
            })
            .with_routing(Routing::default().routes(|router: &mut Router| {
                router.post("/credentials", store)?;
                router.post("/verify", verify)?;
                Ok(())
            }))
    })
    .unwrap();
    app.boot().await.unwrap();
    let connection = app
        .app()
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    connection
        .statement(
            "CREATE TABLE typed_credentials (id INTEGER PRIMARY KEY, password TEXT NOT NULL, remember_token VARCHAR(128))",
            &[],
        )
        .await
        .unwrap();
    let post = |path, password: &str| {
        http::Request::post(path)
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .body(Body::from(json!(password).to_string()))
            .unwrap()
    };
    app.call(post("/credentials", &"密".repeat(25)))
        .await
        .unwrap()
        .assert_status(422);
    let password = "密".repeat(24);
    app.call(post("/credentials", &password))
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(&json!({"id":1}));
    for (input, expected) in [(&password, true), (&"wrong".to_string(), false)] {
        app.call(post("/verify", input))
            .await
            .unwrap()
            .assert_ok()
            .assert_exact_json(&json!({
                "matches":expected,"needs_rehash":false,"rejects_malformed":true
            }));
    }

    let row = connection
        .table("typed_credentials")
        .first_row()
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(row.get("password"), Some(Value::Text(hash)) if hash.starts_with('$')));
    assert_eq!(row.get("remember_token"), Some(&Value::from(TOKEN)));
    assert!(PasswordHash::try_from(&Value::Integer(1)).is_err());
    assert!(RememberToken::try_from(&Value::Null).is_err());
}
