#![cfg(feature = "sanctum")]

use std::sync::{Arc, Mutex};

use axum::{extract::State, handler::Handler as _};
use jiff::{SignedDuration, Timestamp};
use openrust::{
    auth::{AuthIdentifier, AuthManager, Authenticated},
    contracts::{
        auth::{Authenticatable, StatefulGuard as _},
        config::Repository,
        container::Container as _,
        foundation::Application as _,
        http::{Kernel as _, Middleware},
        session::Session as _,
    },
    database::{
        Connection, DatabaseFuture, DatabaseManager, DatabaseResult, Value as SqlValue,
        eloquent::{
            Attributes, Builder, Model, ModelMetadata, ModelState, Scope, UniqueId,
            casts::{Attribute, AttributeCast},
            concerns::{ModelEvent, ModelEventListener, ModelEventResponse},
            relations::{MorphMap, MorphMapEntry},
        },
    },
    events::Dispatcher,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{BorrowedNext, HttpError, HttpFuture, Json, Method, Request, Response, StatusCode},
    routing::{RouteGroup, RoutingError},
    sanctum::{
        AccessToken, DefaultPersonalAccessToken, HasApiTokens, PersonalAccessTokenModel, Sanctum,
        TokenAuthenticated,
    },
    support::facades::{Auth, Route},
    testing::TestApp,
};
use reqwest::{Client, header};
use serde_json::{Value, json};
use tokio::net::TcpListener;

#[derive(Clone)]
struct User<const SERVICE: bool = false, const TEXT: u8 = 0>(ModelState);

struct CustomToken<const KEY: u8 = 0>(ModelState);
impl<const KEY: u8> Model for CustomToken<KEY> {
    type Key = ::openrust::database::Value;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("custom_sanctum_tokens")
            .connection("token_fixture")
            .hidden(&["updated_at"])
            .appends(&["display_name"]);
        static UUID_META: ModelMetadata = ModelMetadata::new("custom_sanctum_tokens")
            .connection("token_fixture")
            .hidden(&["updated_at"])
            .appends(&["display_name"])
            .primary_key("token_id")
            .unique_id(UniqueId::Uuid);
        static ULID_META: ModelMetadata = ModelMetadata::new("custom_sanctum_tokens")
            .connection("token_fixture")
            .hidden(&["updated_at"])
            .appends(&["display_name"])
            .primary_key("token_id")
            .unique_id(UniqueId::Ulid);
        match KEY {
            1 => &UUID_META,
            2 => &ULID_META,
            _ => &META,
        }
    }
    fn casts() -> &'static [(&'static str, AttributeCast)] {
        &[("last_used_at", AttributeCast::Timestamp)]
    }

    fn attribute(name: &str) -> Option<Attribute> {
        match name {
            "display_name" => Some(Attribute::get(|_, values| {
                let Some(SqlValue::Text(name)) = values.get("name") else {
                    return Ok(SqlValue::Null);
                };
                Ok(format!("Token {}", name.trim_start_matches("stored:")).into())
            })),
            "name" => Some(Attribute::make(
                Some(|value, _| {
                    let Some(SqlValue::Text(name)) = value else {
                        panic!("expected token name")
                    };
                    Ok(name.strip_prefix("stored:").unwrap().into())
                }),
                Some(|value, _| {
                    let SqlValue::Text(name) = value else {
                        panic!("expected token name")
                    };
                    Ok(Attributes::from([(
                        "name".into(),
                        format!("stored:{name}").into(),
                    )]))
                }),
            )),
            "abilities" => Some(Attribute::get(|value, _| {
                let mut abilities: Vec<String> = match value {
                    Some(SqlValue::Text(value)) => serde_json::from_str(value).unwrap(),
                    Some(SqlValue::Json(value)) => serde_json::from_value(value.clone()).unwrap(),
                    _ => panic!("expected serialized token abilities"),
                };
                if abilities.iter().any(|ability| ability == "read") {
                    abilities.push("write".into());
                }
                Ok(SqlValue::Json(json!(abilities)))
            })),
            _ => None,
        }
    }

    fn global_scopes() -> &'static [(&'static str, &'static dyn Scope<Self>)] {
        &[("visible", &VisibleToken)]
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

impl<const KEY: u8> PersonalAccessTokenModel for CustomToken<KEY> {
    fn find_token<'a>(
        mut query: Builder<'static, Self>,
        connection: &'a Connection,
        credential: &'a str,
    ) -> impl Future<Output = DatabaseResult<Option<Self>>> + Send + 'a {
        if let Some(credential) = credential.strip_prefix("lookup:") {
            query.r#where("name", "=", "stored:read");
            Self::find_token_by_digest(query, connection, credential)
        } else {
            Self::find_token_by_digest(query, connection, credential)
        }
    }
}

struct VisibleToken;

impl<const KEY: u8> Scope<CustomToken<KEY>> for VisibleToken {
    fn apply(&self, query: &mut Builder<'_, CustomToken<KEY>>) -> DatabaseResult<()> {
        query.r#where("name", "!=", "stored:hidden");
        Ok(())
    }
}

#[derive(Clone, Default)]
struct TokenEvents(Arc<Mutex<Vec<ModelEvent>>>);

impl TokenEvents {
    fn register<const KEY: u8>(&self, app: &Application) {
        use ModelEvent::*;
        for event in [
            Saving, Creating, Created, Saved, Retrieved, Updating, Updated, Deleting, Deleted,
        ] {
            CustomToken::<KEY>::register_model_event(app, event, self.clone()).unwrap();
        }
    }

    fn take(&self) -> Vec<ModelEvent> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

impl<const KEY: u8> ModelEventListener<CustomToken<KEY>> for TokenEvents {
    fn handle<'a>(
        &'a self,
        event: ModelEvent,
        token: &'a mut CustomToken<KEY>,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            self.0.lock().unwrap().push(event);
            let name = token.get_attribute("name");
            if (event == ModelEvent::Creating && name == Some(&SqlValue::from("stored:cancel")))
                || (event == ModelEvent::Deleting && name == Some(&SqlValue::from("stored:read")))
            {
                return Ok(ModelEventResponse::Cancel);
            }
            Ok(ModelEventResponse::Continue)
        })
    }
}

impl ModelEventListener<DefaultPersonalAccessToken> for TokenEvents {
    fn handle<'a>(
        &'a self,
        event: ModelEvent,
        token: &'a mut DefaultPersonalAccessToken,
        connection: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            self.0.lock().unwrap().push(event);
            if event == ModelEvent::Retrieved {
                match token.get_attribute("name").and_then(|value| match value {
                    SqlValue::Text(name) => Some(name.as_str()),
                    _ => None,
                }) {
                    Some("race-scope") => {
                        connection
                            .statement(
                                "UPDATE personal_access_tokens SET abilities = ? WHERE name = ?",
                                &["[\"READ\"]".into(), "race-scope".into()],
                            )
                            .await?;
                    }
                    Some("race-revoke") => {
                        connection
                            .statement(
                                "DELETE FROM personal_access_tokens WHERE name = ?",
                                &["race-revoke".into()],
                            )
                            .await?;
                    }
                    _ => {}
                }
            }
            Ok(ModelEventResponse::Continue)
        })
    }
}

struct CustomCsrf;

impl Middleware for CustomCsrf {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if request.method() == Method::POST && !request.headers().contains_key("x-custom-csrf")
            {
                return Ok(Response::empty(StatusCode::IM_A_TEAPOT));
            }
            Ok(next.run(request).await)
        })
    }
}

