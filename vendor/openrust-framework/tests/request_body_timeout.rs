use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use axum::body::Bytes;
use openrust::{
    config::{ConfigError, Environment},
    contracts::http::Kernel as _,
    foundation::configuration::Routing,
    foundation::{Application, http::Kernel},
    http::{Body, HttpError, Request, Response, StatusCode},
    routing::Router,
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
    let mut builder = Application::configure_at(root.to_owned())
        .with_config(configuration)
        .with_route_files(
            Routing::default()
                .api(|router: &mut Router| {
                    router.put("/raw", raw);
                    router.put("/upload", multipart);
                    router.post("/spoof", || "unexpected");
                    router.patch("/spoof", buffered_upload);
                    router.post("/multipart", buffered_upload);
                    Ok(())
                })
                .web(|router: &mut Router| {
                    router.put("/checked", || "unexpected");
                    Ok(())
                }),
        );
    if disable {
        builder = builder.with_env("DISABLE_BODY_TIMEOUT", "1");
    }
    let mut kernel = Kernel::new(builder.create());
    kernel.bootstrap().await.unwrap();
    Arc::new(kernel)
}

async fn buffered_upload(mut request: Request) -> Result<Bytes, HttpError> {
    let upload = request.file("attachment").await?.unwrap();
    assert_eq!(upload.get().as_ref(), b"uploaded bytes");
    request.body_bytes().await
}

#[derive(Default)]
struct LiveChunks {
    count: AtomicUsize,
    peak: AtomicUsize,
}

struct ReceiveChunk {
    data: Vec<u8>,
    live: Arc<LiveChunks>,
}

impl AsRef<[u8]> for ReceiveChunk {
    fn as_ref(&self) -> &[u8] {
        &self.data
    }
}

impl Drop for ReceiveChunk {
    fn drop(&mut self) {
        self.live.count.fetch_sub(1, Ordering::Relaxed);
    }
}

fn tracked_body(data: Vec<u8>) -> (Body, Arc<LiveChunks>) {
    let live = Arc::new(LiveChunks::default());
    let tracker = live.clone();
    let chunks = data.into_iter().map(move |byte| {
        let count = tracker.count.fetch_add(1, Ordering::Relaxed) + 1;
        tracker.peak.fetch_max(count, Ordering::Relaxed);
        let mut data = vec![0; 8 * 1024];
        data[0] = byte;
        Ok::<_, std::convert::Infallible>(
            Bytes::from_owner(ReceiveChunk {
                data,
                live: tracker.clone(),
            })
            .slice(..1),
        )
    });
    (Body::from_stream(futures_util::stream::iter(chunks)), live)
}

#[tokio::test]
async fn buffered_request_body_releases_transport_allocations() {
    let (body, live) = tracked_body(vec![b'a']);
    let mut request = Request::from_http(transport("PUT", "/", "text/plain", body));
    let bytes = request.body_bytes().await.unwrap();
    assert_eq!(bytes.as_ref(), b"a");
    assert_eq!(live.count.load(Ordering::Relaxed), 0);
    assert_eq!(request.body_bytes().await.unwrap(), bytes);

    let root = tempfile::tempdir().unwrap();
    let kernel = kernel(root.path(), true).await;
    let form = "multipart/form-data; boundary=fixture";
    let make_upload = |text_len: usize| {
        format!(
            "--fixture\r\nContent-Disposition: form-data; name=\"note\"\r\n\r\n{}\r\n\
            --fixture\r\nContent-Disposition: form-data; name=\"_method\"\r\n\r\nPATCH\r\n\
            --fixture\r\nContent-Disposition: form-data; name=\"attachment\"; filename=\"sample.txt\"\r\n\r\n\
            uploaded bytes\r\n--fixture--\r\n",
            "n".repeat(text_len),
        )
    };
    let expected = make_upload(4096);
    let (body, live) = tracked_body(expected.as_bytes().to_vec());
    let response = Arc::clone(&kernel)
        .handle_transport(transport("POST", "/api/spoof", form, body))
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), expected.len())
        .await
        .unwrap();
    assert_eq!(body.as_ref(), expected.as_bytes());
    assert_eq!(live.count.load(Ordering::Relaxed), 0);
    let peak = live.peak.load(Ordering::Relaxed);
    assert!(peak < 128, "{peak} transport buffers were held");

    // 预读上限落在单一帧中间时，正文和文件的尾部仍应完整。
    let expected = make_upload(64 * 1024 + 32);
    let response = kernel
        .handle_transport(transport(
            "POST",
            "/api/multipart",
            form,
            Body::from(expected.clone()),
        ))
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), expected.len())
        .await
        .unwrap();
    assert_eq!(body.as_ref(), expected.as_bytes());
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
