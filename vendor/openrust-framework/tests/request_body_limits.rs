use futures_util::stream;
use openrust::http::{Body, HttpError, Request};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
fn request(body: Body, length: Option<&str>) -> Request {
    let mut builder = http::Request::builder();
    if let Some(value) = length {
        builder = builder.header("content-length", value);
    }
    let (parts, body) = builder.body(body).unwrap().into_parts();
    Request::from_parts(parts, body)
}
#[tokio::test]
async fn bounded_body_reader_preserves_original_bytes_and_checks_cached_body() {
    let mut request = request(Body::from(b" raw\0\xff ".to_vec()), None);
    let original = request.body_bytes().await.unwrap();
    assert_eq!(&original[..], b" raw\0\xff ");
    assert!(matches!(
        request.body_bytes_with_limit(2).await,
        Err(HttpError::PayloadTooLarge)
    ));
    assert_eq!(
        request.body_bytes_with_limit(original.len()).await.unwrap(),
        original
    );
    assert_eq!(request.body_bytes().await.unwrap(), original);
}
#[tokio::test]
async fn declared_body_budget_rejects_without_polling_the_stream() {
    let reads = Arc::new(AtomicUsize::new(0));
    let count = reads.clone();
    let mut request = request(
        Body::from_stream(
            stream::iter([Ok::<_, std::io::Error>(b"not-read".to_vec())]).inspect(move |_| {
                count.fetch_add(1, Ordering::SeqCst);
            }),
        ),
        Some("8"),
    );
    assert!(matches!(
        request.body_bytes_with_limit(7).await,
        Err(HttpError::PayloadTooLarge)
    ));
    assert_eq!(reads.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn chunked_budget_stops_at_first_excess_and_cannot_be_retried() {
    let reads = Arc::new(AtomicUsize::new(0));
    let count = reads.clone();
    let chunks =
        stream::iter((0..100).map(|_| Ok::<_, std::io::Error>(vec![b'x'; 4]))).inspect(move |_| {
            count.fetch_add(1, Ordering::SeqCst);
        });
    let mut request = request(Body::from_stream(chunks), None);
    assert!(matches!(
        request.body_bytes_with_limit(8).await,
        Err(HttpError::PayloadTooLarge)
    ));
    assert_eq!(reads.load(Ordering::SeqCst), 3);
    assert!(matches!(
        request.body_bytes().await,
        Err(HttpError::PayloadTooLarge)
    ));
    assert_eq!(reads.load(Ordering::SeqCst), 3);
}
#[tokio::test]
async fn requested_budget_never_increases_the_existing_global_limit() {
    let mut request = request(Body::empty(), Some("2097153"));
    assert!(matches!(
        request.body_bytes_with_limit(usize::MAX).await,
        Err(HttpError::PayloadTooLarge)
    ));
}
#[tokio::test]
async fn zero_budget_accepts_only_an_empty_body() {
    assert!(
        request(Body::empty(), None)
            .body_bytes_with_limit(0)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        request(Body::from("x"), None)
            .body_bytes_with_limit(0)
            .await,
        Err(HttpError::PayloadTooLarge)
    ));
}

#[tokio::test]
async fn wrapped_transport_body_errors_keep_their_status_and_remain_cached() {
    let limited = Body::new(http_body_util::Limited::new(Body::from("payload"), 4));
    let mut limited = request(Body::new(limited), None);
    assert!(matches!(
        limited.body_bytes_with_limit(8).await,
        Err(HttpError::PayloadTooLarge)
    ));
    assert!(matches!(
        limited.body_bytes().await,
        Err(HttpError::PayloadTooLarge)
    ));

    let malformed = Body::from_stream(stream::once(async {
        Err::<Vec<u8>, _>(std::io::Error::other("incomplete stream"))
    }));
    let mut malformed = request(malformed, None);
    assert!(matches!(
        malformed.body_bytes().await,
        Err(HttpError::InvalidRequest)
    ));
}

#[tokio::test]
async fn streaming_routes_render_upstream_body_limit_as_payload_too_large() {
    use openrust::{
        foundation::configuration::Routing, http::StatusCode, routing::Router, testing::TestApp,
    };

    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router
                .post("/stream", |mut request: Request| async move {
                    let chunks = request.take_streaming_body()?;
                    futures_util::TryStreamExt::try_collect::<Vec<_>>(chunks).await?;
                    Ok::<_, HttpError>(StatusCode::NO_CONTENT)
                })
                .streaming_body(8);
            Ok(())
        }))
    })
    .unwrap();

    let limited = Body::new(http_body_util::Limited::new(Body::from("payload"), 4));
    app.call(http::Request::post("/api/stream").body(limited).unwrap())
        .await
        .unwrap()
        .assert_status(StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn multipart_checks_text_before_waiting_for_the_rest_of_the_stream() {
    use openrust::{
        foundation::configuration::Routing, http::StatusCode, routing::Router, testing::TestApp,
    };

    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router
                .put("/upload", |mut request: Request| async move {
                    request.input("label").await.map(openrust::http::Json)
                })
                .middleware(openrust::http::middleware::LimitBody::bytes(4));
            Ok(())
        }))
    })
    .unwrap();

    let mut first = b"--test\r\nContent-Disposition: form-data; name=\"label\"\r\n\r\n".to_vec();
    first.extend(std::iter::repeat_n(b'x', 1024));
    let body = Body::from_stream(
        stream::iter([Ok::<_, std::io::Error>(first)]).chain(stream::once(std::future::pending())),
    );
    let response = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        app.call(
            http::Request::put("/api/upload")
                .header("content-type", "multipart/form-data; boundary=test")
                .body(body)
                .unwrap(),
        ),
    )
    .await
    .expect("字段超限应在流结束前返回")
    .unwrap();
    response.assert_status(StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn multipart_keeps_the_entire_original_body_after_parsing() {
    const FORM: &[u8] =
        b"--test\r\nContent-Disposition: form-data; name=\"label\"\r\n\r\nvalue\r\n--test--\r\n";
    const EPILOGUE: &[u8] = b"extra text";
    let chunks = stream::iter([Ok::<_, std::io::Error>(FORM), Ok(EPILOGUE)]);
    let native = http::Request::post("/")
        .header("content-type", "multipart/form-data; boundary=test")
        .body(Body::from_stream(chunks))
        .unwrap();
    let mut request = Request::from_http(native);
    request.load_input().await.unwrap();
    assert_eq!(
        request.input("label").await.unwrap(),
        Some(serde_json::json!("value"))
    );
    let expected = [FORM, EPILOGUE].concat();
    assert_eq!(request.body_bytes().await.unwrap().as_ref(), expected);
    assert!(matches!(
        request.body_bytes_with_limit(expected.len() - 1).await,
        Err(HttpError::PayloadTooLarge)
    ));
}

#[tokio::test]
async fn multipart_writes_a_file_before_reading_the_end_of_the_request() {
    const TEMP_DIRECTORY: &str = "TEST_MULTIPART_STAGING_DIRECTORY";
    let Some(directory) = std::env::var_os(TEMP_DIRECTORY) else {
        let directory = tempfile::tempdir().unwrap();
        let output = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "multipart_writes_a_file_before_reading_the_end_of_the_request",
                "--exact",
                "--nocapture",
            ])
            .env(TEMP_DIRECTORY, directory.path())
            .env("TMPDIR", directory.path())
            .env("TEMP", directory.path())
            .env("TMP", directory.path())
            .output()
            .await
            .unwrap();
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(directory.path().read_dir().unwrap().next().is_none());
        return;
    };
    let directory = std::path::PathBuf::from(directory);
    let mut prefix = b"--test\r\nContent-Disposition: form-data; name=\"upload\"; filename=\"sample.bin\"\r\n\r\n".to_vec();
    prefix.extend(std::iter::repeat_n(b'x', 1024));
    let final_chunk = stream::once(async move {
        loop {
            let written = directory.read_dir().unwrap().any(|entry| {
                entry
                    .and_then(|entry| std::fs::read(entry.path()))
                    .is_ok_and(|bytes| bytes == [b'x'; 1024])
            });
            if written {
                break Ok(b"end\r\n--test--\r\n".to_vec());
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    });
    let body =
        Body::from_stream(stream::iter([Ok::<_, std::io::Error>(prefix)]).chain(final_chunk));
    let mut request = Request::from_http(
        http::Request::post("/")
            .header("content-type", "multipart/form-data; boundary=test")
            .body(body)
            .unwrap(),
    );
    let upload = tokio::time::timeout(std::time::Duration::from_secs(5), request.file("upload"))
        .await
        .expect("应在读取末尾前写入暂存文件")
        .unwrap()
        .unwrap();
    let path = upload.path().await.unwrap().to_owned();
    let expected = [vec![b'x'; 1024], b"end".to_vec()].concat();
    assert_eq!(std::fs::read(&path).unwrap(), expected);
    assert_eq!(upload.get().as_ref(), expected);
    let retained = upload.clone();
    drop(request);
    drop(upload);
    assert!(path.is_file());
    drop(retained);
    assert!(!path.exists());
}

use futures_util::StreamExt as _;

#[tokio::test]
async fn application_body_budget_applies_to_declared_and_streamed_bodies() {
    use openrust::{
        contracts::http::Kernel as _,
        foundation::{Application, configuration::Routing, http::Kernel},
        http::{HttpFuture, Response, StatusCode},
        routing::{Router, RoutingError},
    };
    use serde_json::json;

    fn echo(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let bytes = request.body_bytes().await?;
            Response::json(StatusCode::OK, json!(bytes.len()))
        })
    }
    fn routes(_: &Application) -> Result<Router, RoutingError> {
        let mut router = Router::new();
        router.post("/", echo);
        Ok(router)
    }
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"locale":"en", "fallback_locale":"en", "request_body_limit":8}),
            )]
            .into())
        })
        .with_route_files(Routing::new(routes))
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let mut declared = request(Body::empty(), Some("9"));
    declared.set_method(http::Method::POST);
    assert_eq!(
        kernel.handle(&mut declared).await.status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    for (chunks, status) in [(2, StatusCode::OK), (3, StatusCode::PAYLOAD_TOO_LARGE)] {
        let body = Body::from_stream(stream::iter(
            (0..chunks).map(|_| Ok::<_, std::io::Error>(vec![b'x'; 4])),
        ));
        let mut streamed = request(body, None);
        streamed.set_method(http::Method::POST);
        assert_eq!(kernel.handle(&mut streamed).await.status(), status);
    }
}

