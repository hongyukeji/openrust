use std::{
    convert::Infallible,
    future::pending,
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use axum::{Router as TransportRouter, extract::State};
use openrust::{
    contracts::http::{Kernel as _, Middleware},
    foundation::{
        Application,
        configuration::{ReportDecision, Routing},
        http::Kernel,
    },
    http::{
        Body, HttpError, HttpFuture, BorrowedNext, Request, Response, StatusCode,
        middleware::{TimedOut, Timeout},
    },
    routing::{Router, RoutingError},
    time::ToSpan,
};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const QUICK: Duration = Duration::from_millis(25);
const SLOW: Duration = Duration::from_millis(100);

async fn slow() -> &'static str {
    tokio::time::sleep(SLOW).await;
    "done"
}

struct SlowMiddleware;

impl Middleware for SlowMiddleware {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            tokio::time::sleep(SLOW).await;
            Ok(next.run(request).await)
        })
    }
}

struct MarkDrop(Arc<AtomicBool>);

impl Drop for MarkDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    incoming: axum::extract::Request,
) -> axum::response::Response {
    let (parts, body) = kernel
        .handle(&mut Request::from_http(incoming))
        .await
        .into_parts();
    axum::response::Response::from_parts(parts, body)
}

async fn request(address: SocketAddr, path: &str, status: u16) -> String {
    let mut connection = tokio::net::TcpStream::connect(address).await.unwrap();
    connection.write_all(format!(
        "GET {path} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    ).as_bytes()).await.unwrap();
    let mut response = String::new();
    tokio::time::timeout(
        Duration::from_secs(3),
        connection.read_to_string(&mut response),
    )
    .await
    .unwrap()
    .unwrap();
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(
        headers.starts_with(&format!("HTTP/1.1 {status} ")),
        "{response}"
    );
    body.to_owned()
}

#[tokio::test]
async fn closest_timeout_reports_the_error_and_cancels_only_the_handler() {
    let root = tempfile::tempdir().unwrap();
    let reports = Arc::new(Mutex::new(Vec::new()));
    let observed = reports.clone();
    let dropped = Arc::new(AtomicBool::new(false));
    let guard = dropped.clone();
    let app = Application::configure(root.path().to_owned())
        .with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
        .with_exceptions(move |exceptions| {
            exceptions.report(move |error: &TimedOut| {
                observed.lock().unwrap().push(error.after());
                ReportDecision::Stop
            });
        })
        .with_middleware(|middleware| {
            middleware.append(Arc::new(Timeout::after(25.milliseconds())));
            middleware.group("patient", [Timeout::after(2.seconds()).into()]);
        })
        .with_routing(Routing::default().api(
            move |route: &mut Router| -> Result<(), RoutingError> {
                let guard = guard.clone();
                route.get("/global", slow)?;
                route.get("/allowed", slow)?.middleware(Timeout::none());
                route.get("/group", slow)?.middleware("patient");
                route
                    .get("/route", || async { pending::<&'static str>().await })?
                    .middleware("patient")
                    .middleware(Timeout::after(QUICK));
                route.get("/cancel", move || {
                    let guard = guard.clone();
                    async move {
                        let _mark = MarkDrop(guard);
                        pending::<&'static str>().await
                    }
                })?;
                route
                    .get("/slow-middleware", || "done")?
                    .middleware(SlowMiddleware);
                route.get("/slow-stream", || {
                    Response::new((
                        StatusCode::OK,
                        Body::from_stream(futures_util::stream::once(async {
                            tokio::time::sleep(SLOW).await;
                            Ok::<_, Infallible>("late chunk")
                        })),
                    ))
                })?;
                Ok(())
            },
        ))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = TransportRouter::new()
        .fallback(transport)
        .with_state(Arc::new(kernel));
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    for path in ["/api/global", "/api/route", "/api/cancel"] {
        request(address, path, 503).await;
    }
    assert!(dropped.load(Ordering::Acquire));
    assert_eq!(*reports.lock().unwrap(), vec![QUICK; 3]);
    for path in ["/api/allowed", "/api/group", "/api/slow-middleware"] {
        assert_eq!(request(address, path, 200).await, "done");
    }
    assert!(
        request(address, "/api/slow-stream", 200)
            .await
            .contains("late chunk")
    );
    assert_eq!(reports.lock().unwrap().len(), 3);
    server.abort();
}
