//! 不经过宿主的真实模块发现、迁移、权限及导出验证。
use openrust::{http::Body, testing::TestApp};
use serde_json::{Value, json};

#[tokio::test]
async fn sections_are_installed_once_and_private() {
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
    let request = http::Request::get("/api/admin/v1/cms-sections")
        .header("accept", "application/json")
        .body(Body::empty())
        .unwrap();
    app.call(request).await.unwrap().assert_status(401);
}
