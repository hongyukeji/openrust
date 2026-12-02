use std::panic::{AssertUnwindSafe, catch_unwind};

use openrust::{
    auth::{AuthIdentifier, AuthManager},
    contracts::{
        auth::{Authenticatable, StatefulGuard as _},
        container::Container as _,
        foundation::Application as _,
    },
    database::DatabaseManager,
    foundation::configuration::Routing,
    http::{Body, HttpError, HttpFuture, IntoStatusCode, Request, Response, StatusCode},
    support::facades::{Auth, Route},
    testing::{TestApp, TestResponse},
};
use serde_json::json;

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

fn app() -> TestApp {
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
                    .web(|| {
                        Route::get("/account", || "account")?;
                        Route::post("/login/{id}", login)?;
                        Route::post("/staff/login/{id}", login_staff)?;
                        Route::post("/logout", logout)?;
                        Ok(())
                    })
                    .api(|| {
                        Route::get("/public", || "public")?;
                        Ok(())
                    }),
            )
    }).unwrap()
}

async fn setup() -> (TestApp, Box<dyn Authenticatable>, Box<dyn Authenticatable>) {
    let mut app = app();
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
    let (mut app, user, wrong) = setup().await;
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
    let mut app = app();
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

fn assert_panics(invoke: impl FnOnce()) {
    assert!(catch_unwind(AssertUnwindSafe(invoke)).is_err());
}
