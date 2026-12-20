//! 不经过宿主的真实模块发现、迁移、权限及导出验证。
use openrust::{
    database::DatabaseManager,
    http::Body,
    testing::{TestApp, TestResponse},
};
use serde_json::{Value, json};

async fn site() -> TestApp {
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_admin::package_providers();
        providers.extend(module_cms::package_providers());
        builder
            .with_config(|root, _| {
                let db = root.join("cms.sqlite");
                std::fs::write(&db, []).expect("创建隔离栏目数据库");
                let app = json!({
                    "url": "http://localhost", "locale": "en", "fallback_locale": "en",
                    "key": "01234567890123456789012345678901", "cipher": "AES-256-CBC"
                });
                let database = json!({
                    "default": "test",
                    "connections": {"test": {"driver": "sqlite", "database": db, "max_connections": 1}}
                });
                let cache = json!({
                    "default": "file",
                    "stores": {"file": {
                        "driver": "file", "path": root.join("cache"), "lock_path": root.join("locks")
                    }}
                });
                let auth = json!({
                    "defaults": {"guard": "web"},
                    "guards": {"web": {"driver": "session", "provider": "users"}},
                    "providers": {"users": {"driver": "database", "table": "users"}}
                });
                let session = json!({"driver": "array", "cookie": "cms_session"});
                Ok([
                    ("app".into(), app),
                    ("database".into(), database),
                    ("cache".into(), cache),
                    ("session".into(), session),
                    ("auth".into(), auth),
                    ("hashing".into(),json!({"driver":"bcrypt","bcrypt":{"rounds":4}})),
                ]
                .into())
            })
            .with_providers(providers)
    })
    .unwrap();
    for _ in 0..2 {
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
    }
    app
}

#[tokio::test]
async fn resources_are_installed_once_and_private() {
    let mut app = Box::pin(site()).await;
    let result = app.artisan(["admin:openapi"]).await;
    result.assert_successful();
    let doc: Value = serde_json::from_str(result.output()).unwrap();
    let paths = doc["paths"].as_object().unwrap();
    assert_eq!(
        paths["/cms-sections"]["get"]["x-ability"],
        "cms.section.view_any"
    );
    assert!(paths["/cms-sections/reorder"]["post"].is_object());
    assert!(
        !paths
            .keys()
            .any(|p| p.starts_with("/blog-") || p.starts_with("/forum-"))
    );
    assert_eq!(
        paths["/cms-models"]["post"]["x-ability"],
        "cms.model.create"
    );
    assert!(paths["/cms-models/{record}"]["patch"].is_object());
    assert!(paths["/cms-models/{record}"].get("delete").is_none());
    for resource in ["cms-sections", "cms-models"] {
        let request = http::Request::get(format!("/api/admin/v1/{resource}"))
            .header("accept", "application/json")
            .body(Body::empty())
            .unwrap();
        app.call(request).await.unwrap().assert_status(401);
    }
}

fn cookie(response: &TestResponse) -> String {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| v.split(';').next())
        .find(|v| v.starts_with("cms_session="))
        .unwrap()
        .to_owned()
}
struct Client {
    cookie: String,
    token: String,
}
impl Client {
    fn request(&self, method: &str, path: &str, data: serde_json::Value) -> http::Request<Body> {
        http::Request::builder()
            .method(method)
            .uri(format!("/api/admin/v1/{path}"))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("cookie", &self.cookie)
            .header("x-csrf-token", &self.token)
            .body(Body::from(data.to_string()))
            .unwrap()
    }
    fn from(response: &TestResponse) -> Self {
        response.assert_ok();
        Self {
            cookie: cookie(response),
            token: response.json()["data"]["csrf_token"]
                .as_str()
                .unwrap()
                .to_owned(),
        }
    }
    async fn login(app: &mut TestApp, email: &str) -> Self {
        let guest = Self::from(&app.get("/api/admin/v1/session").await.unwrap());
        Self::from(
            &app.call(guest.request(
                "POST",
                "login",
                json!({"email":email,"password":"admin-session-fixture"}),
            ))
            .await
            .unwrap(),
        )
    }
}

#[tokio::test]
async fn model_edits_preserve_saved_field_identity_and_rollback_invalid_changes() {
    let mut app = Box::pin(site()).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("CREATE TABLE users(id INTEGER PRIMARY KEY,name TEXT,email TEXT,password TEXT,remember_token TEXT)",&[]).await.unwrap();
    db.statement("INSERT INTO users(id,name,email,password) VALUES (1,'Editor','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')",&[]).await.unwrap();
    app.artisan(["admin:user", "1"]).await.assert_successful();
    let session = Client::login(&mut app, "admin@example.test").await;
    let news = json!({"handle":"news","title":"News","attributes":[
        {"handle":"title","label":"Title","kind":"text"},
        {"handle":"weight","label":"Order","kind":"integer"}
    ]});
    let created = app
        .call(session.request("POST", "cms-models", news.clone()))
        .await
        .unwrap();
    created.assert_status(201);
    let id = created.json()["data"]["id"].as_i64().unwrap();
    let path = format!("cms-models/{id}");
    app.call(session.request("POST", "cms-models", news))
        .await
        .unwrap()
        .assert_status(422);
    let get = || session.request("GET", &path, json!({}));
    let initial = app.call(get()).await.unwrap().json()["data"].clone();
    let title = &initial["attributes"][0];
    let weight = &initial["attributes"][1];
    let patch = |fields: Value| {
        session.request(
            "PATCH",
            &path,
            json!({"title":"Updated","attributes":fields,"versions":{id.to_string():1}}),
        )
    };
    let mut changed = title.clone();
    changed["kind"] = json!("integer");
    for invalid in [
        json!([weight]),
        json!([changed, weight]),
        json!([title,weight,{"handle":"title","label":"Duplicate","kind":"text"}]),
        json!([title,weight,{"handle":"id","label":"Reserved","kind":"text"}]),
        json!([title,weight,{"handle":"price","label":"Price","kind":"script"}]),
    ] {
        app.call(patch(invalid)).await.unwrap().assert_status(422);
        assert_eq!(app.call(get()).await.unwrap().json()["data"], initial);
    }
    let ordered = json!([weight,title,{"handle":"starts","label":"Starts","kind":"datetime"}]);
    app.call(patch(ordered.clone())).await.unwrap().assert_ok();
    app.call(patch(ordered)).await.unwrap().assert_status(409);
    let updated = app.call(get()).await.unwrap().json()["data"].clone();
    assert_eq!(updated["revision"], 2);
    assert_eq!(updated["attributes"][0], *weight);
    assert_eq!(updated["attributes"][1], *title);
    assert_eq!(updated["attributes"][2]["kind"], "datetime");
}
