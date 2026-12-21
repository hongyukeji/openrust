//! 经真实 Sanctum Guard 和管理资源路由验证个人令牌的授权上限。
use super::*;
use openrust::{
    database::eloquent::{Model, ModelMetadata, ModelState},
    sanctum::{HasApiTokens, Sanctum},
};

struct Owner<const OTHER: bool = false>(ModelState);
impl<const OTHER: bool> Model for Owner<OTHER> {
    type Key = openrust::database::Value;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;
    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("users").timestamps(None, None);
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
impl<const OTHER: bool> Authenticatable for Owner<OTHER> {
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
        None
    }
    fn get_remember_token(&self) -> Option<&str> {
        None
    }
    fn set_remember_token(&mut self, _: Option<String>) {}
    fn get_remember_token_name(&self) -> &str {
        "remember_token"
    }
}
impl<const OTHER: bool> HasApiTokens for Owner<OTHER> {}

struct Notes;
impl Resource for Notes {
    const PATH: &'static str = "notes";
    const ABILITY: &'static str = "note";
    const BEARER: bool = true;
    const PROTECTED_FIELDS: &'static [&'static str] = &["secret"];
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("title", "标题").writable("required|string"),
        Field::new("secret", "备注"),
    ];
    fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(openrust::support::facades::Db::table("notes")?)
    }
}

fn application_with_tokens() -> TestApp {
    TestApp::create(|b|{
        let providers = openrust_admin::package_providers();
        #[cfg(feature="activitylog")]
        let providers = providers.into_iter().chain(openrust_activitylog::package_providers()).collect::<Vec<_>>();
        b.with_config(|root,_|{
            std::fs::write(root.join("site.sqlite"),[]).unwrap();
            Ok([
                ("database".into(),json!({"default":"test","connections":{"test":{"driver":"sqlite","database":root.join("site.sqlite"),"max_connections":1}}})),
                ("api".into(),json!({"prefix":"service"})),
                ("app".into(),json!({"url":"http://localhost","locale":"en","fallback_locale":"en","key":"01234567890123456789012345678901","cipher":"AES-256-CBC"})),
                ("session".into(),json!({"driver":"array","cookie":"note_session"})),
                ("auth".into(),json!({
                    "defaults":{"guard":"web"},
                    "guards":{"web":{"driver":"session","provider":"users"},"sanctum":{"driver":"sanctum"}},
                    "providers":{"users":{"driver":"eloquent","model":openrust::auth::model!(Owner,"AdminOwner",sanctum)}}
                })),
                ("sanctum".into(),json!({"guard":["web"]})),
            ].into())
        }).with_route_files(openrust::foundation::configuration::Routing::default().api(|router:&mut openrust::routing::Router|{
            openrust_admin::register::<Notes>(router)?;
            openrust_admin::register::<Articles>(router)
        })).with_providers(providers)
    }).unwrap()
}