#[tokio::test]
async fn application_field_budgets_cover_query_form_and_multipart() {
    use openrust::{
        contracts::http::Kernel as _,
        foundation::{Application, configuration::Routing, http::Kernel},
        http::{HttpFuture, Response, StatusCode},
        routing::{Router, RoutingError},
    };
    use serde_json::json;

    fn input(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            request.input(None).await?;
            Ok(Response::empty(StatusCode::NO_CONTENT))
        })
    }
    fn routes(_: &Application) -> Result<Router, RoutingError> {
        let mut router = Router::new();
        router.post("/", input);
        Ok(router)
    }
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({
                    "locale":"en", "fallback_locale":"en",
                    "request_field_limit":2, "request_multipart_text_limit":4
                }),
            )]
            .into())
        })
        .with_route_files(Routing::new(routes))
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let multipart = |fields: &[&str]| {
        fields
            .iter()
            .enumerate()
            .map(|(index, value)| {
                format!(
                    "--test\r\nContent-Disposition: form-data; name=\"f{index}\"\r\n\r\n{value}\r\n"
                )
            })
            .collect::<String>()
            + "--test--\r\n"
    };
    let form = "application/x-www-form-urlencoded";
    let parts = "multipart/form-data; boundary=test";
    for (uri, media, body, accepted) in [
        ("/?a=1&b=2", form, "a=1&b=2".into(), true),
        ("/?a=1&b=2&c=3", form, String::new(), false),
        ("/", form, "a=1&a=2&a=3".into(), false),
        ("/", parts, multipart(&["éé", "abcd"]), true),
        ("/", parts, multipart(&["ééx"]), false),
        ("/", parts, multipart(&["a", "b", "c"]), false),
    ] {
        let mut request = Request::from(
            http::Request::post(uri)
                .header("content-type", media)
                .body(Body::from(body))
                .unwrap(),
        );
        let expected = if accepted {
            StatusCode::NO_CONTENT
        } else {
            StatusCode::PAYLOAD_TOO_LARGE
        };
        assert_eq!(
            kernel.handle(&mut request).await.status(),
            expected,
            "{uri} {media}"
        );
    }
}

