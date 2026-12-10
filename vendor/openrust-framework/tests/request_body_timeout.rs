use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};

use axum::body::Bytes;
use openrust::{
    config::{ConfigError, Environment},
    contracts::http::Kernel as _,
    foundation::{Application, http::Kernel},
    http::{Body, HttpError, Request, Response, StatusCode},
    routing::{Router, Routing},
};
use serde_json::{Value, json};

fn configuration(_: &Path, env: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    let seconds = if env.get_utf8("DISABLE_BODY_TIMEOUT")?.is_some() {
        0
    } else {
        1
    };
    Ok(BTreeMap::from([
        ("app".into(), json!({"locale": "en", "key": "a".repeat(32)})),
        ("session".into(), json!({"driver": "array"})),
        ("server".into(), json!({"body_timeout": seconds})),
    ]))
}

async fn raw(mut request: Request) -> Result<Bytes, HttpError> {
    request.body_bytes_with_limit(64).await
}

async fn multipart(mut request: Request) -> Result<Response, HttpError> {
    request.file("attachment").await?;
    Ok(Response::empty(StatusCode::NO_CONTENT))
}

async fn kernel(root: &Path, disable: bool) -> Arc<Kernel> {
    let mut builder = Application::configure(root.to_owned())
        .with_config(configuration)
        .with_routing(
            Routing::default()
                .api(|router: &mut Router| {
                    router.put("/raw", raw)?;
                    router.put("/upload", multipart)?;
                    router.post("/spoof", || "unexpected")?;
                    Ok(())
                })
                .web(|router: &mut Router| {
                    router.put("/checked", || "unexpected")?;
                    Ok(())
                }),
        );
    if disable {
        builder = builder.with_env("DISABLE_BODY_TIMEOUT", "1");
    }
    let mut kernel = Kernel::new(builder.create().unwrap());
    kernel.bootstrap().await.unwrap();
    Arc::new(kernel)
}

fn delayed_body() -> Body {
    Body::from_stream(futures_util::stream::once(async {
        tokio::time::sleep(Duration::from_millis(1200)).await;
        Ok::<_, std::io::Error>(Bytes::from_static(b"fixture"))
    }))
}

fn transport(method: &str, path: &str, content_type: &str, body: Body) -> http::Request<Body> {
    http::Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", content_type)
        .body(body)
        .unwrap()
}

#[tokio::test]
async fn kernel_propagates_body_timeouts_and_can_disable_the_deadline() {
    let root = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let kernel = kernel(root.path(), false).await;
    let no_deadline = self::kernel(other.path(), true).await;
    let form = "multipart/form-data; boundary=fixture";
    let (raw, upload, spoof, checked, disabled) = tokio::join!(
        Arc::clone(&kernel).handle_transport(transport(
            "PUT",
            "/api/raw",
            "text/plain",
            delayed_body()
        )),
        Arc::clone(&kernel).handle_transport(transport("PUT", "/api/upload", form, delayed_body())),
        Arc::clone(&kernel).handle_transport(transport("POST", "/api/spoof", form, delayed_body())),
        kernel.handle_transport(transport("PUT", "/checked", form, delayed_body())),
        no_deadline.handle_transport(transport("PUT", "/api/raw", "text/plain", delayed_body())),
    );
    for response in [raw, upload, spoof, checked] {
        assert_eq!(response.status(), StatusCode::REQUEST_TIMEOUT);
        assert!(!response.headers().contains_key("x-csrf-error"));
    }
    assert_eq!(disabled.status(), StatusCode::OK);
}
