fn routes() -> Result<(), openrust::routing::RoutingError> {
    openrust::support::facades::Route::get("/recover", recover_order)?;
    Ok(())
}
#[tokio::test]
async fn formal_report_helper_continues_http_and_writes_the_original_log() {
    use axum::handler::Handler as _;
    use openrust::{
        contracts::http::Kernel as _,
        foundation::{
            Application,
            configuration::{ReportDecision, Routing},
            http::Kernel,
        },
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let root = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let app = Application::configure_at(root.path().into())
        .with_route_files(Routing::default().api(routes))
        .with_exceptions(move |exceptions| {
            exceptions.report::<std::io::Error>(move |_| {
                observed.fetch_add(1, Ordering::SeqCst);
                ReportDecision::Continue
            });
        })
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    async fn transport(
        axum::extract::State(kernel): axum::extract::State<Arc<Kernel>>,
        request: axum::extract::Request,
    ) -> axum::response::Response {
        kernel.handle_transport(request).await
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
    socket.write_all(format!("GET /api/recover HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(response.contains("\"recovered\":true"), "{response}");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let log = std::fs::read_to_string(root.path().join("storage/logs/app.log")).unwrap();
    assert_eq!(log.lines().count(), 2, "{log}");
    assert_eq!(
        log.matches(".ERROR: recoverable-order-failure").count(),
        1,
        "{log}"
    );
    assert_eq!(
        log.matches(".DEBUG: GET /api/recover 200 ").count(),
        1,
        "{log}"
    );
    assert!(log.contains("recoverable-order-failure"));
    server.abort();
    let _ = server.await;
}
