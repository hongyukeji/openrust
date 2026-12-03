use std::panic::{AssertUnwindSafe, catch_unwind};

use openrust::{
    auth::{AuthIdentifier, AuthManager, DatabaseUser},
    contracts::{
        auth::{Authenticatable, StatefulGuard as _},
        container::Container as _,
        foundation::Application as _,
    },
    database::DatabaseManager,
    foundation::configuration::Routing,
    http::{Body, HttpError, HttpFuture, IntoStatusCode, Json, Request, Response, StatusCode},
    prelude::Authenticated,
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

fn login(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = AuthIdentifier::from(request.route("id").unwrap());
        let mut guard = Auth::session_guard(request, None)?;
        if guard.login_using_id(&id, false).await?.is_none() {
            return Ok(Response::new(StatusCode::UNAUTHORIZED, Body::empty()));
        }
        Ok(Response::new(StatusCode::NO_CONTENT, Body::empty()))
    })
}

fn login_staff(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Auth::should_use(request, "staff").unwrap();
    login(request)
}

fn logout(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Auth::session_guard(request, None)?
            .logout_and_invalidate()
            .await?;
        Ok(Response::new(StatusCode::NO_CONTENT, Body::empty()))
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
                    Ok(url) => json!({"url": url}),
                    Err(_) => json!({"driver":"sqlite","database":":memory:"}),
                };
                Ok([
                ("app".into(), json!({"locale":"en","fallback_locale":"en","url":"http://example.test","key":"a".repeat(32)})),
                ("session".into(), json!({"driver":"array","cookie":"auth_session","lottery":[0,100]})),
                ("database".into(), json!({"default":"fixture","connections":{"fixture":database}})),
                ("auth".into(), json!({
                    "defaults":{"guard":"dashboard"},
                    "guards":{
                        "dashboard":{"driver":"session","provider":"users"},
                        "staff":{"driver":"session","provider":"users"}
                    },
                    "providers":{"users":{"driver":"database","table":"users"}},
                })),
            ].into())
            })
            .with_routing(
                Routing::default()
                    .web(move || {
                        Route::get("/account", || "account")?;
                        Route::post("/login/{id}", login)?;
                        Route::post("/staff/login/{id}", login_staff)?;
                        Route::post("/logout", logout)?;
                        Route::get("/profile/{section}", profile)?;
                        Route::post("/profile/preview", preview)?;
                        if marked_pages {
                            Route::get("/sign-in", login_page)?.middleware_name("guest")?;
                            Route::get("/dashboard", home_page)?.middleware_name("auth")?;
                            Route::get("/resume", resume)?;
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
        .statement(
            "CREATE TABLE users (id VARCHAR(32) PRIMARY KEY, password VARCHAR(128) NOT NULL, remember_token VARCHAR(128))",
            &[],
        )
        .await
        .unwrap();
    connection
        .statement(
            "INSERT INTO users (id, password) VALUES ('001', 'hash'), ('002', 'hash')",
            &[],
        )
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
        http::Request::post(uri)
            .header("cookie", cookie)
            .header("x-csrf-token", token)
            .body(Body::empty())?,
    )
    .await
}

fn session_cookie(response: &TestResponse) -> &str {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|header| header.to_str().ok())
        .find(|header| header.starts_with("auth_session="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
}

#[tokio::test]
async fn login_logout_and_selected_guard_use_the_session_written_by_the_kernel() {
    let (mut app, user, wrong) = setup(false).await;
    app.get("/account").await.unwrap().assert_guest();
    app.call(
        http::Request::post("/login/001")
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(419)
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
        .assert_authenticated_as(user.as_ref());
    assert_panics(|| {
        response.assert_guest();
    });
    assert_panics(|| {
        response.assert_authenticated_as(wrong.as_ref());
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
    .assert_authenticated_as(user.as_ref());
    post(&mut app, "/logout", Some(cookie))
        .await
        .unwrap()
        .assert_status(StatusCode::NO_CONTENT)
        .assert_guest();

    post(&mut app, "/staff/login/001", None)
        .await
        .unwrap()
        .assert_authenticated_as(user.as_ref())
        .assert_session_present("login_staff");
    let response = app.get("/api/public").await.unwrap();
    assert_panics(|| {
        response.assert_guest();
    });
    assert_panics(|| {
        response.assert_authenticated();
    });
    assert_panics(|| {
        response.assert_authenticated_as(user.as_ref());
    });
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
    assert!(guest.json::<serde_json::Value>().unwrap()["message"].is_string());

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
    profile.assert_ok().assert_see("private: 001", false);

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
            result.assert_see("001: draft", false);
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

    let guest = app.get(protected).await.unwrap();
    guest
        .assert_status(302)
        .assert_header("location", "http://example.test/sign-in")
        .assert_session_has("url.intended", Some(&json!(protected)));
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
        ("/resume", protected),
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
        builder.with_routing(Routing::default().routes(|| {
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
    let mut app = Application::configure(root.path().to_path_buf())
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
        .with_routing(Routing::default().web(|| {
            Route::get("/sign-in", login_page)?.middleware_name("guest")?;
            Route::get("/profile/{section}", profile)?;
            Ok(())
        }))
        .create()
        .unwrap();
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
