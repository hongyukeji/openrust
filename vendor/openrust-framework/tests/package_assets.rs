use std::{fs, path::Path, sync::Arc, time::Duration};

use openrust::{
    contracts::http::Kernel as _,
    embed::Embedded,
    foundation::{Application, configuration::Routing, http::Kernel},
    prelude::*,
    url::vendor_asset,
};
use serde_json::{Value, json};
use tokio::{net::TcpListener, task::JoinHandle};

const BASE: Embedded = openrust::embed!("tests/fixtures/package_assets/base");
const REPLACEMENT: Embedded = openrust::embed!("tests/fixtures/package_assets/replacement");
const CSS: &str = "body { color: navy; }\n";
const UPDATED_CSS: &str = "body { color: teal; }\n";

async fn start(root: &Path, routing: Routing) -> (reqwest::Client, String, JoinHandle<()>) {
    let app = Application::configure(root.to_path_buf())
        .with_config(|root, _| {
            Ok([(
                "app".into(),
                json!({
                    "env": "testing", "locale": "en", "url": "http://localhost",
                    "debug": root.join("debug.flag").is_file()
                }),
            )]
            .into())
        })
        .with_routing(routing)
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
        .unwrap();
    (client, format!("http://{address}"), server)
}

#[tokio::test]
async fn embedded_package_assets_follow_the_live_router_and_template_contract() {
    assert_eq!(BASE.get("css/site.css"), Some(CSS.as_bytes()));
    assert!(BASE.get(".hidden").is_none());
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("public/vendor/override/css")).unwrap();
    fs::write(
        root.path().join("public/vendor/override/css/site.css"),
        "local override",
    )
    .unwrap();
    fs::create_dir_all(root.path().join("resources/views")).unwrap();
    fs::write(
        root.path().join("resources/views/asset-page.blade.html"),
        r#"<link rel="stylesheet" href="{{ vendor_asset('theme', 'css/site.css') }}">"#,
    )
    .unwrap();
    let routing = Routing::default()
        .assets("theme", BASE)
        .assets("explicit", BASE)
        .assets("override", BASE)
        .assets("replacement", BASE)
        .assets("replacement", REPLACEMENT)
        .routes(|router: &mut Router| {
            router.get("/asset-links", || {
                Json(json!({
                    "site": vendor_asset("theme", "/css/site.css"),
                    "unknown": vendor_asset("unknown", "app.css")
                }))
            })?;
            router.get("/asset-page", || view("asset-page", ()))?;
            router.get("/vendor/explicit/css/site.css", || "application route")?;
            router.get("/vendor/theme/fallback.txt", || "application fallback")?;
            router
                .fallback(|| async { openrust::abort(404) })?
                .serve_public_files_first();
            Ok(())
        });
    let (client, base, server) = start(root.path(), routing).await;

    let links = client
        .get(format!("{base}/asset-links"))
        .send()
        .await
        .unwrap();
    assert_eq!(links.status(), StatusCode::OK);
    let links: Value = links.json().await.unwrap();
    let asset_url = links["site"].as_str().unwrap();
    let (path, version) = asset_url.split_once("?id=").unwrap();
    assert_eq!(path, format!("{base}/vendor/theme/css/site.css"));
    assert_eq!(version, "b697f4074f38744e");
    assert_eq!(links["unknown"], format!("{base}/vendor/unknown/app.css"));
    let page = client
        .get(format!("{base}/asset-page"))
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert!(page.text().await.unwrap().contains(asset_url));

    let response = client.get(path).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "text/css");
    assert_eq!(response.headers()["cache-control"], "no-cache");
    let etag = response.headers()["etag"].to_str().unwrap().to_owned();
    assert_eq!(etag, format!("\"{version}\""));
    assert_eq!(response.text().await.unwrap(), CSS);

    let response = client.get(asset_url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()["cache-control"],
        "public, max-age=31536000, immutable"
    );
    assert_eq!(response.text().await.unwrap(), CSS);
    let response = client.get(format!("{path}?id=stale")).send().await.unwrap();
    assert_eq!(response.headers()["cache-control"], "no-cache");

    let response = client.head(asset_url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-length"], CSS.len().to_string());
    assert!(response.bytes().await.unwrap().is_empty());
    let response = client
        .get(asset_url)
        .header("if-none-match", format!("\"previous\", W/{etag}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(response.headers()["etag"], etag);
    assert!(response.bytes().await.unwrap().is_empty());

    for (path, expected) in [
        ("/vendor/theme/fallback.txt", "application fallback"),
        ("/vendor/explicit/css/site.css", "application route"),
        ("/vendor/override/css/site.css", "local override"),
        ("/vendor/replacement/css/site.css", UPDATED_CSS),
    ] {
        let response = client.get(format!("{base}{path}")).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.text().await.unwrap(), expected);
    }
    for path in [
        "/vendor/theme/.hidden",
        "/vendor/replacement/legacy.txt",
        "/vendor/replacement/css/site.css/",
    ] {
        let response = client.get(format!("{base}{path}")).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
    let response = client
        .post(format!("{base}/vendor/replacement/css/site.css"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn debug_package_assets_observe_edits_and_fall_back_when_the_directory_is_gone() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("debug.flag"), "").unwrap();
    let directory = root.path().join("package");
    fs::create_dir(&directory).unwrap();
    let source = directory.join("site.css");
    fs::write(&source, CSS).unwrap();
    let source_path = Box::leak(directory.to_str().unwrap().to_owned().into_boxed_str());
    let files = Embedded::__new(source_path, &[("site.css", b"embedded version")]);
    let (client, base, server) =
        start(root.path(), Routing::default().assets("theme", files)).await;
    let address = format!("{base}/vendor/theme/site.css");
    let original = client.get(&address).send().await.unwrap();
    assert_eq!(original.status(), StatusCode::OK);
    let original_tag = original.headers()["etag"].clone();
    assert_eq!(original.text().await.unwrap(), CSS);

    fs::write(&source, UPDATED_CSS).unwrap();
    let edited = client.get(&address).send().await.unwrap();
    assert_eq!(edited.status(), StatusCode::OK);
    assert_ne!(edited.headers()["etag"], original_tag);
    assert_eq!(edited.text().await.unwrap(), UPDATED_CSS);

    fs::remove_file(source).unwrap();
    let missing = client.get(&address).send().await.unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    fs::remove_dir(directory).unwrap();
    let embedded = client.get(&address).send().await.unwrap();
    assert_eq!(embedded.status(), StatusCode::OK);
    assert_eq!(embedded.text().await.unwrap(), "embedded version");
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}