impl<const SERVICE: bool, const TEXT: u8> Model for User<SERVICE, TEXT> {
    type Key = ::openrust::database::Value;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static USERS: ModelMetadata = ModelMetadata::new("sanctum_users")
            .timestamps(None, None)
            .incrementing(false);
        static SERVICES: ModelMetadata =
            ModelMetadata::new("sanctum_services").timestamps(None, None);
        if SERVICE { &SERVICES } else { &USERS }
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

impl<const SERVICE: bool, const TEXT: u8> Authenticatable for User<SERVICE, TEXT> {
    fn get_auth_identifier_name(&self) -> &str {
        "id"
    }
    fn get_auth_identifier(&self) -> AuthIdentifier {
        self.get_key().unwrap().try_into().unwrap()
    }
    fn get_auth_password_name(&self) -> &str {
        "password"
    }
    fn get_auth_password(&self) -> Option<&str> {
        match self.get_attribute("password") {
            Some(openrust::database::Value::Text(password)) => Some(password),
            _ => None,
        }
    }
    fn get_remember_token(&self) -> Option<&str> {
        None
    }
    fn set_remember_token(&mut self, _: Option<String>) {}
    fn get_remember_token_name(&self) -> &str {
        "remember_token"
    }
}

impl<const SERVICE: bool, const KEY: u8> HasApiTokens for User<SERVICE, KEY> {}

async fn typed_user(Authenticated(user): Authenticated<User>) -> Json<Value> {
    Json(json!({"user": user.get_auth_identifier()}))
}

fn api() -> Result<(), RoutingError> {
    Route::group(
        RouteGroup::new().middleware_name("auth:restricted"),
        |router| {
            router.get("/restricted", whoami);
            Ok(())
        },
    )?;
    Route::group(
        RouteGroup::new().middleware_name("auth:sanctum"),
        |router| {
            router.get("/user", whoami);
            router.get("/typed-user", typed_user);
            router
                .get("/all", whoami)
                .middleware_name("abilities:read,write");
            router
                .get("/any", whoami)
                .middleware_name("ability:write,read");
            router
                .get("/scopes", whoami)
                .middleware_name("scopes:read,write");
            router
                .get("/scope", whoami)
                .middleware_name("scope:write,read");
            router.post("/user", whoami);
            Ok(())
        },
    )
}

fn web<const KEY: u8>() -> Result<(), RoutingError> {
    Route::post("/login", login::<KEY>)?;
    Ok(())
}

fn login<const KEY: u8>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut guard = Auth::session_guard(request, Some("web"))?;
        let id = if KEY != 0 {
            AuthIdentifier::from("2")
        } else {
            AuthIdentifier::from(2_u64)
        };
        guard.login_using_id(&id, false).await?;
        if request.headers().contains_key("x-test-missing-fingerprint") {
            request.session_mut()?.forget(&["password_hash_web"]);
        }
        if request
            .headers()
            .contains_key("x-test-previous-fingerprint")
        {
            use aws_lc_rs::hmac;
            let key = hmac::Key::new(hmac::HMAC_SHA256, &[b'b'; 32]);
            let tag = hmac::sign(&key, b"old-hash");
            request
                .session_mut()?
                .put("password_hash_web", json!(tag.as_ref()))?;
        }
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn whoami(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = Auth::user(request)
            .await?
            .ok_or(HttpError::Unauthenticated)?;
        let token = match AccessToken::current_access_token(request) {
            Some(AccessToken::Personal(token)) => json!(token.id),
            Some(AccessToken::Transient) => json!("session"),
            Some(AccessToken::Test(_)) => json!("test"),
            None => Value::Null,
        };
        Response::json(
            StatusCode::OK,
            json!({"user":user.get_auth_identifier(),"token":token}),
        )
    })
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

async fn start(app: Application) -> (String, tokio::task::JoinHandle<()>) {
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    (format!("http://{address}"), server)
}

fn cookie(response: &reqwest::Response, name: &str) -> String {
    response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|value| value.to_str().unwrap())
        .find(|line| line.starts_with(&format!("{name}=")))
        .unwrap()
        .to_owned()
}

fn value(cookie: &str) -> &str {
    cookie.split(';').next().unwrap().split_once('=').unwrap().1
}

fn xsrf_header(cookie: &str) -> String {
    percent_encoding::percent_decode_str(value(cookie))
        .decode_utf8()
        .unwrap()
        .into_owned()
}

