use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    auth::{
        AuthError, AuthIdentifier, AuthManager, AuthResult, Credentials, DatabaseUser,
        guard::Auth as TypedAuth,
    },
    contracts::{
        auth::{Authenticatable, Guard as _, StatefulGuard as _},
        config::Repository,
        container::Container as _,
        foundation::Application as _,
        hashing::Hasher,
        http::Kernel as _,
        session::Session as _,
    },
    cookie::CookieValuePrefix,
    database::{
        DatabaseManager, Value,
        eloquent::{Model, ModelMetadata, ModelState},
    },
    encryption::{Cipher, Encrypter},
    foundation::{Application, configuration::Routing, http::Kernel},
    hashing::{HashOptions, Password},
    http::{HttpError, HttpFuture, Json as JsonResponse, Method, Request, Response, StatusCode},
    routing::RoutingError,
    support::facades::{Auth, Route},
    validation::Valid,
};
use serde_json::{Value as Json, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};

#[derive(Clone)]
struct User(ModelState);

impl Model for User {
    type Key = String;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("auth_test_users")
            .primary_key("identity")
            .incrementing(false)
            .timestamps(None, None);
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

impl Authenticatable for User {
    fn username_field() -> &'static str {
        "identity"
    }

    fn get_auth_identifier_name(&self) -> &str {
        "identity"
    }
    fn get_auth_identifier(&self) -> AuthIdentifier {
        self.get_key().unwrap().try_into().unwrap()
    }
    fn get_auth_password_name(&self) -> &str {
        "password"
    }
    fn get_auth_password(&self) -> Option<&str> {
        field(self, "password")
    }
    fn get_remember_token(&self) -> Option<&str> {
        field(self, "remember_token")
    }
    fn set_remember_token(&mut self, token: Option<String>) {
        self.set_attribute("remember_token", token.map_or(Value::Null, Value::Text));
    }
    fn get_remember_token_name(&self) -> &str {
        "remember_token"
    }
    fn get_auth_attribute(&self, name: &str) -> AuthResult<Option<Value>> {
        self.get_attribute_value(name)
            .map_err(|source| AuthError::Backend(Box::new(source)))
    }
}

fn field<'a>(user: &'a User, name: &str) -> Option<&'a str> {
    match user.get_attribute(name) {
        Some(Value::Text(value)) => Some(value),
        _ => None,
    }
}

fn web() -> Result<(), RoutingError> {
    Route::get("/session", session)?;
    Route::get("/quiet", quiet_session)?;
    Route::get("/selected", selected_session)?;
    Route::post("/login", login)?;
    Route::post("/identity-login", login_by_identity)?;
    Route::post("/identity-validate", validate_identity)?;
    Route::post("/incorrect-model-login", login_with_incorrect_model)?;
    Route::post("/logout", logout)?;
    Route::post("/logout-current", logout_current)?;
    Route::group(openrust::routing::RouteGroup::new(), |router| {
        router.get("/private", session).middleware_name("auth");
        router
            .get("/quota", session)
            .middleware_name("throttle:quota,1,web-quota");
        router
            .get("/private/{account}", session)
            .model::<User>("account")?
            .middleware_name("auth");
        router.get("/guest", session).middleware_name("guest");
        Ok(())
    })
}

#[openrust::input]
#[validate(anyone)]
struct IdentityLogin {
    #[validate(required)]
    identity: String,
    #[validate(required)]
    password: Password,
}

async fn login_by_identity(
    auth: TypedAuth<User>,
    Valid(form): Valid<IdentityLogin>,
) -> Result<JsonResponse<Json>, HttpError> {
    let user = auth.attempt_legacy(&form.identity, &form.password).await?;
    Ok(JsonResponse(json!({"user":user.get_auth_identifier()})))
}

async fn login_with_incorrect_model(
    auth: TypedAuth<DatabaseUser>,
    Valid(form): Valid<IdentityLogin>,
) -> Result<Response, HttpError> {
    auth.attempt_legacy(&form.identity, &form.password).await?;
    Ok(Response::no_content())
}

