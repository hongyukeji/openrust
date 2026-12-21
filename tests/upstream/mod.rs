//! Laravel Rust v0.3.0，骨架 fbfe53349。app、routes、welcome 仅替换包名与模块路径。
//! 许可见同目录 LICENSE.md。示例中保留上游频道和中间件名。
// 链接真实应用库，复用其默认装配；消费者在独立 crate 内声明迁移。
extern crate app as application;
#[path = "../support/config_app.rs"]
mod app;
#[path = "../../app/http/middleware/mod.rs"]
mod http_middleware;
#[path = "app.rs"]
mod starter;
mod welcome;
mod routes {
    pub mod api;
    pub mod channels;
    pub mod web;
}
mod middleware {
    pub use crate::http_middleware::default_middleware as example_middleware;
    pub use openrust::inertia::HandleInertiaRequests;
}

#[tokio::test]
async fn upstream_application_and_routes() {
    use openrust::testing::MakesHttpRequests;
    let _: openrust::Application = starter::create();
    // HTML 错误页面使用应用 Vite 根视图，独立清单避免依赖开发机已运行的前端。
    let public = std::env::temp_dir().join(openrust::support::Str::random(24));
    std::fs::create_dir_all(public.join("build")).unwrap();
    std::fs::write(
        public.join("build/manifest.json"),
        r#"{"resources/js/app.tsx":{"file":"assets/app.js","isEntry":true}}"#,
    )
    .unwrap();
    let host = starter::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_PUBLIC_PATH", public.to_str().unwrap()),
            ("DB_CONNECTION", "sqlite"),
            ("DB_DATABASE", ":memory:"),
            ("CACHE_STORE", "array"),
            ("SESSION_DRIVER", "array"),
            ("BROADCAST_CONNECTION", "null"),
            ("INERTIA_HOME", "true"),
        ])
        .create();
    host.get("/up").await.assert_ok();
    let version_hash = host
        .scope(async {
            openrust::support::facades::Vite::manifest_hash(None)
                .unwrap()
                .unwrap()
        })
        .await;
    host.get("/")
        .header("x-inertia", "true")
        .await
        .assert_status(409);
    let page = host
        .get("/")
        .header("x-inertia", "true")
        .header("x-inertia-version", version_hash.as_str())
        .await;
    page.assert_ok();
    let json: serde_json::Value = page.json();
    assert_eq!(json["component"], "Welcome");
    assert_eq!(json["props"]["laravelVersion"], openrust::VERSION);
    assert!(json["props"]["name"].is_string());
    let version = host.get("/api/version").await;
    version.assert_ok();
    let json: serde_json::Value = version.json();
    assert_eq!(json["laravel"], openrust::VERSION);
    host.get("/missing").await.assert_status(404);
    host.get("/missing")
        .header("x-inertia", "true")
        .header("x-inertia-version", version_hash.as_str())
        .await
        .assert_status(404);
    std::fs::remove_dir_all(public).unwrap();
    host.post("/broadcasting/auth")
        .json(serde_json::json!({"channel_name":"private-example-channel","socket_id":"1.2"}))
        .await
        .assert_status(403);
}