async fn verify<const KEY: u8>(database: Value, stateful: bool, custom_csrf: bool) {
    verify_with_fingerprints::<KEY>(database, stateful, custom_csrf, false).await;
}
async fn verify_with_fingerprints<const KEY: u8>(
    database: Value,
    stateful: bool,
    custom_csrf: bool,
    fingerprints: bool,
) {
    let root = tempfile::tempdir().unwrap();
    let mut database = database;
    // 两个具名连接必须指向同一数据库，不能分别创建独立的内存库。
    if custom_csrf && database.get("driver").and_then(Value::as_str) == Some("sqlite") {
        let path = root.path().join("sanctum.sqlite");
        std::fs::File::create(&path).unwrap();
        database["database"] = json!(path);
    }
    if fingerprints {
        std::fs::write(root.path().join("strict-fingerprints"), "").unwrap();
    }
    if custom_csrf {
        std::fs::write(root.path().join("custom-csrf"), "").unwrap();
    }
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(|root, _| Ok([
            ("app".into(), json!({"key":"a".repeat(32),"debug":true,"locale":"en"})),
            ("session".into(), json!({"driver":"array","cookie":"sanctum_test","lottery":[0,100],"same_site":"strict","http_only":false})),
            ("sanctum".into(), json!({"stateful":format!("spa.example:8443{}", Sanctum::current_request_host()),"expiration":5,"token_prefix":"fixture_",
                "middleware": if root.join("custom-csrf").is_file() {
                    json!({"validate_csrf_token":"custom-csrf"})
                } else { json!({}) }})),
            ("auth".into(), json!({
                "session_fingerprint_on_login":root.join("strict-fingerprints").is_file(),
                "guards":{"web":{"driver":"session","provider":"users"},"sanctum":{"provider":null},"restricted":{"driver":"sanctum","provider":"users"}},
                "providers":{"users":{"driver":"eloquent","model":"SanctumUser"}}
            })),
        ].into()))
        .with_middleware(move |middleware, _| {
            // app.url 用于验证 SPA 域名，实际 HTTP 监听在回环地址。
            middleware.trust_hosts(&[r"^127\.0\.0\.1$"], false).unwrap();
            if stateful { middleware.stateful_api(); }
            middleware.alias("custom-csrf", Arc::new(CustomCsrf));
        })
        .with_route_files(Routing::default().api(api).web(web::<KEY>))
        .create();
    app.boot().await.unwrap();
    let config = app.container().get::<dyn Repository>("config").unwrap();
    config.set("database.default", json!("fixture")).unwrap();
    config
        .set("database.connections.fixture", database.clone())
        .unwrap();
    let auth = app.container().make::<AuthManager>().unwrap();
    auth.register_sanctum_model::<User<false, KEY>>("SanctumUser");
    auth.register_sanctum_model::<User<true>>("ServiceAccount");
    auth.register_model::<User<false, 9>>("WithoutTokens");
    MorphMap::morph_map(
        &app,
        [
            MorphMapEntry::model::<User<false, KEY>>("users_alias"),
            MorphMapEntry::model::<User<true>>("services_alias"),
        ],
        true,
    )
    .unwrap();
    if custom_csrf {
        config
            .set("database.connections.token_fixture", database.clone())
            .unwrap();
    }
    if custom_csrf {
        config.set("app.timezone", json!("Asia/Shanghai")).unwrap();
    }
    let fixture_config = database;
    let database = app.container().make::<DatabaseManager>().unwrap();
    let db = database.connection(None).unwrap();
    let sanctum = app.container().make::<Sanctum>().unwrap();
    let model_events = TokenEvents::default();
    assert_eq!(
        sanctum.personal_access_token_model(),
        std::any::type_name::<DefaultPersonalAccessToken>()
    );
    assert_eq!(sanctum.current_application_url_with_port(), "");
    for (url, suffix) in [
        ("https://Example.test:443/api?x=1", ",Example.test:443"),
        ("http://[::1]:8123/app", ",[::1]:8123"),
        ("https://example.test/path", ",example.test"),
    ] {
        config.set("app.url", json!(url)).unwrap();
        assert_eq!(sanctum.current_application_url_with_port(), suffix);
    }
    if KEY == 2 {
        config
            .set("app.url", json!("https://spa.example:8443/frontend"))
            .unwrap();
        config.set("sanctum", json!({
            "expiration":5,"token_prefix":"fixture_","guard":["web","restricted"],"middleware":{"validate_csrf_token":"custom-csrf"}
        })).unwrap();
    }
    let token_table = if custom_csrf {
        model_events.register::<KEY>(&app);
        sanctum.use_personal_access_token_model::<CustomToken<KEY>>();
        assert_eq!(
            sanctum.personal_access_token_model(),
            std::any::type_name::<CustomToken<KEY>>()
        );
        "custom_sanctum_tokens"
    } else {
        use ModelEvent::*;
        for event in [
            Saving, Creating, Created, Saved, Retrieved, Updating, Updated, Deleting, Deleted,
        ] {
            DefaultPersonalAccessToken::register_model_event(&app, event, model_events.clone())
                .unwrap();
        }
        "personal_access_tokens"
    };
    db.statement("DROP TABLE IF EXISTS sanctum_users", &[])
        .await
        .unwrap();
    let user_key_type = if KEY != 0 { "VARCHAR(36)" } else { "BIGINT" };
    db.statement(
        &format!("CREATE TABLE sanctum_users (id {user_key_type} PRIMARY KEY, password VARCHAR(255) NOT NULL)"),
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "INSERT INTO sanctum_users VALUES (1, 'first-hash'), (2, 'old-hash')",
        &[],
    )
    .await
    .unwrap();
    let token_key = if KEY != 0 { "token_id" } else { "id" };
    let service_owner = if KEY != 0 {
        AuthIdentifier::from("d9428888-122b-4c26-9713-89ee9a1623d6")
    } else {
        AuthIdentifier::from(2_u64)
    };
    db.statement("DROP TABLE IF EXISTS sanctum_services", &[])
        .await
        .unwrap();
    let service_key_type = if KEY != 0 { "VARCHAR(36)" } else { "BIGINT" };
    db.statement(
        &format!("CREATE TABLE sanctum_services (id {service_key_type} PRIMARY KEY, password VARCHAR(255) NOT NULL)"),
        &[],
    ).await.unwrap();
    db.statement(
        "INSERT INTO sanctum_services VALUES (?, 'service-hash')",
        &[service_owner.clone().into()],
    )
    .await
    .unwrap();
    let mut schema = db.get_schema_builder();
    schema.drop_if_exists(token_table).await.unwrap();
    schema
        .create(token_table, |table| {
            if KEY != 0 {
                if KEY == 2 {
                    table.ulid(token_key);
                } else {
                    table.uuid(token_key);
                }
                table.primary(&[token_key], None);
            } else {
                table.id();
            }
            table.string("tokenable_type", 255);
            if KEY != 0 {
                table.string("tokenable_id", 36);
            } else {
                table.unsigned_big_integer("tokenable_id");
            }
            table.text("name");
            table.string("token", 64).unique();
            table.text("abilities");
            table.timestamp("last_used_at", 0).nullable();
            table.timestamp("expires_at", 0).nullable();
            table.timestamps();
        })
        .await
        .unwrap();
    let owner = |id: u64| {
        if KEY != 0 {
            AuthIdentifier::from(id.to_string())
        } else {
            AuthIdentifier::from(id)
        }
    };
    let tokens = sanctum.personal_access_tokens(&database, "").unwrap();
    let read = tokens
        .create_token("users_alias", owner(1), "read", &["read"], None)
        .await
        .unwrap();
    assert!(
        read.plain_text_token
            .split_once('|')
            .unwrap()
            .1
            .starts_with("fixture_")
    );
    assert_eq!(
        model_events.take(),
        [
            ModelEvent::Saving,
            ModelEvent::Creating,
            ModelEvent::Created,
            ModelEvent::Saved
        ]
    );
    assert!(read.access_token.updated_at.is_some());
    if custom_csrf {
        assert_eq!(read.access_token.name, "read");
        assert!(read.access_token.can("write"));
        let stored_name = db
            .table(token_table)
            .r#where(token_key, "=", SqlValue::from(read.access_token.id.clone()))
            .value_untyped("name")
            .await
            .unwrap();
        assert_eq!(stored_name, "stored:read".into());
        assert!(
            tokens
                .create_token("users_alias", owner(1), "cancel", &["read"], None)
                .await
                .is_err()
        );
        assert_eq!(
            model_events.take(),
            [ModelEvent::Saving, ModelEvent::Creating]
        );
        assert_eq!(db.table(token_table).count_column("*").await.unwrap(), 1);
    }
    if KEY != 0 {
        let (key, secret) = read.plain_text_token.split_once('|').unwrap();
        if KEY == 2 {
            assert!(ulid::Ulid::from_string(key).is_ok());
        } else {
            assert!(uuid::Uuid::parse_str(key).is_ok());
        }
        assert_eq!(read.access_token.id, AuthIdentifier::String(key.into()));
        assert_eq!(
            tokens.find_token(secret).await.unwrap().unwrap().id,
            read.access_token.id
        );
        for invalid in ["not-a-uuid", "1"] {
            assert!(
                tokens
                    .find_token(&format!("{invalid}|{secret}"))
                    .await
                    .unwrap()
                    .is_none()
            );
        }
        model_events.take();
    }
    let full = tokens
        .create_token("SanctumUser", owner(1), "full", &["*"], None)
        .await
        .unwrap();
    let expired = tokens
        .create_token(
            "SanctumUser",
            owner(1),
            "expired",
            &["*"],
            Some(Timestamp::now() - SignedDuration::from_secs(10)),
        )
        .await
        .unwrap();
    let aged = tokens
        .create_token("SanctumUser", owner(1), "aged", &["*"], None)
        .await
        .unwrap();
    db.statement(
        &format!(
            "UPDATE {token_table} SET created_at = '2020-01-01 00:00:00' WHERE {token_key} = ?"
        ),
        &[SqlValue::from(aged.access_token.id.clone())],
    )
    .await
    .unwrap();
    let wrong_type = tokens
        .create_token("AnotherUser", owner(1), "wrong", &["*"], None)
        .await
        .unwrap();
    let service = tokens
        .create_token(
            "services_alias",
            service_owner.clone(),
            "service",
            &["*"],
            None,
        )
        .await
        .unwrap();
    assert_eq!(service.access_token.tokenable_id, service_owner);
    let missing = tokens
        .create_token("SanctumUser", owner(3), "missing", &["*"], None)
        .await
        .unwrap();

    let mut fresh_user = User::<false, KEY>::new_instance_on(&db, Attributes::new()).unwrap();
    fresh_user.set_attribute("id", SqlValue::from(owner(4)));
    fresh_user.set_attribute("password", "new-user-password");
    assert!(fresh_user.save().await.unwrap());
    assert!(fresh_user.state().was_recently_created());
    let mut test_app = TestApp::create(|builder| builder).unwrap();
    let fresh_user = Sanctum::acting_as(&mut test_app, fresh_user, &[], None);
    assert!(!fresh_user.state().was_recently_created());
    assert!(fresh_user.state().exists());

    let relation = fresh_user.tokens(&sanctum, &database).unwrap();
    let issued = fresh_user
        .create_token(&sanctum, &database, "related", &["read"], None)
        .await
        .unwrap();
    let payload: Value = serde_json::from_str(&issued.to_json().unwrap()).unwrap();
    assert_eq!(payload, issued.to_array().unwrap());
    assert_eq!(payload["plainTextToken"], issued.plain_text_token.as_str());
    assert_eq!(
        payload["accessToken"][token_key],
        json!(issued.access_token.id)
    );
    if custom_csrf {
        assert_eq!(payload["accessToken"]["display_name"], "Token related");
        assert!(payload["accessToken"].get("updated_at").is_none());
    } else {
        assert!(payload["accessToken"]["updated_at"].is_string());
    }
    assert!(payload["accessToken"].get("token").is_none());
    assert_eq!(issued.access_token.tokenable_type, "users_alias");
    assert_eq!(issued.access_token.tokenable_id, owner(4));
    let morphs = app.container().make::<MorphMap>().unwrap();
    let related_owner = issued
        .access_token
        .tokenable(&auth, &morphs)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        json!(related_owner.get_auth_identifier()),
        json!(fresh_user.get_auth_identifier())
    );
    let related = relation.get().await.unwrap_or_else(|error| {
        let mut causes = Vec::new();
        let mut current: Option<&dyn std::error::Error> = Some(&error);
        while let Some(cause) = current {
            causes.push(cause.to_string());
            current = cause.source();
        }
        panic!("Sanctum归属查询失败：{}", causes.join(" -> "));
    });
    assert_eq!(related.len(), 1);
    let case_variant = tokens
        .create_token("USERS_ALIAS", owner(4), "related", &["read"], None)
        .await
        .unwrap();
    async fn verify_typed<T: PersonalAccessTokenModel, const KEY: u8>(
        user: &User<false, KEY>,
        db: &Connection,
        database: &DatabaseManager,
        sanctum: &Sanctum,
        other_owner: AuthIdentifier,
    ) {
        let mut chain = user.tokens_query::<T>(sanctum, database).unwrap();
        chain.r#where("name", "=", "nonexistent").or_where(
            "tokenable_id",
            "=",
            SqlValue::from(other_owner),
        );
        assert!(chain.get_collection().await.unwrap().is_empty());
        let mut chain = user.tokens_query::<T>(sanctum, database).unwrap();
        chain.r#where("name", "like", "%related");
        assert_eq!(chain.get_collection().await.unwrap().len(), 1);
        let relation = user.tokens_relation::<T>(sanctum).unwrap();
        let mut owners = User::<false, KEY>::query_on(db).with_named("tokens", relation);
        owners.where_key(SqlValue::from(user.get_auth_identifier()));
        let owner = owners.first().await.unwrap().unwrap();
        let tokens = owner
            .get_relation::<openrust::database::eloquent::RelatedCollection<T>>("tokens")
            .unwrap();
        assert_eq!(tokens.len(), 1);
    }
    app.call(
        openrust::container::Callback::new(&[], |_| async {
            if custom_csrf {
                verify_typed::<CustomToken<KEY>, KEY>(
                    &fresh_user,
                    &db,
                    &database,
                    &sanctum,
                    owner(1),
                )
                .await;
            } else {
                verify_typed::<DefaultPersonalAccessToken, KEY>(
                    &fresh_user,
                    &db,
                    &database,
                    &sanctum,
                    owner(1),
                )
                .await;
            }
            Ok(())
        }),
        Default::default(),
    )
    .await
    .unwrap();

    // 同一公开事务入口覆盖整数／UUID／ULID，以及自定义模型Scope、转换和取消事件。
    let transaction_connection = database
        .connection(Some(tokens.get_connection_name()))
        .unwrap();
    let probe = tokens
        .create_token(
            "transaction_owner",
            owner(999),
            "transaction",
            &["read"],
            None,
        )
        .await
        .unwrap();
    let mut transaction = transaction_connection.begin_transaction().await.unwrap();
    assert!(
        tokens
            .find_owned_in_transaction(
                &mut transaction,
                "TRANSACTION_OWNER",
                owner(999),
                probe.access_token.id.clone()
            )
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        tokens
            .find_owned_in_transaction(
                &mut transaction,
                "transaction_owner",
                owner(998),
                probe.access_token.id.clone()
            )
            .await
            .unwrap()
            .is_none()
    );
    let found = tokens
        .find_owned_in_transaction(
            &mut transaction,
            "transaction_owner",
            owner(999),
            probe.access_token.id.clone(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.id, probe.access_token.id);
    assert!(
        tokens
            .revoke_token_in_transaction(
                &mut transaction,
                "transaction_owner",
                owner(999),
                probe.access_token.id.clone()
            )
            .await
            .unwrap()
    );
    transaction.roll_back(None).await.unwrap();
    assert!(
        tokens
            .find_token(&probe.plain_text_token)
            .await
            .unwrap()
            .is_some()
    );
    let mut transaction = transaction_connection.begin_transaction().await.unwrap();
    assert!(
        tokens
            .revoke_token_in_transaction(
                &mut transaction,
                "transaction_owner",
                owner(999),
                probe.access_token.id
            )
            .await
            .unwrap()
    );
    transaction.commit().await.unwrap();
    assert!(
        tokens
            .find_token(&probe.plain_text_token)
            .await
            .unwrap()
            .is_none()
    );
    if custom_csrf {
        let mut transaction = transaction_connection.begin_transaction().await.unwrap();
        assert!(
            tokens
                .revoke_token_in_transaction(
                    &mut transaction,
                    "users_alias",
                    owner(1),
                    read.access_token.id.clone()
                )
                .await
                .is_err()
        );
        transaction.roll_back(None).await.unwrap();
        assert!(
            tokens
                .find_token(&read.plain_text_token)
                .await
                .unwrap()
                .is_some()
        );
        let hidden = tokens
            .create_token("transaction_owner", owner(999), "hidden", &[], None)
            .await
            .unwrap();
        let mut transaction = transaction_connection.begin_transaction().await.unwrap();
        assert!(
            tokens
                .find_owned_in_transaction(
                    &mut transaction,
                    "transaction_owner",
                    owner(999),
                    hidden.access_token.id
                )
                .await
                .unwrap()
                .is_none()
        );
        transaction.roll_back(None).await.unwrap();
        transaction_connection
            .table(tokens.get_table())
            .r#where("tokenable_type", "=", "transaction_owner")
            .delete()
            .await
            .unwrap();
    }
    // 注销清理走公开关系入口，覆盖整数／UUID／ULID、自定义Scope及事务回滚。
    let mut purge_user = User::<false, KEY>::from_state(ModelState::default());
    purge_user.set_attribute("id", SqlValue::from(owner(9999)));
    let purge_relation = purge_user.tokens(&sanctum, &database).unwrap();
    let purge_visible = purge_relation
        .create_token("purge-visible", &[], None)
        .await
        .unwrap();
    let purge_hidden = purge_relation
        .create_token("hidden", &[], None)
        .await
        .unwrap();
    let neighbour = tokens
        .create_token("users_alias", owner(9998), "purge-neighbour", &[], None)
        .await
        .unwrap();
    config
        .set(
            "database.connections.purge_mismatch",
            json!({"driver":"sqlite","database":":memory:"}),
        )
        .unwrap();
    let wrong = database.connection(Some("purge_mismatch")).unwrap();
    let mut transaction = wrong.begin_transaction().await.unwrap();
    assert!(
        purge_relation
            .purge_in_transaction(&mut transaction)
            .await
            .unwrap_err()
            .to_string()
            .contains("同一事务连接")
    );
    transaction.roll_back(None).await.unwrap();
    let mut transaction = transaction_connection.begin_transaction().await.unwrap();
    assert_eq!(
        tokens
            .purge_owned_in_transaction(&mut transaction, "USERS_ALIAS", owner(9999))
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        purge_relation
            .purge_in_transaction(&mut transaction)
            .await
            .unwrap(),
        2
    );
    transaction.roll_back(None).await.unwrap();
    assert!(
        tokens
            .find_token(&purge_visible.plain_text_token)
            .await
            .unwrap()
            .is_some()
    );
    let key_column = if KEY == 0 { "id" } else { "token_id" };
    assert_eq!(
        transaction_connection
            .table(token_table)
            .r#where(
                key_column,
                "=",
                SqlValue::from(purge_hidden.access_token.id.clone())
            )
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    model_events.take();
    let mut transaction = transaction_connection.begin_transaction().await.unwrap();
    assert_eq!(
        purge_relation
            .purge_in_transaction(&mut transaction)
            .await
            .unwrap(),
        2
    );
    transaction.commit().await.unwrap();
    let purged = model_events.take();
    assert_eq!(
        purged
            .iter()
            .filter(|event| **event == ModelEvent::Deleting)
            .count(),
        2
    );
    assert_eq!(
        purged
            .iter()
            .filter(|event| **event == ModelEvent::Deleted)
            .count(),
        2
    );
    assert!(
        tokens
            .find_token(&purge_visible.plain_text_token)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        transaction_connection
            .table(token_table)
            .r#where(
                key_column,
                "=",
                SqlValue::from(purge_hidden.access_token.id)
            )
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert!(
        tokens
            .find_token(&neighbour.plain_text_token)
            .await
            .unwrap()
            .is_some()
    );
    if custom_csrf {
        let allowed = purge_relation
            .create_token("purge-before-cancel", &[], None)
            .await
            .unwrap();
        let cancelled = purge_relation
            .create_token("read", &[], None)
            .await
            .unwrap();
        let mut transaction = transaction_connection.begin_transaction().await.unwrap();
        assert!(
            purge_relation
                .purge_in_transaction(&mut transaction)
                .await
                .is_err()
        );
        transaction.roll_back(None).await.unwrap();
        for issued in [&allowed, &cancelled] {
            assert!(
                tokens
                    .find_token(&issued.plain_text_token)
                    .await
                    .unwrap()
                    .is_some()
            );
        }
    }
    model_events.take();

    assert!(
        tokens
            .revoke_token("USERS_ALIAS", owner(4), case_variant.access_token.id)
            .await
            .unwrap()
    );

    assert_eq!(
        relation
            .delete_token(read.access_token.id.clone())
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        relation.delete_token(issued.access_token.id).await.unwrap(),
        1
    );
    relation
        .create_token("related-again", &[], None)
        .await
        .unwrap();
    model_events.take();
    assert_eq!(relation.delete().await.unwrap(), 1);
    assert!(model_events.take().is_empty());
    assert!(relation.get().await.unwrap().is_empty());
    assert!(
        tokens
            .find_token(read.plain_text_token.as_str())
            .await
            .unwrap()
            .is_some()
    );

    let unsupported = tokens
        .create_token("WithoutTokens", owner(1), "unsupported", &["*"], None)
        .await
        .unwrap();
    let events = app
        .container()
        .make::<Dispatcher>()
        .unwrap()
        .fake(&[TokenAuthenticated::NAME]);
    let (base, server) = start(app).await;
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(7))
        .build()
        .unwrap();
    let get = |path: &str| {
        client
            .get(format!("{base}{path}"))
            .header(header::ACCEPT, "application/json")
    };
    assert_eq!(
        get("/api/user")
            .bearer_auth(unsupported.plain_text_token.as_str())
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    {
        use ModelEvent::*;
        model_events.take();
        let response = get("/api/user")
            .bearer_auth(read.plain_text_token.as_str())
            .send()
            .await
            .unwrap();
        let status = response.status();
        let body = response.text().await.unwrap();
        assert_eq!(status, 200, "令牌认证失败(KEY={KEY}): {body}");
        assert_eq!(
            model_events.take(),
            [Retrieved, Saving, Updating, Updated, Saved]
        );
        assert!(
            tokens
                .find_token(read.plain_text_token.as_str())
                .await
                .unwrap()
                .unwrap()
                .last_used_at
                .is_some()
        );
    }
    for (path, credential, status) in [
        (
            if KEY == 0 {
                "/api/typed-user"
            } else {
                "/api/user"
            },
            read.plain_text_token.as_str(),
            200,
        ),
        ("/api/user", read.plain_text_token.as_str(), 200),
        (
            "/api/all",
            read.plain_text_token.as_str(),
            if custom_csrf { 200 } else { 403 },
        ),
        ("/api/any", read.plain_text_token.as_str(), 200),
        ("/api/all", full.plain_text_token.as_str(), 200),
        ("/api/user", expired.plain_text_token.as_str(), 401),
        ("/api/user", aged.plain_text_token.as_str(), 401),
        ("/api/user", wrong_type.plain_text_token.as_str(), 401),
        ("/api/user", missing.plain_text_token.as_str(), 401),
        ("/api/user", "bad|secret", 401),
        ("/api/user", "1|wrong-secret", 401),
    ] {
        let response = get(path).bearer_auth(credential).send().await.unwrap();
        assert_eq!(response.status().as_u16(), status, "{path}");
        if status == 200 {
            assert_eq!(
                response.json::<Value>().await.unwrap()["user"],
                json!(owner(1))
            );
        }
    }
    assert!(
        tokens
            .find_token(read.plain_text_token.as_str())
            .await
            .unwrap()
            .unwrap()
            .last_used_at
            .is_some()
    );
    assert!(
        tokens
            .find_token(expired.plain_text_token.as_str())
            .await
            .unwrap()
            .unwrap()
            .last_used_at
            .is_none()
    );
    model_events.take();
    assert!(
        tokens
            .revoke_token("SanctumUser", owner(1), full.access_token.id.clone())
            .await
            .unwrap()
    );
    assert_eq!(
        model_events.take(),
        [
            ModelEvent::Retrieved,
            ModelEvent::Deleting,
            ModelEvent::Deleted
        ]
    );
    if custom_csrf {
        use ModelEvent::*;
        assert!(
            !tokens
                .revoke_token("SanctumUser", owner(1), full.access_token.id.clone())
                .await
                .unwrap()
        );
        assert!(model_events.take().is_empty());
        assert!(
            !tokens
                .revoke_token("users_alias", owner(1), read.access_token.id.clone())
                .await
                .unwrap()
        );
        assert_eq!(model_events.take(), [Retrieved, Deleting]);
        assert!(
            tokens
                .find_token(read.plain_text_token.as_str())
                .await
                .unwrap()
                .is_some()
        );
        assert_eq!(model_events.take(), [Retrieved]);
    }
    assert_eq!(
        get("/api/user")
            .bearer_auth(full.plain_text_token.as_str())
            .send()
            .await
            .unwrap()
            .status(),
        401
    );

    events.assert_dispatched_times(TokenAuthenticated::NAME, 6);
    let first = events.dispatched(TokenAuthenticated::NAME);
    let first = first[0].downcast_ref::<TokenAuthenticated>().unwrap();
    assert_eq!(first.token.id, read.access_token.id.clone());
    assert!(first.token.last_used_at.is_none());

    if !custom_csrf {
        for (track, name) in [(true, "race-scope"), (false, "race-revoke")] {
            config.set("sanctum.last_used_at", json!(track)).unwrap();
            let raced = tokens
                .create_token("users_alias", owner(1), name, &["read"], None)
                .await
                .unwrap();
            assert_eq!(
                get("/api/user")
                    .bearer_auth(raced.plain_text_token.as_str())
                    .send()
                    .await
                    .unwrap()
                    .status(),
                401,
                "{name}"
            );
        }
        config.set("sanctum.last_used_at", json!(true)).unwrap();
    }

    if custom_csrf {
        if KEY == 0 {
            let alternate = format!("lookup:{}", read.plain_text_token.as_str());
            assert_eq!(
                get("/api/user")
                    .bearer_auth(alternate)
                    .send()
                    .await
                    .unwrap()
                    .status(),
                401
            );
        }
        sanctum.get_access_token_from_request_using(Some(Arc::new(|request| {
            request
                .headers()
                .get("x-lookup-token")?
                .to_str()
                .ok()
                .map(str::to_owned)
        })));
        for (credential, expected) in [(&read, 200), (&service, 401)] {
            let alternate = format!("lookup:{}", credential.plain_text_token.as_str());
            assert_eq!(
                tokens.find_token(&alternate).await.unwrap().is_some(),
                expected == 200
            );
            assert_eq!(
                get("/api/user")
                    .header("x-lookup-token", alternate)
                    .send()
                    .await
                    .unwrap()
                    .status(),
                expected
            );
        }
    }

    sanctum.get_access_token_from_request_using(Some(Arc::new(|request| {
        request
            .headers()
            .get("x-access-token")?
            .to_str()
            .ok()
            .map(str::to_owned)
    })));
    sanctum.authenticate_access_tokens_using(|token, valid| valid && token.name != "service");
    for (token, expected) in [(&read, 200), (&service, 401), (&expired, 401)] {
        assert_eq!(
            get("/api/user")
                .header("x-access-token", token.plain_text_token.as_str())
                .send()
                .await
                .unwrap()
                .status(),
            expected
        );
    }
    assert_eq!(
        get("/api/user")
            .bearer_auth(read.plain_text_token.as_str())
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    sanctum.get_access_token_from_request_using(None);
    sanctum.authenticate_access_tokens_using(|_, valid| valid);

    for (path, credential, expected) in [
        ("/api/user", &service, 200),
        ("/api/restricted", &service, 401),
        ("/api/restricted", &read, 200),
    ] {
        let response = get(path)
            .bearer_auth(credential.plain_text_token.as_str())
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
        if expected == 200 {
            assert_eq!(
                response.json::<Value>().await.unwrap()["user"],
                if path == "/api/restricted" {
                    json!(owner(1))
                } else {
                    json!(service_owner)
                }
            );
        }
    }

    if KEY != 0 {
        let (id, _) = read.plain_text_token.split_once('|').unwrap();
        for credential in [format!("{id}|wrong"), "invalid|secret".to_owned()] {
            assert_eq!(
                get("/api/user")
                    .bearer_auth(credential)
                    .send()
                    .await
                    .unwrap()
                    .status(),
                401
            );
        }
    }
    if KEY != 0 {
        assert!(
            !tokens
                .revoke_token("services_alias", 0, service.access_token.id.clone())
                .await
                .unwrap()
        );
        assert!(
            !tokens
                .revoke_token(
                    "users_alias",
                    service_owner.clone(),
                    service.access_token.id.clone()
                )
                .await
                .unwrap()
        );
        assert!(
            tokens
                .revoke_token(
                    "services_alias",
                    service_owner,
                    service.access_token.id.clone()
                )
                .await
                .unwrap()
        );
        assert_eq!(
            get("/api/user")
                .bearer_auth(service.plain_text_token.as_str())
                .send()
                .await
                .unwrap()
                .status(),
            401
        );
    }
    sanctum.authenticate_access_tokens_using(|token, valid| valid || token.name == "expired");
    assert_eq!(
        get("/api/user")
            .bearer_auth(expired.plain_text_token.as_str())
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    sanctum.authenticate_access_tokens_using(|_, valid| valid);

    let csrf = get("/sanctum/csrf-cookie").send().await.unwrap();
    assert_eq!(csrf.status(), 204);
    let xsrf = cookie(&csrf, "XSRF-TOKEN");
    let initial = cookie(&csrf, "sanctum_test");
    let login = client
        .post(format!("{base}/login"))
        .header(header::COOKIE, format!("sanctum_test={}", value(&initial)))
        .header("X-XSRF-TOKEN", xsrf_header(&xsrf))
        .send()
        .await
        .unwrap();
    assert_eq!(login.status(), 204);
    if fingerprints {
        // 仅替换会话内的旧签名，保持浏览器 Cookie 用当前密钥加密。
        let previous_session = async || {
            let fresh = get("/sanctum/csrf-cookie").send().await.unwrap();
            let initial = cookie(&fresh, "sanctum_test");
            let response = client
                .post(format!("{base}/login"))
                .header(header::COOKIE, format!("sanctum_test={}", value(&initial)))
                .header("X-XSRF-TOKEN", xsrf_header(&cookie(&fresh, "XSRF-TOKEN")))
                .header("X-TEST-PREVIOUS-FINGERPRINT", "1")
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 204);
            cookie(&response, "sanctum_test")
        };
        let check = |session: &str| {
            get("/api/user")
                .header(header::ORIGIN, &base)
                .header(header::COOKIE, format!("sanctum_test={}", value(session)))
        };
        let first = previous_session().await;
        let untouched = previous_session().await;
        config
            .set("app.previous_keys", json!(["b".repeat(32)]))
            .unwrap();
        let migrated = check(&first).send().await.unwrap();
        assert_eq!(migrated.status(), 200);
        config.set("app.previous_keys", json!([])).unwrap();
        assert_eq!(
            check(&cookie(&migrated, "sanctum_test"))
                .send()
                .await
                .unwrap()
                .status(),
            200
        );
        assert_eq!(check(&untouched).send().await.unwrap().status(), 401);
        // 重用同一真实SPA夹具：验证登录后尚未访问API，以及没有指纹的旧会话。
        for missing in [true, false] {
            let fresh = get("/sanctum/csrf-cookie").send().await.unwrap();
            assert_eq!(fresh.status(), 204);
            let csrf = cookie(&fresh, "XSRF-TOKEN");
            let initial = cookie(&fresh, "sanctum_test");
            let mut request = client
                .post(format!("{base}/login"))
                .header(header::COOKIE, format!("sanctum_test={}", value(&initial)))
                .header("X-XSRF-TOKEN", xsrf_header(&csrf));
            if missing {
                request = request.header("X-TEST-MISSING-FINGERPRINT", "1");
            }
            let fresh_login = request.send().await.unwrap();
            assert_eq!(fresh_login.status(), 204);
            let bad_session = cookie(&fresh_login, "sanctum_test");
            if !missing {
                db.statement(
                    "UPDATE sanctum_users SET password = 'revoked-hash' WHERE id = ?",
                    &[SqlValue::from(owner(2))],
                )
                .await
                .unwrap();
            }
            let response = get("/api/user")
                .header(header::ORIGIN, &base)
                .header(
                    header::COOKIE,
                    format!("sanctum_test={}", value(&bad_session)),
                )
                .send()
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                401,
                "missing={missing}: 无效SPA会话仍被信任"
            );
            if !missing {
                db.statement(
                    "UPDATE sanctum_users SET password = 'old-hash' WHERE id = ?",
                    &[SqlValue::from(owner(2))],
                )
                .await
                .unwrap();
            }
        }
    }
    let login_cookie = cookie(&login, "sanctum_test");
    let login_xsrf = cookie(&login, "XSRF-TOKEN");
    let session = format!("sanctum_test={}", value(&login_cookie));
    let origin = "https://spa.example:8443";
    let send = |method: reqwest::Method| {
        client
            .request(method, format!("{base}/api/user"))
            .header(header::COOKIE, &session)
            .header(header::ORIGIN, origin)
    };
    let response = send(reqwest::Method::GET)
        .bearer_auth(read.plain_text_token.as_str())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    if stateful {
        let cookie = cookie(&response, "sanctum_test").to_ascii_lowercase();
        assert!(
            cookie.contains("; httponly") && cookie.contains("; samesite=lax"),
            "stateful session cookie must be HttpOnly and SameSite=Lax"
        );
        assert_eq!(
            response.json::<Value>().await.unwrap(),
            json!({"user":owner(2),"token":"session"})
        );
        assert_eq!(
            get("/api/user")
                .header(header::ORIGIN, &base)
                .header(header::COOKIE, &session)
                .send()
                .await
                .unwrap()
                .status(),
            if KEY == 2 { 401 } else { 200 }
        );
        assert_eq!(
            get("/api/user")
                .header(header::ORIGIN, format!("{base}1"))
                .header(header::COOKIE, &session)
                .send()
                .await
                .unwrap()
                .status(),
            401
        );
        let (missing_status, header_name, header_value) = if custom_csrf {
            (418, "X-CUSTOM-CSRF", "yes".to_owned())
        } else {
            (403, "X-XSRF-TOKEN", xsrf_header(&login_xsrf))
        };
        assert_eq!(
            send(reqwest::Method::POST).send().await.unwrap().status(),
            missing_status
        );
        assert_eq!(
            send(reqwest::Method::POST)
                .header(header_name, header_value)
                .send()
                .await
                .unwrap()
                .status(),
            200
        );
        assert_eq!(
            get("/api/all")
                .header(header::ORIGIN, origin)
                .header(header::COOKIE, &session)
                .send()
                .await
                .unwrap()
                .status(),
            200
        );
        db.statement(
            "UPDATE sanctum_users SET password = 'new-hash' WHERE id = ?",
            &[SqlValue::from(owner(2))],
        )
        .await
        .unwrap();
        assert_eq!(
            send(reqwest::Method::GET)
                .bearer_auth(read.plain_text_token.as_str())
                .send()
                .await
                .unwrap()
                .status(),
            401
        );
        assert_eq!(
            send(reqwest::Method::GET).send().await.unwrap().status(),
            401
        );
        assert_eq!(
            send(reqwest::Method::GET)
                .bearer_auth(read.plain_text_token.as_str())
                .send()
                .await
                .unwrap()
                .json::<Value>()
                .await
                .unwrap()["user"],
            json!(owner(1))
        );
    } else {
        assert_eq!(
            response.json::<Value>().await.unwrap()["user"],
            json!(owner(1))
        );
        assert_eq!(
            send(reqwest::Method::POST).send().await.unwrap().status(),
            401
        );
    }
    for (other, referer) in [
        ("https://spa.example", None),
        (origin, Some("https://spa.example:8443.attacker.test/")),
    ] {
        let request = get("/api/user")
            .header(header::ORIGIN, other)
            .header(header::COOKIE, &session);
        let request = if let Some(referer) = referer {
            request.header(header::REFERER, referer)
        } else {
            request
        };
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), 401);
        assert_eq!(
            response
                .headers()
                .get_all(header::SET_COOKIE)
                .iter()
                .count(),
            0
        );
    }
    assert_eq!(
        client
            .post(format!("{base}/api/user"))
            .header(header::ORIGIN, "https://unlisted.example")
            .bearer_auth(read.plain_text_token.as_str())
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());

    if custom_csrf {
        let hidden = tokens
            .create_token(
                "SanctumUser",
                owner(1),
                "hidden",
                &["*"],
                Some(Timestamp::now() - SignedDuration::from_secs(120)),
            )
            .await
            .unwrap();
        assert!(
            tokens
                .find_token(hidden.plain_text_token.as_str())
                .await
                .unwrap()
                .is_none()
        );
        let prune_events = TokenEvents::default();
        let mut console = Application::configure_at(root.path().to_path_buf()).create();
        console.boot().await.unwrap();
        prune_events.register::<KEY>(&console);
        let config = console.container().get::<dyn Repository>("config").unwrap();
        config.set("database.default", json!("unused")).unwrap();
        config.set("sanctum.expiration", json!(5)).unwrap();
        config.set("app.timezone", json!("Asia/Shanghai")).unwrap();
        config
            .set("database.connections.token_fixture", fixture_config)
            .unwrap();
        console
            .container()
            .make::<Sanctum>()
            .unwrap()
            .use_personal_access_token_model::<CustomToken<KEY>>();
        assert_eq!(
            console
                .handle_command(&["sanctum:prune-expired".into(), "--hours=0".into()])
                .await
                .unwrap(),
            0
        );
        assert!(
            tokens
                .find_token(aged.plain_text_token.as_str())
                .await
                .unwrap()
                .is_none()
        );
        assert!(prune_events.take().is_empty());
        assert!(
            db.table(token_table)
                .r#where(
                    token_key,
                    "=",
                    SqlValue::from(hidden.access_token.id.clone())
                )
                .exists()
                .await
                .unwrap()
        );
        assert!(
            tokens
                .find_token(expired.plain_text_token.as_str())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            tokens
                .find_token(read.plain_text_token.as_str())
                .await
                .unwrap()
                .is_some()
        );
    }
}

