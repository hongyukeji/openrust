use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use axum::{
    Router,
    extract::State,
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use openrust::{
    auth::social::{self, Driver, Profile, Provider, Tokens},
    database::{
        DatabaseError,
        eloquent::{CreateBuilder, ModelMetadata, ModelState, casts::AttributeCast},
        query,
    },
    encryption::Encrypted,
    foundation::configuration::Routing,
    http::{Json, RedirectResponse},
    model::{Column, Model, create},
    routing::Params,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::{Value, json};

#[derive(Default)]
struct Calls {
    exchanges: Mutex<Vec<HashMap<String, String>>>,
}

struct SocialIdentity(ModelState);

impl SocialIdentity {
    const ID: Column<Self, i64> = Column::new("id");
    const TOKEN: Column<Self, Encrypted<social::Token>> = Column::new("token");
}

impl Model for SocialIdentity {
    type Key = i64;
    type Create = CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("native_social_identities")
            .incrementing(false)
            .timestamps(None, None)
            .fillable(&["id", "token"]);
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

    fn casts() -> &'static [(&'static str, AttributeCast)] {
        const CASTS: &[(&str, AttributeCast)] = &[SocialIdentity::TOKEN.encrypted_cast()];
        CASTS
    }
}

async fn token(
    State(calls): State<Arc<Calls>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    use axum::response::IntoResponse as _;
    let body = axum::body::to_bytes(request.into_body(), 8192)
        .await
        .unwrap();
    let fields: HashMap<_, _> = url::form_urlencoded::parse(&body).into_owned().collect();
    let fail = fields["code"] == "refused";
    calls.exchanges.lock().unwrap().push(fields);
    if fail {
        return (http::StatusCode::BAD_GATEWAY, "provider-private-body").into_response();
    }
    axum::Json(json!({"access_token":"test-access","refresh_token":"test-refresh","scope":"repo,user:email", "expires_in":3600})).into_response()
}

async fn profile(headers: http::HeaderMap) -> axum::Json<Value> {
    assert_eq!(headers["authorization"], "Bearer test-access");
    axum::Json(
        json!({"id":42, "sub":"work-id", "login":"alice", "name":"Alice", "email":"fallback@example.test", "email_verified":false}),
    )
}

async fn emails() -> axum::Json<Value> {
    axum::Json(json!([{"email":"primary@example.test","primary":true,"verified":true}]))
}

struct Work(String);

impl Driver for Work {
    fn authorize_url(&self) -> String {
        format!("{}/work/authorize?tenant=main", self.0)
    }
    fn token_url(&self) -> String {
        format!("{}/login/oauth/access_token", self.0)
    }
    fn scopes(&self) -> &[&str] {
        &["openid"]
    }
    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, social::Error> {
        assert_eq!(tokens.access_token(), "test-access");
        tokens.user_info(format!("{}/api/v3/user", self.0)).await
    }
}

async fn start(Params(name): Params<Provider>) -> openrust::Result<RedirectResponse> {
    social::redirect(name)
}

async fn start_custom(Params(name): Params<Provider>) -> openrust::Result<RedirectResponse> {
    social::provider(name)
        .scopes(["openid", "profile"])
        .with([("prompt", "login")])
        .redirect()
}

async fn finish(Params(name): Params<Provider>) -> openrust::Result<Json<Value>> {
    finish_for(name).await
}

async fn finish_custom() -> openrust::Result<Json<Value>> {
    finish_for("work-sso".into()).await
}

