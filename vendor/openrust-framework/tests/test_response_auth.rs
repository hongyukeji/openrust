use std::panic::{AssertUnwindSafe, catch_unwind};

use openrust::{
    auth::{AuthIdentifier, AuthManager, DatabaseUser, guard::Auth as TypedAuth},
    contracts::{
        auth::{Authenticatable, StatefulGuard as _},
        container::Container as _,
        foundation::Application as _,
        hashing::Hasher,
    },
    database::{DatabaseManager, Value, query::Record},
    foundation::configuration::Routing,
    hash::{HashOptions, Password},
    http::{Body, HttpError, HttpFuture, IntoStatusCode, Json, Request, Response, StatusCode},
    prelude::{Authenticated, Valid},
    routing::{Params, debug_handler},
    support::facades::{Auth, Route},
    testing::{TestApp, TestResponse},
};
use serde_json::json;

#[debug_handler]
async fn profile(Params(section): Params<String>, user: Authenticated<DatabaseUser>) -> String {
    format!("{section}: {}", user.get_auth_identifier())
}

#[derive(serde::Deserialize)]
struct Preview {
    message: String,
}

#[debug_handler]
async fn preview(
    Authenticated(user): Authenticated<DatabaseUser>,
    Json(Preview { message }): Json<Preview>,
) -> String {
    format!("{}: {message}", user.get_auth_identifier())
}

#[openrust::input]
#[validate(anyone)]
struct LoginForm {
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

#[debug_handler]
async fn typed_login(
    auth: TypedAuth<DatabaseUser>,
    Valid(form): Valid<LoginForm>,
) -> Result<Json<AuthIdentifier>, HttpError> {
    let user = auth
        .attempt_legacy(&form.email, &form.password)
        .remember(form.remember)
        .await?;
    Ok(Json(user.get_auth_identifier()))
}

async fn validate_credentials(
    auth: TypedAuth<DatabaseUser>,
    Valid(form): Valid<LoginForm>,
) -> Result<Json<serde_json::Value>, HttpError> {
    let user = auth.validate_legacy(&form.email, &form.password).await?;
    Ok(Json(json!({
        "user": user.as_ref().map(Authenticatable::get_auth_identifier),
        "logged_in": auth.check().await?,
    })))
}

async fn login_validated_user(
    auth: TypedAuth<DatabaseUser>,
    Valid(form): Valid<LoginForm>,
) -> Result<Response, HttpError> {
    let user = auth
        .validate_legacy(&form.email, &form.password)
        .await?
        .ok_or(HttpError::Unauthenticated)?;
    auth.login_legacy(&user).remember(form.remember).await?;
    Ok(Response::no_content())
}

async fn typed_identity(
    auth: TypedAuth<DatabaseUser>,
) -> Result<Json<serde_json::Value>, HttpError> {
    Ok(Json(json!({
        "id": auth.identifier().await?,
        "check": auth.check().await?,
        "user": auth.user().await?.as_ref().map(Authenticatable::get_auth_identifier)
    })))
}

async fn typed_logout(auth: TypedAuth<DatabaseUser>) -> Result<Response, HttpError> {
    auth.logout().await?;
    Ok(Response::no_content())
}

#[openrust::input]
#[validate(anyone)]
struct ConfirmPassword {
    #[validate(required)]
    password: Password,
}

async fn confirm_current_password(
    auth: TypedAuth<DatabaseUser>,
    Valid(form): Valid<ConfirmPassword>,
) -> Result<Json<serde_json::Value>, HttpError> {
    let matches = auth.check_legacy_password(&form.password).await?;
    Ok(Json(json!({"matches":matches})))
}

fn login(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = AuthIdentifier::from(request.route("id").unwrap());
        let mut guard = Auth::session_guard(request, None)?;
        if guard.login_using_id(&id, false).await?.is_none() {
            return Ok(Response::new((StatusCode::UNAUTHORIZED, Body::empty())));
        }
        Ok(Response::new((StatusCode::NO_CONTENT, Body::empty())))
    })
}