#[tokio::test]
async fn bearer_and_opt_in_spa_over_http_with_sqlite() {
    for stateful in [true, false] {
        verify::<0>(
            json!({"driver":"sqlite","database":":memory:"}),
            stateful,
            false,
        )
        .await;
    }
    verify::<1>(json!({"driver":"sqlite","database":":memory:"}), true, true).await;
    verify::<2>(json!({"driver":"sqlite","database":":memory:"}), true, true).await;
}

#[tokio::test]
async fn bearer_and_spa_over_http_with_mysql() {
    let Ok(url) = std::env::var("TEST_SANCTUM_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_SANCTUM_MYSQL").is_none());
        return;
    };
    for custom_csrf in [false, true] {
        verify::<0>(json!({"url":url}), true, custom_csrf).await;
    }
    verify::<1>(json!({"url":url}), true, true).await;
    verify::<2>(json!({"url":url}), true, true).await;
}

#[path = "../src/foundation/console/stubs/api-routes.stub"]
mod installed_api_routes;

#[tokio::test]
async fn session_model_keeps_only_its_declared_sanctum_support() {
    // 两个模型都实现 HasApiTokens，只有一个通过配置声明了令牌能力。
    async fn check<const ENABLED: bool>(expected: Value) {
        let mut app = TestApp::create(|builder| {
            builder
                .with_config(|_, _| {
                    Ok([
                        ("app".into(), json!({"locale":"en"})),
                        ("auth".into(), json!({
                            "guards":{"frontend":{"driver":"trusted-header"}},
                            "providers":{"users":{"driver":"eloquent","model":
                                openrust::auth::model!(User<true, 17>, "session-with-tokens", sanctum)
                            }}
                        })),
                        ("sanctum".into(), json!({"guard":["frontend"]})),
                    ].into())
                })
                .with_auth(|auth, _| {
                    auth.session::<openrust::auth::EloquentUserProvider<User<ENABLED, 17>>>();
                })
                .with_route_files(Routing::default().api(api))
        }).unwrap();
        app.boot().await.unwrap();
        let auth = app.app().container().make::<AuthManager>().unwrap();
        auth.via_request("trusted-header", |_| {
            Box::pin(async {
                let mut user = User::<ENABLED, 17>(ModelState::default());
                user.set_attribute("id", SqlValue::Unsigned(42));
                Ok(Some(Box::new(user) as Box<dyn Authenticatable>))
            })
        });
        let response = app.get("/api/user").await.unwrap();
        response.assert_ok();
        assert_eq!(response.json(), json!({"user":42,"token":expected}));
    }
    check::<true>(json!("session")).await;
    check::<false>(Value::Null).await;
}