async fn validate_identity(
    auth: TypedAuth<User>,
    Valid(form): Valid<IdentityLogin>,
) -> Result<JsonResponse<Json>, HttpError> {
    let user = auth.validate_legacy(&form.identity, &form.password).await?;
    Ok(JsonResponse(json!({
        "user":user.as_ref().map(Authenticatable::get_auth_identifier),
        "logged_in":auth.check().await?,
    })))
}

fn api() -> Result<(), RoutingError> {
    Route::get("/token", token)?;
    Route::get("/request", custom_request)?;
    Route::group(openrust::routing::RouteGroup::new(), |router| {
        router
            .get("/quota", token)
            .middleware_name("auth:api")
            .middleware_name("throttle:quota,1,api-quota");
        Ok(())
    })?;
    Ok(())
}

fn token(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = Auth::guard(request, Some("api"))?.id().await?;
        Response::json(StatusCode::OK, json!({"user":id}))
    })
}

fn custom_request(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = Auth::guard(request, Some("custom"))?.id().await?;
        Response::json(StatusCode::OK, json!({"user":id}))
    })
}

fn session(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut guard = Auth::session_guard(request, None)?;
        let id = guard.id().await?;
        let remember = guard.via_remember();
        let session = request.session()?;
        Response::json(
            StatusCode::OK,
            json!({
                "user":id, "remember":remember, "id":session.get_id(), "csrf":session.token()
            }),
        )
    })
}

fn quiet_session(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(
        async move { Response::json(StatusCode::OK, json!({"id": request.session()?.get_id()})) },
    )
}

fn selected_session(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Auth::should_use(request, "custom")?;
        quiet_session(request).await
    })
}

fn login(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let email = request
            .input(Some("email"))
            .await?
            .and_then(|value| value.as_str().map(str::to_owned))
            .ok_or(HttpError::InvalidRequest)?;
        let password = request
            .input(Some("password"))
            .await?
            .and_then(|value| value.as_str().map(str::to_owned))
            .ok_or(HttpError::InvalidRequest)?;
        let remember = request
            .input(Some("remember"))
            .await?
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let key = email.to_ascii_lowercase();
        let credentials = Credentials::new([("email", Value::from(email))], password);
        let authenticated = Auth::session_guard(request, None)?
            .attempt_throttled(&credentials, remember, &key, 2, 60)
            .await?;
        if !authenticated {
            return Err(HttpError::Unauthenticated);
        }
        session(request).await
    })
}

fn logout(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Auth::session_guard(request, None)?
            .logout_and_invalidate()
            .await?;
        session(request).await
    })
}

fn logout_current(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Auth::session_guard(request, None)?
            .logout_current_device()
            .await?;
        quiet_session(request).await
    })
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

struct Wire {
    headers: String,
    body: Json,
}

impl Wire {
    fn cookie(&self, name: &str) -> String {
        let prefix = format!("set-cookie: {name}=");
        let line = self
            .headers
            .lines()
            .find(|line| line.starts_with(&prefix))
            .expect(name);
        line.trim_start_matches("set-cookie: ")
            .split(';')
            .next()
            .unwrap()
            .to_owned()
    }
}

async fn send(
    address: SocketAddr,
    method: &str,
    path: &str,
    headers: &str,
    body: &str,
    status: u16,
) -> Wire {
    timeout(Duration::from_secs(7), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let wire = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nConnection: close\r\nContent-Type: application/json\r\nSec-Fetch-Site: same-origin\r\nContent-Length: {}\r\n{headers}\r\n{body}", body.len());
        stream.write_all(wire.as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with(&format!("HTTP/1.1 {status} ")), "{path}: {response}");
        let (headers, body) = response.split_once("\r\n\r\n").unwrap();
        Wire { headers: headers.to_owned(), body: if body.is_empty() || (300..400).contains(&status) { Json::Null } else { serde_json::from_str(body).unwrap() } }
    }).await.unwrap()
}

async fn get(address: SocketAddr, path: &str, cookie: &str, status: u16) -> Wire {
    send(
        address,
        "GET",
        path,
        &format!("Cookie: {cookie}\r\n"),
        "",
        status,
    )
    .await
}

