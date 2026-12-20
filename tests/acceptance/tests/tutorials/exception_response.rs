fn config(
    base: &std::path::Path,
    _: &openrust::config::Environment,
) -> Result<std::collections::BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    Ok(std::collections::BTreeMap::from([
        (
            "app".into(),
            serde_json::json!({"debug":false,"key":"a".repeat(32)}),
        ),
        (
            "session".into(),
            serde_json::json!({"driver":"file","files":base.join("storage/framework/sessions").to_str().unwrap(),"lottery":[0,100]}),
        ),
    ]))
}
fn read(request: &mut Request) -> HttpFuture<'_, Result<Response, openrust::http::HttpError>> {
    Box::pin(async move {
        use openrust::contracts::session::Session as _;
        Response::json(
            openrust::http::StatusCode::OK,
            serde_json::json!({"message":request.session()?.get("message")}),
        )
    })
}
fn routes() -> Result<(), openrust::routing::RoutingError> {
    use openrust::support::facades::Route;
    Route::get("/expired", || {
        Err::<Response, _>(openrust::http::HttpError::TokenMismatch)
    })?;
    Route::get("/form", read)?;
    Ok(())
}
async fn send(address: std::net::SocketAddr, path: &str, cookies: &str) -> String {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
    socket.write_all(format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nCookie: {cookies}\r\nAccept: application/json\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    response
}
fn cookies(text: &str) -> String {
    text.split("\r\n\r\n")
        .next()
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("set-cookie: "))
        .map(|value| value.split(';').next().unwrap())
        .collect::<Vec<_>>()
        .join("; ")
}
#[tokio::test]
async fn formal_final_response_redirects_and_flashes_the_next_real_http_request() {
    use axum::handler::Handler as _;
    use openrust::{
        contracts::http::Kernel as _,
        foundation::{Application, configuration::Routing, http::Kernel},
        support::facades::{App, Exceptions, Facade},
    };
    use std::sync::Arc;
    for runtime in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let mut app = Application::configure_at(root.path().into())
            .with_config(config)
            .with_exceptions(move |exceptions| {
                exceptions.respond(|mut response, _, _| {
                    response
                        .parts_mut()
                        .headers
                        .insert("x-stale", "yes".parse().unwrap());
                    response
                });
                if !runtime {
                    configure_response(exceptions);
                }
            })
            .with_route_files(Routing::default().web(routes))
            .create();
        app.boot().await.unwrap();
        if runtime {
            App::set_facade_application(Some(&app), async {
                Exceptions::respond_using_async(expired_response).unwrap();
            })
            .await;
        }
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
        let redirect = send(address, "/expired", "").await;
        assert!(redirect.starts_with("HTTP/1.1 302"), "{redirect}");
        assert!(!redirect.contains("x-stale"), "{redirect}");
        assert!(
            redirect
                .lines()
                .any(|line| line.starts_with("location:") && line.ends_with("/form")),
            "{redirect}"
        );
        let cookie = cookies(&redirect);
        assert!(!cookie.is_empty());
        let form = send(address, "/form", &cookie).await;
        assert!(form.starts_with("HTTP/1.1 200"), "{form}");
        let value: serde_json::Value =
            serde_json::from_str(form.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(value["message"], MESSAGE);
        let form_again = send(address, "/form", &cookies(&form)).await;
        let value: serde_json::Value =
            serde_json::from_str(form_again.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert!(value["message"].is_null(), "{form_again}");
        let missing = send(address, "/missing", &cookie).await;
        assert!(missing.starts_with("HTTP/1.1 404"), "{missing}");
        assert!(!missing.contains("x-stale"), "{missing}");
        server.abort();
        let _ = server.await;
    }
}
