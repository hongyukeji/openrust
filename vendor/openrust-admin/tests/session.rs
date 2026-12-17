use openrust::{
    contracts::hashing::Hasher,
    database::{DatabaseManager, Value},
    hashing::{BcryptConfig, BcryptHasher, HashOptions},
    http::Body,
    testing::{TestApp, TestResponse},
};
use serde_json::json;

struct Reports;
impl openrust_admin::Resource for Reports {
    const PATH: &'static str = "reports";
    const ABILITY: &'static str = "report";
    const FIELDS: &'static [openrust_admin::Field] =
        &[openrust_admin::Field::new("id", "编号").sortable()];
    fn scope(
        _: &serde_json::Value,
        _: openrust_admin::Operation,
    ) -> Result<openrust::database::query::Builder<'static>, openrust::http::HttpError> {
        Ok(openrust::support::facades::Db::table("reports")?)
    }
    fn creating(
        _: &serde_json::Value,
        values: openrust::database::query::Values,
    ) -> Result<openrust::database::query::Values, openrust::http::HttpError> {
        Ok(values)
    }
}

fn cookie(response: &TestResponse) -> String {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| v.split(';').next())
        .find(|v| v.starts_with("admin_session="))
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn login_rotates_cookie_and_logout_revokes_it() {
    let mut app=TestApp::create(|b|b.with_config(|root,_|{
        std::fs::write(root.join("users.sqlite"),[]).unwrap();
        Ok([
            ("app".into(),json!({"locale":"en","fallback_locale":"en","key":"01234567890123456789012345678901","cipher":"AES-256-CBC"})),
            ("database".into(),json!({"default":"test","connections":{"test":{"driver":"sqlite","database":root.join("users.sqlite"),"max_connections":1}}})),
            ("cache".into(),json!({"default":"file","stores":{"file":{"driver":"file","path":root.join("cache"),"lock_path":root.join("locks")}}})),
            ("hashing".into(),json!({"driver":"bcrypt","bcrypt":{"rounds":4}})),
            ("session".into(),json!({"driver":"array","cookie":"admin_session"})),
            ("auth".into(),json!({"defaults":{"guard":"web"},"guards":{"web":{"driver":"session","provider":"users"}},"providers":{"users":{"driver":"database","table":"users"}}})),
        ].into())
    }).with_route_files(openrust::foundation::configuration::Routing::default().api(openrust_admin::register::<Reports>)).with_providers(openrust_admin::package_providers())).unwrap();
    app.boot().await.unwrap();
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement(
        "CREATE TABLE users(id INTEGER PRIMARY KEY,email TEXT,password TEXT,remember_token TEXT)",
        &[],
    )
    .await
    .unwrap();
    let hash = BcryptHasher::new(BcryptConfig {
        rounds: 4,
        verify: true,
        limit: None,
    })
    .make(b"session-fixture", &HashOptions::new())
    .await
    .unwrap();
    db.statement(
        "INSERT INTO users(id,email,password) VALUES (1,'admin@example.test',?)",
        &[Value::Text(hash)],
    )
    .await
    .unwrap();
    for _ in 0..2 {
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
        app.artisan(["admin:user", "1"]).await.assert_successful();
    }
    let session = app.get("/api/admin/v1/session").await.unwrap();
    session
        .assert_ok()
        .assert_json_path("data.authenticated", false);
    let initial = cookie(&session);
    let post = |action: &str, session: &str, token: &str, data: serde_json::Value| {
        http::Request::post(format!("/api/admin/v1/{action}"))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("cookie", session)
            .header("x-csrf-token", token)
            .body(Body::from(data.to_string()))
            .unwrap()
    };
    let me = |session: &str| {
        http::Request::get("/api/admin/v1/me")
            .header("cookie", session)
            .header("accept", "application/json")
            .body(Body::empty())
            .unwrap()
    };
    let token = session.json()["data"]["csrf_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let login = app
        .call(post(
            "login",
            &initial,
            &token,
            json!({"email":"admin@example.test","password":"session-fixture"}),
        ))
        .await
        .unwrap();
    login.assert_ok().assert_json_path("data.allowed", true);
    let signed_in = cookie(&login);
    let menus = || {
        http::Request::get("/api/admin/v1/menus")
            .header("cookie", &signed_in)
            .body(Body::empty())
            .unwrap()
    };
    app.call(menus())
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.0.resource", "reports");
    db.statement(
        "DELETE FROM admin_role_permissions WHERE ability='report.view_any'",
        &[],
    )
    .await
    .unwrap();
    app.call(menus())
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data", json!([]));
    let next = login.json()["data"]["csrf_token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(next, token);
    app.call(me(&initial)).await.unwrap().assert_status(401);
    app.call(me(&signed_in))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.id", 1);
    db.statement("DELETE FROM admin_role_users WHERE user_id=1", &[])
        .await
        .unwrap();
    app.call(me(&signed_in)).await.unwrap().assert_status(403);
    app.call(post("logout", &signed_in, &next, json!({})))
        .await
        .unwrap()
        .assert_status(204);
    app.call(me(&signed_in)).await.unwrap().assert_status(401);
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.artisan(["admin:user", "1"]).await.assert_successful();
}
