use axum::{
    Json, Router,
    extract::State,
    http::HeaderMap,
    routing::{get, post},
};
use openrust::{
    auth::social,
    foundation::configuration::Routing,
    support::facades::Route,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

type Headers = Arc<Mutex<Vec<String>>>;

async fn profile(State(seen): State<Headers>, headers: HeaderMap) -> Json<Value> {
    record(&seen, &headers);
    Json(json!({"id":42,"login":"tester"}))
}

async fn emails(State(seen): State<Headers>, headers: HeaderMap) -> Json<Value> {
    record(&seen, &headers);
    Json(json!([{"email":"tester@example.test","primary":true,"verified":true}]))
}

fn record(seen: &Headers, headers: &HeaderMap) {
    assert_eq!(headers["authorization"], "Bearer fixture-token");
    seen.lock()
        .unwrap()
        .push(headers["user-agent"].to_str().unwrap().to_owned());
}

#[tokio::test]
async fn builtin_github_uses_a_valid_application_name_on_profile_requests() {
    let seen = Headers::default();
    let remote = Router::new()
        .route(
            "/login/oauth/access_token",
            post(|| async { Json(json!({"access_token":"fixture-token","token_type":"bearer"})) }),
        )
        .route("/api/v3/user", get(profile))
        .route("/api/v3/user/emails", get(emails))
        .with_state(seen.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let github_url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, remote).await.unwrap() });

    for (name, expected) in [
        (Some(json!("Receipt Portal")), "Receipt Portal"),
        (Some(json!("")), "OpenRust"),
        (None, "OpenRust"),
    ] {
        let mut settings = json!({"key":"a".repeat(32),"url":"http://localhost"});
        if let Some(name) = name {
            settings["name"] = name;
        }
        let settings = json!({
            "app": settings,
            "session":{"driver":"array","cookie":"github_session"},
            "social":{"github_url":github_url,"clients":{"github":{
                "client_id":"fixture-client","client_secret":"fixture-secret",
                "redirect":"http://localhost/callback"
            }}}
        })
        .to_string();
        let app = TestApp::create(move |builder| {
            builder
                .with_env("GITHUB_FIXTURE_CONFIG", settings)
                .with_config(|_, env| {
                    Ok(serde_json::from_str(env.get("GITHUB_FIXTURE_CONFIG").unwrap()).unwrap())
                })
                .with_route_files(Routing::default().web(|| {
                    Route::get("/authorize", || social::redirect("github"))?;
                    Route::get("/callback", async || {
                        let user = social::user("github")
                            .await
                            .expect("GitHub 回调应返回用户资料");
                        user.nickname.expect("夹具应提供 GitHub 昵称")
                    })?;
                    Ok(())
                }))
        })
        .unwrap();
        let start = MakesHttpRequests::get(app.app(), "/authorize").await;
        let location = url::Url::parse(start.header("location").unwrap()).unwrap();
        let state = location
            .query_pairs()
            .find(|(k, _)| k == "state")
            .unwrap()
            .1;
        let response = MakesHttpRequests::get(
            app.app(),
            format!("/callback?code=fixture-code&state={state}"),
        )
        .with_cookies_from(&start)
        .await;
        response.assert_ok().assert_see("tester");
        assert_eq!(
            std::mem::take(&mut *seen.lock().unwrap()),
            [expected, expected]
        );
    }
    server.abort();
}