async fn assert_session_user(
    connection: &openrust::database::Connection,
    session: &Wire,
    user: Value,
) {
    let row = connection
        .table("auth_test_sessions")
        .r#where("id", "=", session.body["id"].as_str().unwrap())
        .first_row()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.get("user_id"), Some(&user));
}

#[tokio::test]
async fn bearer_guards_do_not_accept_revoked_tokens_from_a_lagging_reader() {
    for provider in ["database", "users"] {
        let root = tempfile::tempdir().unwrap();
        for file in ["primary.sqlite", "reader.sqlite"] {
            std::fs::File::create(root.path().join(file)).unwrap();
        }
        let mut app=Application::configure_at(root.path().into())
            .with_config(|_,_|Ok([
                ("app".into(),json!({"key":"a".repeat(32),"locale":"en"})),
                ("database".into(),json!({"default":"test","connections":{"test":{"driver":"sqlite","database":"primary.sqlite","read":{"database":"reader.sqlite"},"sticky":false},"replica":{"driver":"sqlite","database":"reader.sqlite"}}})),
                ("auth".into(),json!({"defaults":{"guard":"api"},"guards":{"api":{"driver":"token","provider":"database"}},"providers":{"users":{"driver":"eloquent","model":"TestUser"},"database":{"driver":"database","table":"auth_test_users","identifier":"identity"}}})),
            ].into()))
            .registered(move |app| {app.container().get::<dyn Repository>("config")?.set("auth.guards.api.provider",json!(provider))?;Ok(())})
            .with_route_files(Routing::default().api(api)).create();
        app.boot().await.unwrap();
        app.container()
            .make::<AuthManager>()
            .unwrap()
            .register_model::<User>("TestUser");
        let manager = app.container().make::<DatabaseManager>().unwrap();
        for (connection, credential) in [(None, "current"), (Some("replica"), "revoked")] {
            let db = manager.connection(connection).unwrap();
            db.statement("CREATE TABLE auth_test_users (identity TEXT PRIMARY KEY, password TEXT, remember_token TEXT, api_token TEXT)",&[]).await.unwrap();
            db.statement(
                "INSERT INTO auth_test_users VALUES ('001','hash',NULL,?)",
                &[credential.into()],
            )
            .await
            .unwrap();
        }
        assert_eq!(
            manager
                .connection(None)
                .unwrap()
                .table("auth_test_users")
                .first_row()
                .await
                .unwrap()
                .unwrap()
                .get("api_token"),
            Some(&Value::from("revoked"))
        );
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
        for (credential, expected) in [("revoked", Json::Null), ("current", json!("001"))] {
            let response = send(
                address,
                "GET",
                "/api/token",
                &format!("Authorization: Bearer {credential}\r\n"),
                "",
                200,
            )
            .await;
            assert_eq!(response.body["user"], expected, "{provider}");
        }
        server.abort();
    }
}

