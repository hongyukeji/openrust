use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    database::DatabaseManager,
    foundation::configuration::Routing,
    http::{BorrowedNext, HttpError, Json, Method, Request, Response, StatusCode, middleware},
    routing::{Router, RoutingError},
    session::Session,
    support::facades::Session as SessionFacade,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::{Value, json};

async fn start(session: Session) -> Result<Json<Value>, HttpError> {
    session.put("cart", ["first", "second"]);
    session.put("cart.1", "updated");
    session.put("cart.2", "appended");
    session.forget("cart.1");
    session.put("empty", Value::Null);
    session.now("temporary", true);
    session.flash("status", "saved");
    SessionFacade::flash_input(json!({"profile":{"email":"reader@example.test"}}))?;
    assert_eq!(
        session.old::<String>("profile.email").as_deref(),
        Some("reader@example.test")
    );
    assert_eq!(session.pull::<bool>("cart.0"), None);
    assert_eq!(
        session.clone().get::<String>("cart.0").as_deref(),
        Some("first")
    );
    assert_eq!(SessionFacade::get("cart.2")?, Some(json!("appended")));
    assert!(session.exists("empty"));
    assert!(!session.has("empty"));
    assert!(session.all().contains_key("_token"));
    snapshot(session)
}

fn snapshot(session: Session) -> Result<Json<Value>, HttpError> {
    Ok(Json(json!({
        "id": session.id(),
        "token": session.token(),
        "cart": session.get::<Value>("cart"),
        "status": session.get::<String>("status"),
        "temporary": session.has("temporary"),
        "previous_url": session.previous_url(),
    })))
}

async fn keep(session: Session) -> Result<Json<Value>, HttpError> {
    session.keep(["status"]);
    snapshot(session)
}

async fn read(session: Session) -> Result<Json<Value>, HttpError> {
    snapshot(session)
}

async fn rotate(session: Session) -> Result<Json<Value>, HttpError> {
    session.regenerate()?;
    let intermediate = session.id();
    let token = session.token();
    session.regenerate()?;
    assert_ne!(session.id(), intermediate);
    assert_ne!(session.token(), token);
    let current = openrust::session::csrf_token()?;
    assert_eq!(current, session.token());
    assert_eq!(
        openrust::session::csrf_field()?.as_str(),
        format!(r#"<input type="hidden" name="_token" value="{current}" autocomplete="off">"#)
    );
    snapshot(session)
}

async fn invalidate(session: Session) -> Result<Json<Value>, HttpError> {
    session.invalidate()?;
    snapshot(session)
}

async fn flush(session: Session) -> Result<Json<Value>, HttpError> {
    session.flush();
    snapshot(session)
}

#[middleware]
async fn rewrite_after_dispatch(request: &mut Request, next: BorrowedNext<'_>) -> Response {
    let response = next.run(request).await;
    request.parts_mut().uri = "/internal".parse().unwrap();
    request.set_method(Method::POST);
    response
}

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router
        .get("/typed-session/start", start)?
        .middleware(rewrite_after_dispatch());
    router.get("/typed-session/read", read)?;
    router.get("/typed-session/keep", keep)?;
    router.get("/typed-session/rotate", rotate)?;
    router.get("/typed-session/invalidate", invalidate)?;
    router.get("/typed-session/flush", flush)?;
    Ok(())
}

#[tokio::test]
async fn typed_session_and_facade_share_one_cookie_backed_store() {
    let mut fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                let mut settings = std::collections::BTreeMap::from([
                    ("app".into(), json!({"locale":"en","key":"a".repeat(32)})),
                    ("session".into(), json!({"driver":"array","cookie":"typed_session"})),
                ]);
                if let Ok(url) = std::env::var("TEST_MYSQL_URL") {
                    settings.insert("session".into(), json!({"driver":"database","table":"typed_sessions","cookie":"typed_session"}));
                    settings.insert("database".into(), json!({"default":"fixture","connections":{"fixture":{"url":url}}}));
                }
                Ok(settings)
            })
            .with_routing(Routing::default().web(routes).api(|router: &mut Router| {
                router.get("/typed-session/read", read)?;
                Ok(())
            }))
    })
    .unwrap();
    fixture.boot().await.unwrap();
    let app = fixture.app();
    if std::env::var_os("TEST_MYSQL_URL").is_some() {
        let manager = app.container().make::<DatabaseManager>().unwrap();
        let connection = manager.connection(None).unwrap();
        let version = connection.scalar("SELECT VERSION()", &[]).await.unwrap();
        assert!(
            matches!(version, openrust::database::Value::Text(version) if version.starts_with("8.4."))
        );
        connection.statement(
            "CREATE TABLE typed_sessions (id VARCHAR(255) PRIMARY KEY, user_id BIGINT NULL, ip_address VARCHAR(45) NULL, user_agent TEXT NULL, payload TEXT NOT NULL, last_activity BIGINT NOT NULL)",
            &[],
        ).await.unwrap();
    }

    let seeded = MakesHttpRequests::get(app, "/typed-session/start?page=2").await;
    seeded
        .assert_ok()
        .assert_json_path("cart", json!(["first", null, "appended"]))
        .assert_json_path("status", json!("saved"))
        .assert_json_path("temporary", json!(true))
        .assert_cookie_present("typed_session");
    let seeded_payload = seeded.json();
    let id = &seeded_payload["id"];
    let token = &seeded_payload["token"];
    assert_eq!(token.as_str().unwrap().len(), 40);

    let kept = MakesHttpRequests::get(app, "/typed-session/keep")
        .with_cookies_from(&seeded)
        .await;
    kept.assert_ok()
        .assert_json_path("id", id)
        .assert_json_path("token", token)
        .assert_json_path("status", json!("saved"))
        .assert_json_path("temporary", json!(false));
    let payload = kept.json();
    assert!(
        payload["previous_url"]
            .as_str()
            .unwrap()
            .ends_with("/typed-session/start?page=2")
    );

    let rotated = MakesHttpRequests::get(app, "/typed-session/rotate")
        .with_cookies_from(&kept)
        .await;
    rotated
        .assert_ok()
        .assert_json_path("cart", json!(["first", null, "appended"]))
        .assert_json_path("status", json!("saved"));
    let rotated_payload = rotated.json();
    assert_ne!(&rotated_payload["id"], id);
    assert_ne!(&rotated_payload["token"], token);

    MakesHttpRequests::get(app, "/typed-session/read")
        .with_cookies_from(&seeded)
        .await
        .assert_ok()
        .assert_json_path("cart", &Value::Null);

    let flushed = MakesHttpRequests::get(app, "/typed-session/flush")
        .with_cookies_from(&rotated)
        .await;
    flushed
        .assert_ok()
        .assert_json_path("token", &rotated_payload["token"])
        .assert_json_path("cart", &Value::Null);

    let invalidated = MakesHttpRequests::get(app, "/typed-session/invalidate")
        .with_cookies_from(&flushed)
        .await;
    invalidated
        .assert_ok()
        .assert_json_path("cart", &Value::Null);
    let invalidated_payload = invalidated.json();
    assert_ne!(invalidated_payload["id"], rotated_payload["id"]);
    assert_ne!(invalidated_payload["token"], rotated_payload["token"]);
    assert_eq!(invalidated_payload["token"].as_str().unwrap().len(), 40);

    MakesHttpRequests::get(app, "/api/typed-session/read")
        .await
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}
