#![cfg(feature = "inertia")]

use std::{net::SocketAddr, sync::Arc};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::http::Kernel as _,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{Html, HttpError, Response, StatusCode, TrustedProxyHeaders},
    inertia::{self, Middleware, RootPage, props},
    support::facades::Route,
};
use serde_json::{Value, json};
use tokio::{net::TcpListener, task::JoinHandle};

const ID: &str = "x-inertia-devtools-id";

struct Pages;

impl Middleware for Pages {
    fn root_view(&self, page: &RootPage<'_>) -> Result<Html, HttpError> {
        Ok(Html::raw(format!("{}{}", page.head(), page.body())))
    }
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

async fn serve(environment: &'static str, enabled: bool) -> (String, JoinHandle<()>) {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join(".env"),
        format!("APP_ENV={environment}\nINERTIA_DEVTOOLS_ENABLED={enabled}\n"),
    )
    .unwrap();
    let mut kernel = Kernel::new(
        Application::configure(root.path().into())
            .with_config(|_, env| {
                Ok([
                    (
                        "app".into(),
                        json!({
                            "env": env.get("APP_ENV"),
                            "name": "DevTools test",
                            "locale": "en",
                            "fallback_locale": "en",
                            "key": "a".repeat(32)
                        }),
                    ),
                    ("session".into(), json!({"driver": "array"})),
                    (
                        "inertia".into(),
                        json!({"devtools": env.get("INERTIA_DEVTOOLS_ENABLED") == Some("true")}),
                    ),
                ]
                .into())
            })
            .with_middleware(|middleware| {
                middleware.set_locale(&["en"]).unwrap();
                middleware
                    .trust_proxies(&["127.0.0.1"], TrustedProxyHeaders::FOR)
                    .unwrap();
            })
            .with_routing(Routing::default().web(|| {
                let pages = inertia::middleware(Pages);
                Route::get("/page", || {
                    inertia::render(
                        "DevTools/Page",
                        props! {
                            name => "visible",
                            account => json!({"api_token":"private","label":"visible"}),
                            deferred => inertia::defer(|| async { "resolved" }),
                        },
                    )
                })?
                .middleware(pages.clone())?
                .name("devtools.page")?;
                Route::get("/large", || {
                    inertia::render(
                        "DevTools/Large",
                        props! {
                            data => "x".repeat(70_000),
                        },
                    )
                })?
                .middleware(pages.clone())?;
                Route::get("/redirect", || {
                    Response::empty(StatusCode::FOUND)
                        .with_header("location", "/page?token=private#fragment")
                })?
                .middleware(pages)?;
                Ok(())
            }))
            .create()
            .unwrap(),
    );
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport
        .with_state(Arc::new(kernel))
        .into_make_service_with_connect_info::<SocketAddr>();
    let server = tokio::spawn(async move {
        let _root = root;
        axum::serve(listener, service).await.unwrap()
    });
    (format!("http://{address}"), server)
}

#[tokio::test]
async fn loopback_devtools_serves_discovered_entries_and_bounds_page_capture() {
    let (url, server) = serve("local", true).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let response = client
        .get(format!("{url}/page?token=private"))
        .header("cookie", "session=private")
        .header("authorization", "Bearer private")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let id = response.headers()[ID].to_str().unwrap().to_owned();
    assert_eq!(id.len(), 32);
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert!(response.text().await.unwrap().contains(&format!(
        r#"data-inertia-devtools-id type="application/json">"{id}"</script>"#
    )));
    let endpoint = format!("{url}/_inertia/devtools/entries/{id}");
    let entry = client.get(&endpoint).send().await.unwrap();
    assert_eq!(entry.status(), 200);
    assert_eq!(entry.headers()["cache-control"], "no-store");
    let entry: Value = entry.json().await.unwrap();
    assert_eq!(entry["__meta"]["url"], format!("{url}/page"));
    assert_eq!(entry["__meta"]["requestType"], "initial");
    assert_eq!(entry["route"]["name"], "devtools.page");
    assert_eq!(entry["propValues"]["name"], "visible");
    assert_eq!(
        entry["propValues"]["account"],
        json!({"api_token":"[REDACTED]", "label":"visible"})
    );
    assert_eq!(entry["http"]["responseBody"]["value"]["url"], "/page");
    assert!(!entry.to_string().contains("private"));

    let response = client
        .get(format!("{url}/page"))
        .header("x-inertia", "true")
        .header("x-inertia-partial-component", "DevTools/Page")
        .header("x-inertia-partial-data", "deferred")
        .header("x-inertia-devtools-parent", &id)
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.headers()["x-inertia-devtools-parent-out"],
        id.as_str()
    );
    let next = response.headers()[ID].to_str().unwrap();
    let partial: Value = client
        .get(format!("{url}/_inertia/devtools/entries/{next}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(partial["__meta"]["requestType"], "partial");
    assert_eq!(partial["__meta"]["batchId"], id);
    assert_eq!(
        partial["propValues"],
        json!({"errors": {}, "deferred": "resolved"})
    );

    for (path, reason) in [("large", "too-large"), ("redirect", "non-inertia-response")] {
        let response = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap()
            .get(format!("{url}/{path}"))
            .send()
            .await
            .unwrap();
        let next = response.headers()[ID].to_str().unwrap();
        let entry: Value = client
            .get(format!("{url}/_inertia/devtools/entries/{next}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(entry["http"]["responseBody"]["reason"], reason);
        if path == "redirect" {
            assert_eq!(entry["__meta"]["redirectLocation"], "/page");
        }
    }

    assert_eq!(client.post(&endpoint).send().await.unwrap().status(), 404);
    assert_eq!(
        client
            .get(&endpoint)
            .header("host", "example.test")
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        client
            .get(&endpoint)
            .header("x-forwarded-for", "192.0.2.10")
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    for headers in [
        [("host", "example.test")],
        [("x-forwarded-for", "192.0.2.10")],
    ] {
        let response = client
            .get(format!("{url}/page"))
            .header(headers[0].0, headers[0].1)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert!(!response.headers().contains_key(ID));
        assert!(
            !response
                .text()
                .await
                .unwrap()
                .contains("data-inertia-devtools-id")
        );
    }
    server.abort();
}

#[tokio::test]
async fn recording_requires_local_environment_and_explicit_opt_in() {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for (environment, enabled) in [("local", false), ("production", true)] {
        let (url, server) = serve(environment, enabled).await;
        let response = client.get(format!("{url}/page")).send().await.unwrap();
        assert_eq!(response.status(), 200);
        assert!(!response.headers().contains_key(ID));
        assert!(
            !response
                .text()
                .await
                .unwrap()
                .contains("data-inertia-devtools-id")
        );
        server.abort();
    }
}
