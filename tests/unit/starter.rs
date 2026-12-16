//! 从应用 crate 消费骨架公开 API，避免把框架内部私有实现带进示例。
#[cfg(feature = "inertia")]
use crate::app::http::middleware::default_middleware;
use crate::{configure, create};
use openrust::{Application, testing::MakesHttpRequests};

#[tokio::test]
async fn starter_contract_boots_and_registers_routes() {
    let _: Application = create();
    let app = configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_DATABASE", ":memory:"),
            ("DB_CONNECTION", "sqlite"),
            ("CACHE_STORE", "array"),
            ("SESSION_DRIVER", "array"),
            ("BROADCAST_CONNECTION", "null"),
        ])
        .create();
    app.get("/up").await.assert_ok();
    app.get("/api").await.assert_ok();
    app.post("/broadcasting/auth")
        .json(serde_json::json!({"channel_name":"private-default-channel","socket_id":"1.2"}))
        .await
        .assert_status(403);
}

#[cfg(feature = "inertia")]
#[tokio::test]
async fn custom_inertia_middleware_overrides_the_default() {
    use openrust::{
        http::{HttpError, Request},
        inertia::{self, Props, props},
    };
    struct HandleInertiaRequests;
    impl inertia::Middleware for HandleInertiaRequests {
        async fn share(&self, _: &Request) -> Result<Props, HttpError> {
            Ok(props! { custom => true })
        }
    }

    let app = crate::testing::configure()
        .with_env("INERTIA_HOME", "true")
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(default_middleware);
            });
        })
        .create();
    let response = app.get("/").header("x-inertia", "true").await;
    response.assert_ok();
    let page: serde_json::Value = response.json();
    assert_eq!(page["props"]["custom"], true);
    assert!(page["props"].get("name").is_none());
}

#[tokio::test]
async fn one_shot_callbacks_accept_send_only_captures() {
    use std::{cell::Cell, sync::mpsc};
    let (tx, rx) = mpsc::channel();
    let mark = |name| {
        let output = Cell::new(Some(tx.clone()));
        move || output.take().unwrap().send(name).unwrap()
    };
    let auth = mark("auth");
    let routes = mark("routing");
    let middleware = mark("middleware");
    let host = crate::testing::configure()
        .with_auth(move |_, _| auth())
        .with_routing(move |_, _| routes())
        .with_middleware(move |_, _| middleware())
        .create();
    host.get("/up").await.assert_ok();
    host.get("/up").await.assert_ok();
    let mut called: Vec<_> = rx.try_iter().collect();
    called.sort_unstable();
    assert_eq!(called, ["auth", "middleware", "routing"]);
}
