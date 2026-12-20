fn routes() -> Result<(), openrust::routing::RoutingError> {
    openrust::support::facades::Route::get("/named", || async {
        Err::<openrust::http::Response, _>(openrust::http::HttpError::from(std::io::Error::other(
            "original <order>",
        )))
    })?;
    Ok(())
}
#[tokio::test]
async fn formal_async_callback_uses_the_named_response_view() {
    use axum::handler::Handler as _;
    use openrust::{
        contracts::http::Kernel as _,
        foundation::{Application, configuration::Routing, http::Kernel},
    };
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("resources/views/errors");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("invalid-order.blade.html"), BLADE).unwrap();
    let mut kernel = Kernel::new(
        Application::configure_at(root.path().into())
            .with_exceptions(configure_async)
            .with_route_files(Routing::default().api(routes))
            .create(),
    );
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
    socket.write_all(format!("GET /api/named HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    assert!(response.starts_with("HTTP/1.1 409"), "{response}");
    assert!(response.contains("text/html"), "{response}");
    assert!(
        response.contains("<h1>original &lt;order&gt;</h1>"),
        "{response}"
    );
    server.abort();
    let _ = server.await;
}