fn call(path: &str, token: &str, post: bool, cookie: bool) -> http::Request<Body> {
    let mut req = http::Request::builder()
        .uri(format!("/service/admin/{path}"))
        .header("accept", "application/json")
        .header("authorization", format!("Bearer {token}"));
    if cookie {
        req = req.header("cookie", "note_session=mixed");
    }
    if post {
        req.method("POST")
            .header("content-type", "application/json")
            .body(Body::from(r#"{"title":"新增"}"#))
            .unwrap()
    } else {
        req.body(Body::empty()).unwrap()
    }
}

#[tokio::test]
async fn openapi_exports_stay_stable_across_boots_and_auth_modes() {
    async fn export(bearer_first: bool) -> (String, String) {
        let mut app = application_with_tokens();
        let session = &["admin:openapi"][..];
        let token = &["admin:openapi", "--bearer"][..];
        let (first, second) = if bearer_first {
            (token, session)
        } else {
            (session, token)
        };
        let a = app.artisan(first.iter().copied()).await;
        a.assert_successful();
        let b = app.artisan(second.iter().copied()).await;
        b.assert_successful();
        let pair = (a.output().to_owned(), b.output().to_owned());
        if bearer_first { (pair.1, pair.0) } else { pair }
    }

    let pair = export(false).await;
    let reversed = export(true).await;
    assert!(pair.0 == reversed.0, "会话契约随导出顺序或应用实例改变");
    assert!(pair.1 == reversed.1, "令牌契约随导出顺序或应用实例改变");
    for (raw, prefix) in [
        (pair.0, "/service/admin/v1"),
        (pair.1, "/service/admin/token/v1"),
    ] {
        let document: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(document["servers"][0]["url"], prefix);
        let notes = &document["paths"]["/notes"];
        assert_eq!(notes["get"]["x-ability"], "note.view_any");
        assert_eq!(notes["post"]["x-ability"], "note.create");
    }
}

#[tokio::test]
async fn bearer_resources_enforce_owner_and_ability_bounds() {
    let mut app = application_with_tokens();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app.app().make::<DatabaseManager>().await.unwrap();
    let connection = db.connection(None).unwrap();
    for statement in [
        "CREATE TABLE users(id INTEGER PRIMARY KEY,password TEXT)",
        "INSERT INTO users (id,password) VALUES (1,'fixture')",
        "CREATE TABLE notes(id INTEGER PRIMARY KEY,title TEXT,secret TEXT)",
        "INSERT INTO notes VALUES(1,'第一条','受保护')",
        "CREATE TABLE personal_access_tokens(id INTEGER PRIMARY KEY, tokenable_type TEXT NOT NULL,tokenable_id INTEGER NOT NULL,name TEXT NOT NULL,token TEXT UNIQUE,abilities TEXT,last_used_at TEXT,expires_at TEXT,created_at TEXT,updated_at TEXT)",
    ] {
        connection.statement(statement, &[]).await.unwrap();
    }
    let auth = app.app().make::<AuthManager>().await.unwrap();
    auth.register_sanctum_model::<Owner>("AdminOwner");
    auth.register_sanctum_model::<Owner<true>>("OtherOwner");
    let gate = app.app().make::<GateRegistry>().await.unwrap();
    for name in [
        "admin.access",
        "note.view_any",
        "note.view",
        "note.create",
        "note.fields.secret.read",
    ] {
        gate.define(name, |_, _| Box::pin(async { Ok(true.into()) }));
    }
    let sanctum = app.app().make::<Sanctum>().await.unwrap();
    let tokens = sanctum.personal_access_tokens(&db, "").unwrap();
    let mut issued = Vec::new();
    for (model, abilities) in [
        ("AdminOwner", vec!["admin.access", "note.view_any"]),
        ("AdminOwner", vec!["note.view_any"]),
        ("AdminOwner", vec!["*"]),
        ("OtherOwner", vec!["*"]),
    ] {
        issued.push(
            tokens
                .create_token(
                    model,
                    AuthIdentifier::from(1_u64),
                    "reader",
                    &abilities,
                    None,
                )
                .await
                .unwrap()
                .plain_text_token,
        );
    }
    let list = "token/v1/notes";
    let mut mixed = call(list, &issued[0], false, false);
    mixed
        .headers_mut()
        .append("authorization", "Bearer other".parse().unwrap());
    app.call(mixed).await.unwrap().assert_status(401);
    over_http(&app, &issued[0], 200).await;
    connection
        .statement("INSERT INTO admin_suspensions (user_id) VALUES (1)", &[])
        .await
        .unwrap();
    over_http(&app, &issued[0], 403).await;
    connection
        .statement("DELETE FROM admin_suspensions WHERE user_id=1", &[])
        .await
        .unwrap();
    app.call(call(list, "invalid", false, false))
        .await
        .unwrap()
        .assert_status(401);
    app.call(call(list, &issued[1], false, false))
        .await
        .unwrap()
        .assert_status(403);
    app.call(call(list, &issued[3], false, false))
        .await
        .unwrap()
        .assert_status(403);
    app.call(call(list, &issued[0], false, true))
        .await
        .unwrap()
        .assert_status(401);
    app.call(call("token/v1/articles", &issued[2], false, false))
        .await
        .unwrap()
        .assert_status(404);
    app.call(call("v1/notes", &issued[2], false, false))
        .await
        .unwrap()
        .assert_status(401);
    let response = app
        .call(call(list, &issued[0], false, false))
        .await
        .unwrap();
    response
        .assert_ok()
        .assert_json_path("data.0.title", "第一条");
    assert!(response.json()["data"][0].get("secret").is_none());
    app.call(call(list, &issued[0], true, false))
        .await
        .unwrap()
        .assert_status(403);
    app.call(call(list, &issued[2], false, false))
        .await
        .unwrap()
        .assert_json_path("data.0.secret", "受保护");
    app.call(call(list, &issued[2], true, false))
        .await
        .unwrap()
        .assert_status(201);
    gate.define("note.create", |_, _| Box::pin(async { Ok(false.into()) }));
    app.call(call(list, &issued[2], true, false))
        .await
        .unwrap()
        .assert_status(403);
    connection
        .statement(
            "UPDATE personal_access_tokens SET expires_at='2000-01-01 00:00:00' WHERE id=1",
            &[],
        )
        .await
        .unwrap();
    app.call(call(list, &issued[0], false, false))
        .await
        .unwrap()
        .assert_status(401);
    connection
        .statement("DELETE FROM personal_access_tokens", &[])
        .await
        .unwrap();
    app.call(call(list, &issued[2], false, false))
        .await
        .unwrap()
        .assert_status(401);
    over_http(&app, &issued[0], 401).await;
    let out = app.artisan(["admin:openapi", "--bearer"]).await;
    out.assert_successful();
    let spec: Value = serde_json::from_str(out.output()).unwrap();
    assert_eq!(spec["servers"][0]["url"], "/service/admin/token/v1");
    assert!(spec["paths"]["/notes"]["post"].is_object());
    assert!(spec["paths"].get("/articles").is_none());
    assert!(
        spec["paths"]
            .as_object()
            .unwrap()
            .keys()
            .all(|key| !key.starts_with("/dashboard/"))
    );
    assert!(!out.output().contains("X-CSRF-TOKEN"));
    assert!(spec["paths"].get("/settings").is_none());
    assert!(spec["paths"].get("/session").is_none());
    assert_eq!(spec["security"], json!([{"personalToken":[]}]));
    let session = app.artisan(["admin:openapi"]).await;
    session.assert_successful();
    let browser: Value = serde_json::from_str(session.output()).unwrap();
    assert_eq!(browser["servers"][0]["url"], "/service/admin/v1");
    assert!(browser["paths"]["/session"]["get"].is_object());
    assert_eq!(
        browser["paths"].get("/settings").is_some(),
        cfg!(feature = "settings")
    );
    assert!(
        browser["components"]["securitySchemes"]
            .get("personalToken")
            .is_none()
    );
    let headers = &browser["paths"]["/notes"]["post"]["parameters"];
    assert!(
        headers
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["in"] == "header" && p["name"] == "X-CSRF-TOKEN" && p["required"] == true)
    );
}

async fn over_http(app: &TestApp, token: &str, expected: u16) {
    use openrust::contracts::http::Kernel as _;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
        let kernel = kernel.clone();
        async move { kernel.handle_transport(request).await }
    });
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let request = format!(
        "GET /service/admin/token/v1/notes HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nAccept: application/json\r\nAuthorization: Bearer {token}\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        stream.read_to_string(&mut response),
    )
    .await
    .unwrap()
    .unwrap();
    server.abort();
    assert!(
        response.starts_with(&format!("HTTP/1.1 {expected} ")),
        "{response}"
    );
    assert!(!response.to_ascii_lowercase().contains("set-cookie:"));
    if expected == 200 {
        assert!(response.contains("\"title\""));
        assert!(!response.contains("\"secret\""));
    }
}