fn login_staff(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Auth::should_use(request, "staff").unwrap();
    login(request)
}

fn remember_guard(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let guard = request.route("guard").unwrap().to_owned();
        let id = AuthIdentifier::from(request.route("id").unwrap());
        Auth::should_use(request, &guard)?;
        Auth::session_guard(request, None)?
            .login_using_id(&id, true)
            .await?
            .unwrap();
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn logout_web(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Auth::should_use(request, "web")?;
        Auth::session_guard(request, None)?
            .logout_current_device()
            .await?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn logout(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Auth::session_guard(request, None)?
            .logout_and_invalidate()
            .await?;
        Ok(Response::new((StatusCode::NO_CONTENT, Body::empty())))
    })
}

#[openrust::auth::page(login)]
async fn login_page() -> &'static str {
    "Sign in"
}

#[openrust::auth::page(home)]
async fn home_page() -> &'static str {
    "Account home"
}

#[openrust::auth::page(login)]
async fn second_login_page() -> &'static str {
    "Other sign in"
}

async fn typed_resume(_: Request) -> openrust::http::Redirect {
    openrust::http::Redirect::intended(home_page, ())
}

fn resume(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Ok(openrust::support::facades::Redirect::intended(
            request,
            "/dashboard",
            Default::default(),
        )?
        .into())
    })
}

fn app(marked_pages: bool) -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                let database = match std::env::var("TEST_ELOQUENT_MYSQL_URL") {
                    Ok(url) => json!({"url": url, "prefix":format!("auth_{}_", uuid::Uuid::now_v7().simple())}),
                    Err(_) => json!({"driver":"sqlite","database":":memory:"}),
                };
                Ok([
                ("app".into(), json!({"locale":"en","fallback_locale":"en","url":"http://example.test","key":"a".repeat(32)})),
                ("session".into(), json!({"driver":"array","cookie":"auth_session","lottery":[0,100]})),
                ("database".into(), json!({"default":"fixture","connections":{"fixture":database}})),
                ("auth".into(), json!({
                    "defaults":{"guard":"dashboard"},
                    "guards":{
                        "web":{"driver":"session","provider":"users"},
                        "dashboard":{"driver":"session","provider":"users"},
                        "staff":{"driver":"session","provider":"users"}
                    },
                    "providers":{"users":{"driver":"database","table":"users"}},
                })),
            ].into())
            })
            .with_route_files(
                Routing::default()
                    .web(move || {
                        Route::get("/account", || "account")?;
                        Route::post("/login/{id}", login)?;
                        Route::post("/staff/login/{id}", login_staff)?;
                        Route::post("/remember/{guard}/{id}", remember_guard)?;
                        Route::post("/web/logout", logout_web)?;
                        Route::get("/staff/account", || "staff")?.middleware_name("auth:staff")?;
                        Route::post("/logout", logout)?;
                        Route::get("/profile/{section}", profile)?;
                        Route::post("/profile/preview", preview)?;
                        Route::post("/typed/login", typed_login)?;
                        Route::post("/typed/validate", validate_credentials)?;
                        Route::post("/typed/login-validated", login_validated_user)?;
                        Route::post("/typed/logout", typed_logout)?;
                        Route::post("/typed/check-password", confirm_current_password)?;
                        Route::get("/typed/user", typed_identity)?;
                        if marked_pages {
                            Route::get("/sign-in", login_page)?.middleware_name("guest")?;
                            Route::get("/dashboard", home_page)?.middleware_name("auth")?;
                            Route::get("/ordinary-denial", || async {
                                Err::<String, _>(openrust::abort(401))
                            })?;
                            Route::get("/resume", resume)?;
                        Route::get("/typed-resume", typed_resume)?;
                            Route::get("/legacy-private", || "private")?.middleware(
                                std::sync::Arc::new(
                                    openrust::auth::middleware::Authenticate::default()
                                        .redirect_to("/legacy-login")
                                        .unwrap(),
                                ),
                            )?;
                        }
                        Ok(())
                    })
                    .api(|| {
                        Route::get("/public", || "public")?;
                        Ok(())
                    }),
            )
    }).unwrap()
}