async fn verify(database: Json, database_sessions: bool) {
    let mut app = Application::configure_at(std::env::temp_dir())
        .with_config(|_, _| Ok([
            ("app".into(), json!({"key":"a".repeat(32),"locale":"en"})),
            ("session".into(), json!({"driver":"array","cookie":"auth_session","lottery":[0,100]})),
            ("cache".into(), json!({"default":"array","stores":{"array":{"driver":"array"}}})),
            ("hashing".into(), json!({"driver":"bcrypt","bcrypt":{"rounds":5}})),
            ("auth".into(), json!({
                "defaults":{"guard":"web"},
                "guards":{
                    "web":{"driver":"session","provider":"users"},
                    "api":{"driver":"token","provider":"database"},
                    "custom":{"driver":"custom-request"}
                },
                "providers":{
                    "users":{"driver":"eloquent","model":"TestUser"},
                    "database":{"driver":"database","table":"auth_test_users","identifier":"identity"}
                }
            })),
        ].into()))
        .registered(move |app| {
            let config = app.container().get::<dyn Repository>("config")?;
            config.set("database.default", json!("test"))?;
            config.set("database.connections.test", database)?;
            if database_sessions {
                config.set("session.driver", json!("database"))?;
                config.set("session.table", json!("auth_test_sessions"))?;
                config.set("session.encrypt", json!(true))?;
            }
            Ok(())
        })
        .with_route_files(Routing::default().web(web).api(api)).create();
    app.boot().await.unwrap();
    let connection = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    let hasher = app.container().make::<dyn Hasher>().unwrap();
    let manager = app.container().make::<AuthManager>().unwrap();
    manager.register_model::<User>("TestUser");
    let provider = manager.create_user_provider("database").unwrap();
    manager.via_request("custom-request", move |request| {
        let provider = provider.clone();
        Box::pin(async move {
            if request
                .headers()
                .get("x-test-user")
                .is_some_and(|value| value == "001")
            {
                return provider
                    .retrieve_by_id(&AuthIdentifier::String("001".into()))
                    .await;
            }
            Ok(None)
        })
    });
    let hash = hasher
        .make(
            b"good",
            &HashOptions::from_iter([("rounds".into(), json!(4))]),
        )
        .await
        .unwrap();
    for sql in [
        "DROP TABLE IF EXISTS auth_test_users",
        "CREATE TABLE auth_test_users (identity VARCHAR(20) PRIMARY KEY, email VARCHAR(50), password VARCHAR(100), remember_token VARCHAR(100), api_token VARCHAR(100), quota INTEGER)",
    ] {
        connection.statement(sql, &[]).await.unwrap();
    }
    connection.statement("INSERT INTO auth_test_users VALUES ('001', 'a@example.test', ?, NULL, 'CaseSensitive', 1)", &[hash.clone().into()]).await.unwrap();
    if database_sessions {
        for sql in [
            "DROP TABLE IF EXISTS auth_test_sessions",
            "CREATE TABLE auth_test_sessions (id VARCHAR(40) PRIMARY KEY, user_id VARCHAR(20), ip_address VARCHAR(45), user_agent TEXT, payload LONGTEXT NOT NULL, last_activity BIGINT NOT NULL)",
        ] {
            connection.statement(sql, &[]).await.unwrap();
        }
    }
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

    assert_eq!(
        get(address, "/private", "", 401).await.body["message"],
        "Unauthenticated."
    );
    get(address, "/private/missing", "", 401).await;
    let initial = get(address, "/session", "", 200).await;
    if database_sessions {
        assert_session_user(&connection, &initial, Value::Null).await;
    }
    let old_session = initial.cookie("auth_session");
    let guest_header = format!("Cookie: {old_session}\r\n");
    send(
        address,
        "POST",
        "/incorrect-model-login",
        &guest_header,
        r#"{"identity":"a@example.test","password":"good"}"#,
        500,
    )
    .await;
    let unchanged = connection
        .table("auth_test_users")
        .first_row()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(unchanged.get("password"), Some(&Value::from(hash.clone())));
    assert!(get(address, "/session", &old_session, 200).await.body["user"].is_null());
    let rejected = r#"{"email":"other@example.test","password":"wrong"}"#;
    let (one, two) = tokio::join!(
        send(address, "POST", "/login", "", rejected, 401),
        send(address, "POST", "/login", "", rejected, 401)
    );
    assert_eq!(one.body, two.body);
    let limited = send(address, "POST", "/login", "", rejected, 429).await;
    assert!(limited.headers.contains("retry-after:"));
    let login = send(
        address,
        "POST",
        "/login",
        &guest_header,
        r#"{"email":"a@example.test","password":"good","remember":true}"#,
        200,
    )
    .await;
    assert_eq!(login.body["user"], "001");
    if database_sessions {
        assert_session_user(&connection, &login, "001".into()).await;
    }
    let stored = connection
        .table("auth_test_users")
        .first_row()
        .await
        .unwrap()
        .unwrap();
    let Some(Value::Text(updated)) = stored.get("password") else {
        panic!("missing password hash");
    };
    assert_ne!(updated, &hash);
    assert!(
        !hasher
            .needs_rehash(updated, &HashOptions::default())
            .unwrap()
    );

    assert_ne!(login.body["id"], initial.body["id"]);
    assert_ne!(login.body["csrf"], initial.body["csrf"]);
    let logged_in = login.cookie("auth_session");
    let quota = get(address, "/quota", &logged_in, 200).await;
    assert!(quota.headers.contains("x-ratelimit-limit: 1"));
    get(address, "/quota", &logged_in, 429).await;
    let remember = login.cookie("remember_web");
    let encrypter = Encrypter::new([b'a'; 32], Cipher::Aes256Cbc).unwrap();
    let encrypted = percent_encoding::percent_decode_str(remember.split_once('=').unwrap().1)
        .decode_utf8()
        .unwrap();
    let clear = encrypter.decrypt_string(&encrypted).unwrap();
    let clear =
        CookieValuePrefix::validate("remember_web", &clear, encrypter.get_all_keys()).unwrap();
    let recaller: Json = serde_json::from_slice(clear).unwrap();
    assert_eq!(recaller["id"], "001");
    assert!(
        login
            .headers
            .lines()
            .any(|line| line.starts_with("set-cookie: remember_web=")
                && line.to_ascii_lowercase().contains("httponly"))
    );
    get(address, "/private/missing", &logged_in, 404).await;
    let (member, guest) = tokio::join!(
        get(address, "/private", &logged_in, 200),
        get(address, "/session", "", 200)
    );
    assert_eq!(member.body["user"], "001");
    assert!(guest.body["user"].is_null());
    assert!(get(address, "/session", &old_session, 200).await.body["user"].is_null());
    assert!(
        get(address, "/guest", &logged_in, 302)
            .await
            .headers
            .contains("location: /")
    );
    if database_sessions {
        connection
            .statement(
                "UPDATE auth_test_sessions SET user_id = NULL WHERE id = ?",
                &[login.body["id"].as_str().unwrap().into()],
            )
            .await
            .unwrap();
        let quiet = get(address, "/quiet", &logged_in, 200).await;
        assert_eq!(quiet.body["id"], login.body["id"]);
        assert_session_user(&connection, &quiet, "001".into()).await;
        let selected = send(address, "GET", "/selected", "X-Test-User: 001\r\n", "", 200).await;
        assert_session_user(&connection, &selected, "001".into()).await;
        let default = get(address, "/quiet", &selected.cookie("auth_session"), 200).await;
        assert_eq!(default.body["id"], selected.body["id"]);
        assert_session_user(&connection, &default, Value::Null).await;

        let current = send(
            address,
            "POST",
            "/logout-current",
            &format!("Cookie: {logged_in}\r\n"),
            "",
            200,
        )
        .await;
        assert_eq!(current.body["id"], login.body["id"]);
        assert_session_user(&connection, &current, Value::Null).await;
    }

    let recalled = get(address, "/session", &remember, 200).await;
    assert_eq!(recalled.body["user"], "001");
    assert_eq!(recalled.body["remember"], true);
    if database_sessions {
        assert_session_user(&connection, &recalled, "001".into()).await;
    }
    let restored = recalled.cookie("auth_session");
    let logout = send(
        address,
        "POST",
        "/logout",
        &format!("Cookie: {restored}; {remember}\r\n"),
        "",
        200,
    )
    .await;
    assert!(logout.body["user"].is_null());
    if database_sessions {
        assert_session_user(&connection, &logout, Value::Null).await;
    }
    assert_ne!(logout.body["id"], recalled.body["id"]);
    assert_ne!(logout.body["csrf"], recalled.body["csrf"]);
    assert!(get(address, "/session", &remember, 200).await.body["user"].is_null());
    assert!(get(address, "/session", &restored, 200).await.body["user"].is_null());

    let bearer = send(
        address,
        "GET",
        "/api/token",
        "Authorization: Bearer CaseSensitive\r\n",
        "",
        200,
    )
    .await;
    assert_eq!(bearer.body["user"], "001");
    assert!(!bearer.headers.contains("set-cookie:"));
    let bearer_header = "Authorization: Bearer CaseSensitive\r\n";
    let quota = send(address, "GET", "/api/quota", bearer_header, "", 200).await;
    assert!(quota.headers.contains("x-ratelimit-limit: 1"));
    send(address, "GET", "/api/quota", bearer_header, "", 429).await;
    assert!(
        send(
            address,
            "GET",
            "/api/token",
            "Authorization: Bearer casesensitive\r\n",
            "",
            200
        )
        .await
        .body["user"]
            .is_null()
    );
    assert_eq!(
        send(
            address,
            "GET",
            "/api/request",
            "X-Test-User: 001\r\n",
            "",
            200
        )
        .await
        .body["user"],
        "001"
    );
    assert!(get(address, "/api/request", "", 200).await.body["user"].is_null());

    let second_login = send(
        address,
        "POST",
        "/login",
        "",
        r#"{"email":"a@example.test","password":"good","remember":true}"#,
        200,
    )
    .await;
    let old_remember = second_login.cookie("remember_web");
    connection.statement(
        "INSERT INTO auth_test_users (identity, email, password, quota) VALUES ('002', 'second@example.test', ?, 1)",
        &[hash.clone().into()],
    ).await.unwrap();
    let other = send(
        address,
        "POST",
        "/login",
        "",
        r#"{"email":"second@example.test","password":"good"}"#,
        200,
    )
    .await;
    assert_eq!(other.body["user"], "002");
    connection
        .statement("DELETE FROM auth_test_users WHERE identity = '002'", &[])
        .await
        .unwrap();
    let mixed = format!("{}; {old_remember}", other.cookie("auth_session"));
    let rejected = get(address, "/session", &mixed, 200).await;
    assert!(rejected.body["user"].is_null());
    assert_eq!(rejected.body["remember"], false);
    assert_ne!(rejected.body["id"], other.body["id"]);
    assert_remember_expired(&rejected);
    if database_sessions {
        assert_session_user(&connection, &rejected, Value::Null).await;
    }
    let valid = get(address, "/session", &old_remember, 200).await;
    assert_eq!(valid.body["user"], "001");
    assert_eq!(valid.body["remember"], true);
    let new_hash = hasher
        .make(
            b"changed",
            &HashOptions::from_iter([("rounds".into(), json!(4))]),
        )
        .await
        .unwrap();
    connection
        .statement(
            "UPDATE auth_test_users SET password = ?",
            &[new_hash.clone().into()],
        )
        .await
        .unwrap();
    let invalid = get(address, "/session", &old_remember, 200).await;
    assert!(invalid.body["user"].is_null());
    assert_remember_expired(&invalid);

    let validation = send(
        address,
        "POST",
        "/identity-validate",
        "",
        r#"{"identity":"001","password":"changed"}"#,
        200,
    )
    .await;
    assert_eq!(validation.body, json!({"user":"001","logged_in":false}));
    let rehashed = connection
        .table("auth_test_users")
        .first_row()
        .await
        .unwrap()
        .unwrap();
    assert_ne!(rehashed.get("password"), Some(&Value::from(new_hash)));

    let rejected = send(
        address,
        "POST",
        "/identity-login",
        "",
        r#"{"identity":"001","password":"wrong"}"#,
        422,
    )
    .await;
    assert!(rejected.body["errors"]["identity"].is_array());
    let login = send(
        address,
        "POST",
        "/identity-login",
        "",
        r#"{"identity":"001","password":"changed"}"#,
        200,
    )
    .await;
    assert_eq!(login.body["user"], "001");
    assert_eq!(
        get(address, "/session", &login.cookie("auth_session"), 200)
            .await
            .body["user"],
        "001"
    );

    server.abort();
    if database_sessions {
        connection
            .statement("DROP TABLE auth_test_sessions", &[])
            .await
            .unwrap();
    }
    connection
        .statement("DROP TABLE auth_test_users", &[])
        .await
        .unwrap();
}

fn assert_remember_expired(response: &Wire) {
    assert!(
        response.headers.lines().any(|line| {
            line.starts_with("set-cookie: remember_web=")
                && line.to_ascii_lowercase().contains("max-age=0")
        }),
        "未删除失效的记住登录 Cookie"
    );
}

#[tokio::test]
async fn session_authentication_on_sqlite() {
    verify(json!({"driver":"sqlite","database":":memory:"}), false).await;
}

#[tokio::test]
async fn session_authentication_on_mysql() {
    let url = std::env::var("TEST_ELOQUENT_MYSQL_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_ELOQUENT_MYSQL").is_none());
    if let Some(url) = url {
        verify(json!({"url":url}), true).await;
    }
}

#[path = "session_authentication/extensions.rs"]
mod extensions;