#[tokio::test]
async fn sanctum_checks_configured_request_guard_without_a_session() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().canonicalize().unwrap())
        .with_config(|_, _| {
            Ok([
                ("app".into(), json!({"locale":"en"})),
                (
                    "auth".into(),
                    json!({
                        "guards":{"frontend":{"driver":"trusted-header"}},
                        "providers":{"users":{"driver":"eloquent","model":
                            openrust::auth::model!(User<true>, "other-users", sanctum)
                        }}
                    }),
                ),
                ("sanctum".into(), json!({"guard":["sanctum","frontend"]})),
            ]
            .into())
        })
        .with_route_files(Routing::default().api(installed_api_routes::routes))
        .create();
    app.boot().await.unwrap();
    let auth = app.container().make::<AuthManager>().unwrap();
    auth.via_request("trusted-header", |request| {
        let trusted = request
            .headers()
            .get("x-fixture")
            .is_some_and(|header| header == "yes");
        assert!(!request.has_session());
        Box::pin(async move {
            if !trusted {
                return Ok(None);
            }
            let mut user = User::<true>(ModelState::default());
            user.set_attribute("id", SqlValue::Unsigned(42));
            user.set_attribute("name", "Custom account");
            user.set_attribute("password", "hidden-secret");
            user.set_attribute("remember_token", "hidden-remember-token");
            Ok(Some(Box::new(user) as Box<dyn Authenticatable>))
        })
    });
    let (base, server) = start(app).await;
    let client = reqwest::Client::new();
    let url = format!("{base}/api/user");
    assert_eq!(client.get(&url).send().await.unwrap().status(), 401);
    let response = client
        .get(&url)
        .header("x-fixture", "yes")
        .bearer_auth("unrecognized")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({
            "success":true,
            "code":"ok",
            "message":"Success",
            "data":{"id":42,"name":"Custom account"}
        })
    );
    server.abort();
}

