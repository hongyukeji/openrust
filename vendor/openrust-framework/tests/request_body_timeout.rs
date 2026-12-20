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
use tokio::io::{AsyncReadExt, AsyncWriteExt};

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
                    router.put("/progress", |mut request: Request| async move {
                        request
                            .body_bytes()
                            .await
                            .map(|bytes| bytes.len().to_string())
                    });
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

#[tokio::test]
async fn real_http_accumulates_body_wait_and_refreshes_after_upload_progress() {
    async fn send(address: std::net::SocketAddr, path: &str, chunks: &[&[u8]]) -> String {
        let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
        let length: usize = chunks.iter().map(|chunk| chunk.len()).sum();
        socket
            .write_all(
                format!(
                    "PUT {path} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nContent-Type: application/octet-stream\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        // 超时响应可能在最后一块写入前关闭连接，避免对端已关闭后继续写入触发 TCP RST。
        let (mut reader, mut writer) = socket.split();
        let upload = async {
            for (index, chunk) in chunks.iter().enumerate() {
                if index != 0 {
                    tokio::time::sleep(Duration::from_millis(600)).await;
                }
                if writer.write_all(chunk).await.is_err() {
                    break;
                }
            }
            std::future::pending::<()>().await;
        };
        let mut response = String::new();
        tokio::select! {
            () = upload => unreachable!(),
            read = tokio::time::timeout(Duration::from_secs(4), reader.read_to_string(&mut response)) => {read.unwrap().unwrap();}
        }
        response
    }

    for disabled in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let kernel = kernel(root.path(), disabled).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
            Arc::clone(&kernel).handle_transport(request)
        });
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let progress = [b'a'; 16 * 1024];
        let upload_chunks: [&[u8]; 3] = [b"a", &progress, b"c"];
        let (small, upload) = tokio::join!(
            send(address, "/api/raw", &[b"a", b"b", b"c"]),
            send(address, "/api/progress", &upload_chunks),
        );
        let expected = if disabled { "200" } else { "408" };
        assert!(
            small.starts_with(&format!("HTTP/1.1 {expected}")),
            "{small:?}"
        );
        assert!(upload.starts_with("HTTP/1.1 200"), "{upload:?}");
        server.abort();
    }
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