async fn setup(
    marked_pages: bool,
) -> (TestApp, Box<dyn Authenticatable>, Box<dyn Authenticatable>) {
    let mut app = app(marked_pages);
    app.boot().await.unwrap();
    let container = app.app().container();
    let connection = container
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    connection
        .get_schema_builder()
        .create("users", |table| {
            table.string("id", 32).primary();
            table.string("email", 191).nullable();
            table.string("password", 128);
            table.string("remember_token", 128).nullable();
        })
        .await
        .unwrap();
    connection
        .table("users")
        .insert(&["001", "002"].map(|id| {
            Record::from([
                ("id".into(), Value::from(id)),
                ("password".into(), Value::from("hash")),
            ])
        }))
        .await
        .unwrap();
    let manager = container.make::<AuthManager>().unwrap();
    let provider = manager.create_user_provider("users").unwrap();
    let user = provider
        .retrieve_by_id(&"001".into())
        .await
        .unwrap()
        .unwrap();
    let wrong = provider
        .retrieve_by_id(&"002".into())
        .await
        .unwrap()
        .unwrap();
    (app, user, wrong)
}

async fn post(
    app: &mut TestApp,
    uri: &str,
    cookie: Option<&str>,
) -> Result<TestResponse, Box<dyn std::error::Error + Send + Sync>> {
    post_web(app, http::Request::post(uri), Body::empty(), cookie).await
}

async fn post_web(
    app: &mut TestApp,
    posts: http::request::Builder,
    body: Body,
    cookie: Option<&str>,
) -> Result<TestResponse, Box<dyn std::error::Error + Send + Sync>> {
    let mut request = http::Request::get("/account");
    if let Some(cookie) = cookie {
        request = request.header("cookie", cookie);
    }
    let session = app.call(request.body(Body::empty())?).await?;
    let token = session
        .session("_token")
        .and_then(serde_json::Value::as_str)
        .unwrap();
    let cookie = session_cookie(&session);
    app.call(
        posts
            .header("cookie", cookie)
            .header("x-csrf-token", token)
            .body(body)?,
    )
    .await
}

fn session_cookie(response: &TestResponse) -> &str {
    response_cookie(response, "auth_session=")
}

fn response_cookie<'a>(response: &'a TestResponse, prefix: &str) -> &'a str {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|header| header.to_str().ok())
        .find(|header| header.starts_with(prefix))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
}

#[derive(Clone)]
struct NativeIdentity<I>(I);

impl<I> openrust::auth::Authenticatable for NativeIdentity<I>
where
    I: Clone + serde::Serialize + serde::de::DeserializeOwned + PartialEq + Send + Sync + 'static,
{
    type Id = I;

    fn auth_id(&self) -> I {
        self.0.clone()
    }

    fn auth_password(&self) -> Option<&openrust::hash::PasswordHash> {
        None
    }

    fn remember_token(&self) -> Option<&str> {
        None
    }
}