#[tokio::test]
async fn acting_as_isolated_to_test_app_and_selected_guard() {
    fn token_ability(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let user = Auth::user(request)
                .await?
                .ok_or(HttpError::Unauthenticated)?;
            let user = (user.as_ref() as &dyn std::any::Any)
                .downcast_ref::<User>()
                .ok_or(HttpError::Unauthenticated)?;
            let mut other = User::<false, 0>(ModelState::default());
            other.set_attribute("id", SqlValue::Unsigned(43));
            let abilities = json!({
                "read": user.token_can(request, "read"),
                "write_denied": user.token_cant(request, "write"),
                "other_denied": other.token_cant(request, "read"),
            });
            let token = AccessToken::Test(Arc::from(["write".to_owned()]));
            assert!(other.with_access_token(request, token.clone()).is_err());
            user.with_access_token(request, token)?;
            assert!(user.token_can(request, "write"));
            assert!(user.token_cant(request, "read"));
            Response::json(StatusCode::OK, abilities)
        })
    }

    let configure = |builder: openrust::foundation::configuration::ApplicationBuilder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    (
                        "auth".into(),
                        json!({
                            "guards":{"alternate":{"driver":"sanctum"}}
                        }),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().api(|| {
                api()?;
                Route::get("/default", whoami)?;
                Route::get("/token-ability", token_ability)?;
                Route::get_with("/alternate", whoami, |route| {
                    route.middleware_name("auth:alternate");
                    Ok(())
                })
            }))
    };
    let mut app = TestApp::create(configure).unwrap();
    let mut other = TestApp::create(configure).unwrap();
    let user = || {
        let mut user = User::<false, 0>(ModelState::default());
        user.set_attribute("id", SqlValue::Unsigned(42));
        user
    };
    let selected = Sanctum::acting_as(&mut app, user(), &["read"], None);
    assert_eq!(selected.get_auth_identifier(), AuthIdentifier::from(42_u64));
    for path in ["/api/user", "/api/any", "/api/default"] {
        let response = app.get(path).await.unwrap();
        response.assert_ok();
        assert_eq!(response.json(), json!({"user":42,"token":"test"}));
    }
    let abilities = app.get("/api/token-ability").await.unwrap();
    abilities.assert_ok();
    assert_eq!(
        abilities.json(),
        json!({
            "read":true,"write_denied":true,"other_denied":true
        })
    );
    app.get("/api/all")
        .await
        .unwrap()
        .assert_status(StatusCode::FORBIDDEN);
    app.get("/api/scope").await.unwrap().assert_ok();
    for (path, message) in [
        ("/api/all", "Invalid ability provided."),
        ("/api/scopes", "Invalid scope(s) provided."),
    ] {
        let response = app
            .call(
                axum::http::Request::get(path)
                    .header("accept", "application/json")
                    .body(openrust::http::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        response.assert_status(StatusCode::FORBIDDEN);
        assert_eq!(response.json()["message"], message);
    }
    let missing = openrust::sanctum::MissingAbilityException::new(["read"]);
    assert_eq!(missing.abilities(), ["read"]);
    let missing = openrust::sanctum::MissingScopeException::new(["write", "read"]);
    assert_eq!(missing.scopes(), ["write", "read"]);
    other
        .get("/api/user")
        .await
        .unwrap()
        .assert_status(StatusCode::UNAUTHORIZED);
    Sanctum::acting_as(&mut app, user(), &[], None);
    app.get("/api/any")
        .await
        .unwrap()
        .assert_status(StatusCode::FORBIDDEN);
    Sanctum::acting_as(&mut app, user(), &["*"], None);
    app.get("/api/all").await.unwrap().assert_ok();
    Sanctum::acting_as(&mut app, user(), &["*"], Some("alternate"));
    app.get("/api/alternate").await.unwrap().assert_ok();
    app.get("/api/default").await.unwrap().assert_ok();
    app.get("/api/user")
        .await
        .unwrap()
        .assert_status(StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn publishes_sanctum_resources_by_tag_without_overwriting_customizations() {
    let mut app = TestApp::create(|builder| {
        builder.with_config(|_, _| {
            Ok([(
                "database".into(),
                json!({
                    "migrations": {"update_date_on_publish": true}
                }),
            )]
            .into())
        })
    })
    .unwrap();
    let config = app.root().join("config/sanctum.rs");
    let migrations = app.root().join("database/migrations");
    assert_eq!(
        app.artisan(["vendor:publish", "--tag=sanctum-config"])
            .await
            .status,
        0
    );
    assert!(config.is_file());
    assert!(!migrations.exists());
    std::fs::write(&config, "// customized").unwrap();
    assert_eq!(
        app.artisan([
            "vendor:publish",
            "--provider=OpenRust\\Sanctum\\SanctumServiceProvider"
        ])
        .await
        .status,
        0
    );
    assert_eq!(std::fs::read_to_string(&config).unwrap(), "// customized");
    let published = std::fs::read_dir(&migrations)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(published.len(), 1);
    let name = published[0].file_name().into_string().unwrap();
    assert!(name.ends_with("_create_personal_access_tokens_table.rs"));
    let bundled = "0001_01_01_000012_create_personal_access_tokens_table.rs";
    assert_ne!(name, bundled);
    assert_eq!(
        app.artisan(["vendor:publish", "--tag=sanctum-migrations"])
            .await
            .status,
        0
    );
    assert_eq!(std::fs::read_dir(&migrations).unwrap().count(), 1);
    std::fs::rename(migrations.join(name), migrations.join(bundled)).unwrap();
    let result = app
        .artisan(["vendor:publish", "--tag=sanctum-migrations", "--force"])
        .await;
    result.assert_successful();
    assert!(migrations.join(bundled).is_file());
    assert_eq!(std::fs::read_dir(&migrations).unwrap().count(), 1);

    let mut without_retiming = TestApp::create(|builder| builder).unwrap();
    without_retiming
        .artisan(["vendor:publish", "--tag=sanctum-migrations"])
        .await
        .assert_successful();
    assert!(
        without_retiming
            .root()
            .join("database/migrations")
            .join(bundled)
            .is_file()
    );
    assert_eq!(
        app.artisan(["vendor:publish", "--force", "--tag=sanctum-config"])
            .await
            .status,
        0
    );
    assert!(
        std::fs::read_to_string(config)
            .unwrap()
            .contains("SANCTUM_TOKEN_PREFIX")
    );
}

#[tokio::test]
async fn fingerprint_tracking_rejects_missing_and_unvisited_spa_sessions_after_password_change() {
    verify_with_fingerprints::<0>(
        json!({"driver":"sqlite","database":":memory:"}),
        true,
        false,
        true,
    )
    .await;
}

#[tokio::test]
#[ignore = "必须通过独占PostgreSQL 18夹具提供连接"]
async fn bearer_and_spa_over_http_with_postgres() {
    let url = std::env::var("TEST_POSTGRES_URL").expect("必须提供独占PostgreSQL连接");
    verify::<0>(json!({"driver":"pgsql","url":url}), true, false).await;
    verify::<1>(json!({"driver":"pgsql","url":url}), true, true).await;
    verify::<2>(json!({"driver":"pgsql","url":url}), true, true).await;
}