#[tokio::test]
async fn cancelled_read_never_turns_a_consumed_stream_into_an_empty_retry() {
    let body = Body::from_stream(stream::once(std::future::pending::<
        Result<Vec<u8>, std::io::Error>,
    >()));
    let mut request = request(body, None);
    {
        let read = request.body_bytes_with_limit(4);
        tokio::pin!(read);
        tokio::select! {
            biased;
            result=&mut read=>panic!("挂起流不应完成：{result:?}"),
            ()=tokio::task::yield_now()=>{},
        }
    }
    assert!(matches!(
        request.body_bytes().await,
        Err(HttpError::InvalidRequest)
    ));
}

#[tokio::test]
async fn native_defaults_split_buffered_body_upload_and_multipart_text_budgets() {
    use openrust::{
        foundation::configuration::Routing,
        http::{Json, StatusCode},
        routing::Router,
        testing::TestApp,
    };

    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/size", |mut request: Request| async move {
                request.body_bytes().await.map(|body| Json(body.len()))
            });
            router.post("/upload", |mut request: Request| async move {
                request.has_file("file").await.map(Json)
            });
            router
                .post("/raised", |mut request: Request| async move {
                    request.body_bytes().await.map(|body| Json(body.len()))
                })
                .middleware(openrust::http::middleware::LimitBody::megabytes(4));
            Ok(())
        }))
    })
    .unwrap();

    const MIB: usize = 1024 * 1024;
    for (size, expected) in [
        (2 * MIB, StatusCode::OK),
        (2 * MIB + 1, StatusCode::PAYLOAD_TOO_LARGE),
    ] {
        let request = http::Request::post("/api/size")
            .header("content-type", "text/plain")
            .body(Body::from(vec![b'a'; size]))
            .unwrap();
        app.call(request).await.unwrap().assert_status(expected);
    }

    let native = http::Request::post("/api/raised")
        .header("content-type", "text/plain")
        .body(Body::from(vec![b'a'; 3 * MIB]))
        .unwrap();
    app.call(Request::from_http(native).into_http())
        .await
        .unwrap()
        .assert_ok()
        .assert_json_exact(3 * MIB);

    let media = "multipart/form-data; boundary=body-limit";
    let metadata = "label".len() + "file".len() + "sample.bin".len();
    for (ordinary, expected) in [
        (2 * MIB - metadata, StatusCode::OK),
        (2 * MIB - metadata + 1, StatusCode::PAYLOAD_TOO_LARGE),
    ] {
        let mut body =
            b"--body-limit\r\nContent-Disposition: form-data; name=\"label\"\r\n\r\n".to_vec();
        body.extend(std::iter::repeat_n(b'a', ordinary));
        body.extend_from_slice(b"\r\n--body-limit\r\nContent-Disposition: form-data; name=\"file\"; filename=\"sample.bin\"\r\n\r\n");
        body.extend(std::iter::repeat_n(b'x', 3 * MIB));
        body.extend_from_slice(b"\r\n--body-limit--\r\n");
        let request = http::Request::post("/api/upload")
            .header("content-type", media)
            .body(Body::from(body))
            .unwrap();
        app.call(request).await.unwrap().assert_status(expected);
    }

    let declared = http::Request::post("/api/upload")
        .header("content-type", media)
        .header("content-length", (16 * MIB + 1).to_string())
        .header("x-http-method-override", "POST")
        .body(Body::empty())
        .unwrap();
    app.call(declared)
        .await
        .unwrap()
        .assert_status(StatusCode::PAYLOAD_TOO_LARGE);
}