#[tokio::test]
async fn login_logout_and_selected_guard_use_the_session_written_by_the_kernel() {
    let (mut app, user, wrong) = setup(false).await;
    let native = NativeIdentity("001".to_owned());
    let guest = app.get("/account").await.unwrap();
    guest.assert_guest();
    assert_panics(|| {
        guest.assert_authenticated_as(&native);
    });
    app.call(
        http::Request::post("/login/001")
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(403)
    .assert_guest();
    post(&mut app, "/login/unknown", None)
        .await
        .unwrap()
        .assert_status(401)
        .assert_guest();

    let response = post(&mut app, "/login/001", None).await.unwrap();
    response
        .assert_status(204)
        .assert_authenticated()
        .assert_authenticated_as(&native)
        .assert_authenticated_as_legacy(user.as_ref());
    assert_panics(|| {
        response.assert_guest();
    });
    assert_panics(|| {
        response.assert_authenticated_as_legacy(wrong.as_ref());
    });
    assert_panics(|| {
        response.assert_authenticated_as(&NativeIdentity(1_u64));
    });
    assert_eq!(response.session("login_dashboard"), Some(&json!("001")));

    let cookie = session_cookie(&response);
    app.call(
        http::Request::get("/account")
            .header("cookie", cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_authenticated_as(&native);
    post(&mut app, "/logout", Some(cookie))
        .await
        .unwrap()
        .assert_status(StatusCode::NO_CONTENT)
        .assert_guest();

    post(&mut app, "/staff/login/001", None)
        .await
        .unwrap()
        .assert_authenticated_as(&native)
        .assert_session_present("login_staff");
    let response = app.get("/api/public").await.unwrap();
    assert_panics(|| {
        response.assert_guest();
    });
    assert_panics(|| {
        response.assert_authenticated();
    });
    assert_panics(|| {
        response.assert_authenticated_as(&native);
    });
}

#[tokio::test]
async fn web_logout_preserves_the_named_guard_and_its_recaller() {
    let (mut app, user, staff) = setup(false).await;
    let web = post(&mut app, "/remember/web/001", None).await.unwrap();
    web.assert_authenticated_as_legacy(user.as_ref())
        .assert_cookie_present("remember_web");
    assert_eq!(web.session("_auth.web.id"), Some(&json!("001")));
    let both = post(&mut app, "/remember/staff/002", Some(session_cookie(&web)))
        .await
        .unwrap();
    both.assert_authenticated_as_legacy(staff.as_ref())
        .assert_cookie_present("remember_staff");
    assert_eq!(both.session("_auth.web.id"), Some(&json!("001")));
    assert_eq!(both.session("login_staff"), Some(&json!("002")));
    let logout = post(&mut app, "/web/logout", Some(session_cookie(&both)))
        .await
        .unwrap();
    logout
        .assert_status(204)
        .assert_guest()
        .assert_session_missing("_auth.web.id")
        .assert_cookie_expired("remember_web")
        .assert_cookie_missing("remember_staff");
    assert_eq!(logout.session("login_staff"), Some(&json!("002")));
    for cookie in [
        session_cookie(&logout),
        response_cookie(&both, "remember_staff="),
    ] {
        app.call(
            http::Request::get("/staff/account")
                .header("cookie", cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .assert_ok()
        .assert_authenticated_as_legacy(staff.as_ref())
        .assert_session_missing("_auth.web.id");
    }
}

#[tokio::test]
async fn status_accepts_the_http_type_and_numeric_values() {
    let mut app = app(false);
    let response = app.get("/api/public").await.unwrap();
    response.assert_status(200).assert_status(StatusCode::OK);
    assert_eq!(999u16.into_status_code().as_u16(), 999);
    assert_panics(|| {
        response.assert_status(42);
    });
    assert_panics(|| {
        response.assert_status(201);
    });
}

#[tokio::test]
async fn typed_identity_uses_the_current_session_and_keeps_body_extraction() {
    let (mut app, _, _) = setup(false).await;
    let guest = app
        .call(
            http::Request::get("/profile/private")
                .header("accept", "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    guest.assert_status(401);
    assert!(guest.json()["message"].is_string());

    let login = post(&mut app, "/login/001", None).await.unwrap();
    let cookie = session_cookie(&login);
    let profile = app
        .call(
            http::Request::get("/profile/private")
                .header("cookie", cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    profile.assert_ok().assert_see_html("private: 001");

    let token = profile.session("_token").unwrap().as_str().unwrap();
    for (body, status) in [(r#"{"message":"draft"}"#, 200), ("{}", 422), ("{", 400)] {
        let result = app
            .call(
                http::Request::post("/profile/preview")
                    .header("cookie", cookie)
                    .header("x-csrf-token", token)
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        result.assert_status(status);
        if status == 200 {
            result.assert_see_html("001: draft");
        }
    }
    app.get("/profile/private")
        .await
        .unwrap()
        .assert_status(401);
}

fn assert_panics(invoke: impl FnOnce()) {
    assert!(catch_unwind(AssertUnwindSafe(invoke)).is_err());
}

#[tokio::test]
async fn annotated_pages_redirect_and_preserve_only_the_browser_get_target() {
    let (mut app, _, _) = setup(true).await;
    let routes = app.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    let table: Vec<serde_json::Value> = serde_json::from_str(&routes.stdout).unwrap();
    for uri in ["sign-in", "dashboard"] {
        assert!(table.iter().any(|route| route["uri"] == uri));
    }
    app.get("/sign-in").await.unwrap().assert_ok();
    let protected = "http://example.test/profile/private?tab=settings";

    let head = app
        .call(http::Request::head(protected).body(Body::empty()).unwrap())
        .await
        .unwrap();
    head.assert_status(302)
        .assert_header("location", "http://example.test/sign-in");
    assert_eq!(head.session("url.intended"), None);

    let json = app
        .call(
            http::Request::get(protected)
                .header("accept", "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    json.assert_status(401);
    assert_eq!(json.session("url.intended"), None);

    app.get("/ordinary-denial")
        .await
        .unwrap()
        .assert_status(401)
        .assert_header_missing("location")
        .assert_session_missing("url.intended");

    let guest = app.get(protected).await.unwrap();
    guest
        .assert_status(302)
        .assert_header("location", "http://example.test/sign-in")
        .assert_session_has("url.intended", json!(protected));
    let middleware = app.get("/dashboard").await.unwrap();
    middleware
        .assert_status(302)
        .assert_header("location", "http://example.test/sign-in");
    app.get("/legacy-private")
        .await
        .unwrap()
        .assert_status(302)
        .assert_header("location", "/legacy-login");

    let login = post(&mut app, "/login/001", Some(session_cookie(&guest)))
        .await
        .unwrap();
    let cookie = session_cookie(&login);
    for (uri, target) in [
        ("/typed-resume", protected),
        ("/typed-resume", "http://example.test/dashboard"),
        ("/resume", "http://example.test/dashboard"),
        ("/sign-in", "http://example.test/dashboard"),
    ] {
        app.call(
            http::Request::get(uri)
                .header("cookie", cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .assert_status(302)
        .assert_header("location", target);
    }
}

#[tokio::test]
async fn conflicting_page_marks_fail_route_boot() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().routes(|| {
            Route::get("/login", login_page)?;
            Route::get("/other", second_login_page)?;
            Ok(())
        }))
    })
    .unwrap();
    let error = app.boot().await.unwrap_err();
    assert!(
        format!("{error:?}").contains("认证页面重复登记"),
        "{error:?}"
    );
}

#[tokio::test]
async fn browsers_reach_the_marked_login_over_tcp() {
    use openrust::{
        contracts::http::Kernel as _,
        foundation::{Application, http::Kernel},
    };
    use tokio::net::TcpListener;

    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(|_, _| {
            Ok([
                ("app".into(), json!({"locale":"en","key":"a".repeat(32)})),
                ("session".into(), json!({"driver":"array"})),
                (
                    "auth".into(),
                    json!({"defaults":{"guard":"test"},"guards":{"test":{"driver":"wire-guest"}}}),
                ),
            ]
            .into())
        })
        .with_route_files(Routing::default().web(|| {
            Route::get("/sign-in", login_page)?.middleware_name("guest")?;
            Route::get("/profile/{section}", profile)?;
            Ok(())
        }))
        .create();
    app.boot().await.unwrap();
    app.container()
        .make::<AuthManager>()
        .unwrap()
        .via_request("wire-guest", |_| Box::pin(async { Ok(None) }));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = std::sync::Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let transport = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();

    let response = transport
        .get(format!("{origin}/profile/private?tab=one"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FOUND);
    let location = response.headers()["location"].to_str().unwrap();
    assert_eq!(location, format!("{origin}/sign-in"));
    let page = transport.get(location).send().await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.text().await.unwrap(), "Sign in");

    let response = transport
        .get(format!("{origin}/profile/private"))
        .header("accept", "application/json")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(!response.headers().contains_key("location"));
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn typed_auth_uses_real_session_validation_login_remember_and_logout() {
    let (mut app, user, _) = setup(false).await;
    let container = app.app().container();
    let hasher = container.make::<dyn Hasher>().unwrap();
    let password_hash = hasher
        .make(b"fixture-password", &HashOptions::default())
        .await
        .unwrap();
    container
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap()
        .table("users")
        .r#where("id", "=", "001")
        .update(Record::from([
            ("email".into(), Value::from("member@example.test")),
            ("password".into(), Value::from(password_hash)),
        ]))
        .await
        .unwrap();

    let credentials =
        json!({"email":"member@example.test","password":"fixture-password","remember":true});
    let send_json = |path| {
        http::Request::post(path)
            .header("accept", "application/json")
            .header("content-type", "application/json")
    };

    let validate = post_web(
        &mut app,
        send_json("/typed/validate"),
        Body::from(credentials.to_string()),
        None,
    )
    .await
    .unwrap();
    validate
        .assert_ok()
        .assert_json_path("user", json!("001"))
        .assert_json_path("logged_in", json!(false))
        .assert_guest();

    let rejected = post_web(
        &mut app,
        send_json("/typed/login"),
        Body::from(json!({"email":"member@example.test","password":"wrong-pass"}).to_string()),
        None,
    )
    .await
    .unwrap();
    rejected
        .assert_status(422)
        .assert_json_path(
            "errors.email.0",
            json!("These credentials do not match our records."),
        )
        .assert_guest();

    let browser_rejected = post_web(
        &mut app,
        http::Request::post("/typed/login")
            .header("content-type", "application/x-www-form-urlencoded")
            .header("referer", "http://example.test/account"),
        Body::from("email=member%40example.test&password=wrong-pass"),
        None,
    )
    .await
    .unwrap();
    browser_rejected.assert_status(302).assert_guest();
    assert!(browser_rejected.session("_old_input.password").is_none());

    let login = post_web(
        &mut app,
        send_json("/typed/login"),
        Body::from(credentials.to_string()),
        Some(session_cookie(&validate)),
    )
    .await
    .unwrap();
    login
        .assert_ok()
        .assert_authenticated_as_legacy(user.as_ref())
        .assert_cookie_present("remember_dashboard");
    assert_eq!(login.try_json::<String>().unwrap(), "001");
    assert_ne!(
        validate.cookie("auth_session").unwrap(),
        login.cookie("auth_session").unwrap()
    );

    app.call(
        http::Request::get("/typed/user")
            .header("cookie", session_cookie(&login))
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_ok()
    .assert_json_path("id", json!("001"))
    .assert_json_path("check", json!(true))
    .assert_json_path("user", json!("001"));
    app.get("/typed/user")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("check", json!(false))
        .assert_guest();

    for (password, cookie, matches) in [
        ("fixture-password", Some(session_cookie(&login)), true),
        ("wrong-pass", Some(session_cookie(&login)), false),
        ("fixture-password", None, false),
    ] {
        let response = post_web(
            &mut app,
            send_json("/typed/check-password"),
            Body::from(json!({"password":password}).to_string()),
            cookie,
        )
        .await
        .unwrap();
        response
            .assert_ok()
            .assert_json_path("matches", json!(matches));
        assert!(response.session("auth.password_confirmed_at").is_none());
    }

    post(&mut app, "/typed/logout", Some(session_cookie(&login)))
        .await
        .unwrap()
        .assert_status(204)
        .assert_guest();

    let login = post_web(
        &mut app,
        send_json("/typed/login-validated"),
        Body::from(
            json!({"email":"member@example.test","password":"fixture-password"}).to_string(),
        ),
        None,
    )
    .await
    .unwrap();
    login
        .assert_status(204)
        .assert_authenticated_as_legacy(user.as_ref())
        .assert_cookie_missing("remember_dashboard");
}
