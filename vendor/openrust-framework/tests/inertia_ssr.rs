#![cfg(feature = "inertia")]

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use openrust::{
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    head::{self, Head},
    inertia::{self, Middleware, Page, props},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::{Value, json};

struct Pages;

impl Middleware for Pages {}

async fn page() -> Page {
    head::merge(
        Head::new()
            .title_template("%s")
            .title("Application Head")
            .description("Application metadata"),
    );
    inertia::render("Pages/First", props! { name => "Ada" })
}

fn fixture(ssr: bool, hot: &str) -> TestApp {
    let fixture = TestApp::create(move |builder| {
        builder
            .with_config(|_, _| Ok([
                ("app".into(), json!({"name":"Demo","debug":true,"locale":"en","fallback_locale":"en","key":"a".repeat(32)})),
                ("session".into(), json!({"driver":"array"})),
            ].into()))
            .registered(move |app| {
                app.config()?.set("inertia.ssr", json!(ssr))?;
                Ok(())
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                let middleware = inertia::middleware(Pages);
                router.get("/pages", page).middleware(middleware.clone());
                router.get("/client", || async { page().await.without_ssr() }).middleware(middleware);
                Ok(())
            }))
    }).unwrap();
    let base = fixture.app().base_path();
    std::fs::create_dir_all(base.join("resources/views")).unwrap();
    std::fs::write(
        base.join("resources/views/app.blade.html"),
        "<html><head>{!! $inertia_head !!}</head><body>{!! $inertia !!}</body></html>",
    )
    .unwrap();
    std::fs::create_dir_all(base.join("public")).unwrap();
    std::fs::write(base.join("public/hot"), hot).unwrap();
    fixture
}

#[tokio::test]
async fn vite_ssr_uses_actual_gateway_and_falls_back_for_disabled_or_failed_rendering() {
    use axum::{
        extract::{Request, State},
        http::StatusCode,
        response::IntoResponse,
        routing::post,
    };
    struct RendererState {
        calls: AtomicUsize,
        available: AtomicBool,
    }

    let state = Arc::new(RendererState {
        calls: AtomicUsize::new(0),
        available: AtomicBool::new(true),
    });
    let renderer = axum::Router::new()
        .route("/__inertia_ssr", post(|State(state): State<Arc<RendererState>>, request: Request| async move {
            let body = axum::body::to_bytes(request.into_body(), 65536).await.unwrap();
            let page: Value = serde_json::from_slice(&body).unwrap();
            state.calls.fetch_add(1, Ordering::SeqCst);
            assert_eq!(page["component"], "Pages/First");
            assert_eq!(page["props"]["name"], "Ada");
            if !state.available.load(Ordering::SeqCst) {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            let serialized = serde_json::to_string(&page).unwrap().replace('<', "\\u003c");
            ([("content-type", "application/json")], json!({
                "head":[
                    "<title>SSR title</title>",
                    "<meta data-inertia=\"description\" name=\"description\" content=\"SSR duplicate\">",
                    "<link rel=\"preload\" href=\"/renderer.css\">",
                ],
                "body": format!(r#"<script data-page="app" type="application/json">{serialized}</script><div id="app">SSR rendered Ada</div>"#),
            }).to_string()).into_response()
        }))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let hot = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, renderer).await.unwrap() });

    let app = fixture(true, &hot);
    let response = MakesHttpRequests::get(app.app(), "/pages").await;
    response
        .assert_ok()
        .assert_head()
        .title("Application Head")
        .meta("description", "Application metadata");
    response
        .assert_see_html("SSR rendered Ada")
        .assert_see_html("/renderer.css");
    assert!(!response.text().contains("SSR duplicate"));
    response.assert_inertia().component("Pages/First");
    assert_eq!(state.calls.load(Ordering::SeqCst), 1);

    MakesHttpRequests::get(app.app(), "/client")
        .await
        .assert_ok()
        .assert_inertia();
    MakesHttpRequests::get(app.app(), "/pages")
        .header("x-inertia", "true")
        .await
        .assert_ok()
        .assert_inertia();
    assert_eq!(state.calls.load(Ordering::SeqCst), 1);

    let disabled = fixture(false, &hot);
    let response = MakesHttpRequests::get(disabled.app(), "/pages").await;
    response.assert_ok().assert_inertia();
    assert!(!response.text().contains("SSR rendered Ada"));
    assert_eq!(state.calls.load(Ordering::SeqCst), 1);

    state.available.store(false, Ordering::SeqCst);
    let response = MakesHttpRequests::get(app.app(), "/pages").await;
    response.assert_ok().assert_inertia();
    assert!(!response.text().contains("SSR rendered Ada"));
    assert_eq!(state.calls.load(Ordering::SeqCst), 2);

    task.abort();
    let _ = task.await;
    MakesHttpRequests::get(app.app(), "/pages")
        .await
        .assert_ok()
        .assert_inertia();
}