async fn finish_for(name: Provider) -> openrust::Result<Json<Value>> {
    let user = social::user(name).await?;
    if user.provider == Provider::GITHUB {
        let expected = &user.token;
        create!(SocialIdentity {
            id: 42,
            token: expected
        })
        .await?;
        let identity = SocialIdentity::find_or_fail(42).await?;
        let actual = SocialIdentity::TOKEN.read(&identity)?;
        assert_eq!(actual.access, expected.access);
        assert_eq!(actual.refresh, expected.refresh);
        assert_eq!(actual.expires_at, expected.expires_at);
        assert_eq!(actual.scopes, expected.scopes);
        assert_eq!(Value::Object(identity.to_array()?), json!({"id": 42}));
    }
    Ok(Json(
        json!({"name":user.provider,"id":user.id,"verified":user.verified_email(),
        "expires":user.token.expires_at.is_some(),"scopes":user.token.scopes,
        "debug_redacted": !format!("{:?}", user.token).contains("test-refresh") && !format!("{:?}", user.token).contains("test-access")}),
    ))
}

#[tokio::test]
async fn native_oauth_routes_isolate_logins_and_exchange_a_code_once() {
    let calls = Arc::new(Calls::default());
    let service = Router::new()
        .route("/login/oauth/access_token", post(token))
        .route("/api/v3/user", get(profile))
        .route("/api/v3/user/emails", get(emails))
        .with_state(calls.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let remote = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let registrations = Arc::new(AtomicUsize::new(0));
    let observed_registrations = registrations.clone();
    let mut app = TestApp::create(move |builder| {
        builder
            .with_config(|_, _| {
                let connection = match std::env::var("TEST_SOCIAL_TOKEN_DB_URL") {
                    Ok(url) => json!({"url":url,"max_connections":1}),
                    Err(std::env::VarError::NotPresent) => {
                        json!({"driver":"sqlite","database":":memory:","max_connections":1})
                    }
                    Err(error) => panic!("测试数据库 URL 无效：{error}"),
                };
                Ok([
                    (
                        "app".into(),
                        json!({"key":"k".repeat(32),"env":"testing","locale":"en"}),
                    ),
                    (
                        "session".into(),
                        json!({"driver":"array","cookie":"native_social","lottery":[0,100]}),
                    ),
                    (
                        "cache".into(),
                        json!({"default":"array","stores":{"array":{"driver":"array"}}}),
                    ),
                    (
                        "database".into(),
                        json!({"default":"social_tokens","connections":{"social_tokens":connection}}),
                    ),
                ]
                .into())
            })
            .with_envs([
                ("GITHUB_CLIENT_ID", "github-client"),
                ("GITHUB_CLIENT_SECRET", "github-secret"),
                ("WORK_SSO_CLIENT_ID", "work-client"),
                ("WORK_SSO_CLIENT_SECRET", "work-secret"),
                ("WORK_SSO_REDIRECT_URI", "/custom/callback"),
                ("GITHUB_URL", &remote),
            ])
            .with_services(move |services| {
                services.social().extend("work-sso", move |_| {
                    observed_registrations.fetch_add(1, Ordering::SeqCst);
                    Work(remote.clone())
                });
            })
            .with_routing(
                Routing::default().web(|router: &mut openrust::routing::Router| {
                    router.get("/auth/{name}/redirect", start)?;
                    router.get("/auth/{name}/custom", start_custom)?;
                    router.get("/auth/{name}/callback", finish)?;
                    router.get("/custom/callback", finish_custom)?;
                    Ok(())
                }),
            )
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            query!(
                "CREATE TABLE native_social_identities (id BIGINT PRIMARY KEY, token TEXT NOT NULL)"
            )
            .statement()
            .await
            .unwrap();
        })
        .await;
    let get = |path: &str| MakesHttpRequests::get(app.app(), path);

    let github_response = get("/auth/github/redirect").await;
    github_response.assert_status(302);
    let github = location(&github_response, "location");
    assert_eq!(github.path(), "/login/oauth/authorize");
    let github = github.query_pairs().into_owned().collect::<HashMap<_, _>>();
    assert!(github["redirect_uri"].ends_with("/auth/github/callback"));
    assert_eq!(github["code_challenge_method"], "S256");

    let work_response = get("/auth/work-sso/custom")
        .with_cookies_from(&github_response)
        .header("x-inertia", "true")
        .await;
    work_response.assert_status(409);
    let work = location(&work_response, "x-inertia-location");
    let work = work.query_pairs().into_owned().collect::<HashMap<_, _>>();
    assert_eq!(work["scope"], "openid profile");
    assert_eq!(work["prompt"], "login");
    assert_eq!(work["tenant"], "main");
    assert!(work["redirect_uri"].ends_with("/custom/callback"));

    let work_callback = format!("/custom/callback?state={}&code=approved", work["state"]);
    let work_result = get(&work_callback).with_cookies_from(&work_response).await;
    assert_eq!(
        work_result.assert_ok().json::<Value>().unwrap()["id"],
        "work-id"
    );
    get(&work_callback)
        .with_cookies_from(&work_result)
        .await
        .assert_status(403);
    let github_result = get(&format!(
        "/auth/github/callback?state={}&code=approved",
        github["state"]
    ))
    .with_cookies_from(&work_result)
    .await;
    let github_user = github_result.assert_ok().json::<Value>().unwrap();
    assert_eq!(
        github_user,
        json!({"name":"github","id":"42","verified":"primary@example.test","expires":true,"scopes":["repo","user:email"],"debug_redacted":true})
    );
    {
        let exchanges = calls.exchanges.lock().unwrap();
        assert_eq!(exchanges.len(), 2);
        assert_eq!(exchanges[1]["client_id"], "github-client");
        assert_eq!(exchanges[1]["redirect_uri"], github["redirect_uri"]);
        let verifier = exchanges[1]["code_verifier"].as_bytes();
        assert_eq!(verifier.len(), 64);
        assert_eq!(
            github["code_challenge"],
            URL_SAFE_NO_PAD.encode(aws_lc_rs::digest::digest(
                &aws_lc_rs::digest::SHA256,
                verifier
            ))
        );
    }
    let canceled = get("/auth/github/redirect").await;
    let state = location(&canceled, "location")
        .query_pairs()
        .find(|(name, _)| name == "state")
        .unwrap()
        .1
        .into_owned();
    let denied = get("/auth/github/callback?error=access_denied")
        .with_cookies_from(&canceled)
        .await;
    denied.assert_status(403);
    get(&format!(
        "/auth/github/callback?state={state}&code=approved"
    ))
    .with_cookies_from(&denied)
    .await
    .assert_status(403);
    assert_eq!(calls.exchanges.lock().unwrap().len(), 2);
    let rejected = get("/auth/github/redirect").await;
    let state = location(&rejected, "location")
        .query_pairs()
        .find(|(name, _)| name == "state")
        .unwrap()
        .1
        .into_owned();
    let failure = get(&format!("/auth/github/callback?state={state}&code=refused"))
        .with_cookies_from(&rejected)
        .await;
    failure.assert_status(502);
    assert!(!String::from_utf8_lossy(failure.body()).contains("provider-private-body"));
    get("/auth/unknown/redirect").await.assert_status(404);
    assert_eq!(registrations.load(Ordering::SeqCst), 1);
    app.app()
        .scope(async {
            let ciphertext = query!("SELECT token FROM native_social_identities WHERE id = 42")
                .scalar::<String>()
                .await
                .unwrap()
                .unwrap();
            assert!(!ciphertext.contains("test-access"));
            assert!(!ciphertext.contains("test-refresh"));
            query!("UPDATE native_social_identities SET token = 'invalid' WHERE id = 42")
                .statement()
                .await
                .unwrap();
            assert!(matches!(
                SocialIdentity::find_or_fail(42).await,
                Err(DatabaseError::EncryptedColumn { column, .. }) if column == "token"
            ));
        })
        .await;
    server.abort();
}

fn location(response: &openrust::testing::TestResponse, header: &str) -> url::Url {
    url::Url::parse(response.headers()[header].to_str().unwrap()).unwrap()
}
