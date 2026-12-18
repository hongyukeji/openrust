use openrust::{contracts::http::Kernel as _, testing::TestApp};
use std::sync::Arc;

pub async fn serve(app: TestApp) {
    let port: u16 = std::env::var("ADMIN_PREVIEW_PORT")
        .unwrap()
        .parse()
        .unwrap();
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
        let kernel = kernel.clone();
        async move { kernel.handle_transport(request).await }
    });
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            tokio::time::sleep(std::time::Duration::from_secs(300)).await
        })
        .await
        .unwrap();
}
