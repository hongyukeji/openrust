use std::sync::Arc;

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::{foundation::Application as _, http::Kernel as _},
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    routing::{RouteParameter, RoutingError},
    support::facades::Url,
    testing::TestApp,
};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
};

async fn file(Params(path): Params<String>) -> String {
    path
}

async fn download_link() -> Result<serde_json::Value, HttpError> {
    let path = "archive/../manual page";
    Ok(json!({
        "absolute": route!(file, path)?,
        "relative": Url::route("files", &[RouteParameter::positional(path)], false)?,
    }))
}

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/files/{*path}", file).name("files");
    router.get("/files/manifest", || "manifest");
    router.get("/files/id/{id}", || "ordinary");
    router.permanent_redirect("/manual/{*path}", "/{*path}");
    router.redirect("/lookup/{*path}", "/search?target={*path}#top");
    router.redirect(
        "/old/{year}/{month?}",
        "/archive/{year}/month-{month?}?from={month?}#month-{month?}",
    );
    router.redirect(
        "/target/{destination}/{status}",
        "/next/{destination}-{status}",
    );
    router.redirect_with_status(
        "/download/{*file}",
        "https://files.example.test/{*file}.zip",
        StatusCode::SEE_OTHER,
    )?;
    router.redirect("/literal", "https://files.example.test/{{archive}}");
    router.redirect("/local", "//files.example.test/a//b?source=old#top");
    router.redirect("/local-optional/{page?}", "/{page?}//archive");
    router.redirect("/absolute", "https://files.example.test//archive");
    router
        .domain("{account}.test")
        .prefix("/{edition}")
        .try_group(|router| {
            router.redirect("/issue/{page}", "/{account}/{edition}/issue-{page}");
            Ok(())
        })?;
    router.get("/link", download_link);
    Ok(())
}

#[test]
fn invalid_wildcards_fail_registration() {
    let mut router = Router::new();
    for uri in [
        "/files/{*path}/more",
        "/files/{*path?}",
        "/files/{*path:slug}",
        "/files/{section?}/{*path}",
        "/files/prefix-{*path}",
    ] {
        assert!(
            matches!(
                router.try_on(&[openrust::http::Method::GET], uri, || "invalid"),
                Err(RoutingError::InvalidUri { .. })
            ),
            "{uri}"
        );
    }
    assert!(router.get_routes().is_empty());
}

#[test]
fn invalid_redirect_targets_fail_registration_without_adding_a_route() {
    let mut router = Router::new();
    for (source, target, expected) in [
        ("/old", "/next/{unknown}", "没有参数 `unknown`"),
        ("/old/{page?}", "/next/{page}", "可选参数请写成 `{page?}`"),
        ("/old/{post}/{page?}", "/next/{page?}/{post}", "可选段"),
        ("/old/{post}", "/next/{post", "缺少参数的右花括号"),
        ("/old/{post}", "/next?label={other}", "没有参数 `other`"),
        ("/old/{post}", "https://{post}.example.test", "协议和主机"),
    ] {
        let Err(RoutingError::InvalidRedirectTarget {
            uri,
            target: destination,
            reason,
        }) = router.redirect_with_status(source, target, openrust::http::StatusCode::FOUND)
        else {
            panic!("无效目标应在注册时报错");
        };
        assert_eq!(uri, source);
        assert_eq!(destination, target);
        assert!(reason.contains(expected), "{reason}");
        assert!(router.get_routes().is_empty());
    }
}

async fn send(address: std::net::SocketAddr, path: &str, status: u16) -> (String, String) {
    let mut socket = TcpStream::connect(address).await.unwrap();
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: example.test:8400\r\nConnection: close\r\n\r\n");
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    assert!(
        response.starts_with(&format!("HTTP/1.1 {status} ")),
        "{path}: {response}"
    );
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    (headers.to_owned(), body.to_owned())
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

fn configure(builder: ApplicationBuilder) -> ApplicationBuilder {
    configure_test_origin(builder).with_route_files(Routing::default().routes(routes))
}

fn configure_test_origin(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_config(|_, _| {
        Ok([(
            "app".into(),
            json!({
                "env": "testing",
                "locale": "en",
                "url": "http://example.test:8400"
            }),
        )]
        .into())
    })
}

#[tokio::test]
async fn wildcard_parameters_links_and_redirects_round_trip_with_route_cache() {
    let mut app = TestApp::create(configure).unwrap();
    let listed = app.artisan(["route:list", "--json"]).await;
    listed.assert_successful();
    assert!(listed.stdout.contains("files/{*path}"));

    let cached = app.artisan(["route:cache"]).await;
    cached.assert_successful();

    // 用同一个测试根目录重新启动，让 Kernel 读取实际生成的路由缓存。
    let fresh = configure(Application::configure_at(app.app().base_path().to_owned())).create();
    let mut kernel = Kernel::new(fresh);
    kernel.bootstrap().await.unwrap();
    assert!(kernel.get_application().routes_are_cached());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport.with_state(Arc::new(kernel)).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    for (path, expected) in [
        ("/files/manifest", "manifest"),
        ("/files/id/9", "ordinary"),
        ("/files/manual/chapter-one", "manual/chapter-one"),
    ] {
        assert_eq!(send(address, path, 200).await.1, expected);
    }
    send(address, "/files", 404).await;
    let link = send(address, "/link", 200).await.1;
    let link: serde_json::Value = serde_json::from_str(&link).unwrap();
    let path = "/files/archive/%2E%2E/manual%20page";
    assert_eq!(link["absolute"], format!("http://example.test:8400{path}"));
    assert_eq!(link["relative"], path);
    assert_eq!(send(address, path, 200).await.1, "archive/../manual page");
    let (headers, _) = send(address, "/manual/chapter/one", 301).await;
    assert!(headers.contains("\r\nlocation: /chapter/one"));
    let (headers, _) = send(address, "/manual//chapter/one", 301).await;
    assert!(headers.contains("\r\nlocation: /chapter/one"));
    let (headers, _) = send(address, "/lookup/chapter/one", 302).await;
    assert!(headers.contains("\r\nlocation: /search?target=chapter%2Fone#top"));
    for (request, status, location) in [
        ("/old/2026", 302, "/archive/2026/month-?from=#month-"),
        (
            "/old/2026/10",
            302,
            "/archive/2026/month-10?from=10#month-10",
        ),
        ("/target/help/live", 302, "/next/help-live"),
        (
            "/download/a/b%20c",
            303,
            "https://files.example.test/a/b%20c.zip",
        ),
        ("/literal", 302, "https://files.example.test/{archive}"),
        ("/local", 302, "/files.example.test/a//b?source=old#top"),
        ("/local-optional", 302, "/archive"),
        ("/local-optional/2", 302, "/2//archive"),
        ("/absolute", 302, "https://files.example.test//archive"),
        ("/spring/issue/4", 302, "/example/spring/issue-4"),
    ] {
        let (headers, _) = send(address, request, status).await;
        assert!(
            headers.contains(&format!("\r\nlocation: {location}\r\n")),
            "{headers}"
        );
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

fn specific_routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/{*path}", || "catch-all");
    router.get("/users/{user}", || "user");
    router.get("/users/create", || "create");
    router.get("/files/{name}/info", || "later literal");
    router.get("/files/images/{name}", || "earlier literal");
    router.get("/files/images/{*path}", || "scoped wildcard");
    router.get("/files/{name}", || "generic file");
    router.get("/files/post-{id}", || "prefixed parameter");
    router.get("/ids/{name}", || "name");
    router.get("/ids/{id}", || "id").where_number("id")?;
    router.get("/archive/{year?}", || "archive optional");
    router.get("/archive/index", || "archive index");
    router.get("/tenant/fixed", || "generic fixed");
    router.domain("{account}.test").try_group(|router| {
        router.get("/tenant/{path}", || "pattern host");
        router.get("/tenant/fixed", || "pattern host fixed");
        Ok(())
    })?;
    router.domain("example.test").try_group(|router| {
        router.get("/tenant/fixed", || "literal host");
        Ok(())
    })?;
    Ok(())
}

#[tokio::test]
async fn real_http_selects_route_specificity_before_registration_order() {
    let mut app = TestApp::create(|builder| {
        configure_test_origin(builder).with_route_files(Routing::default().routes(specific_routes))
    })
    .unwrap();

    for cached in [false, true] {
        if cached {
            app.artisan(["route:cache"]).await.assert_successful();
        }
        let fresh =
            configure_test_origin(Application::configure_at(app.app().base_path().to_owned()))
                .with_route_files(Routing::default().routes(specific_routes))
                .create();
        let mut kernel = Kernel::new(fresh);
        kernel.bootstrap().await.unwrap();
        assert_eq!(kernel.get_application().routes_are_cached(), cached);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = transport.with_state(Arc::new(kernel)).into_make_service();
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        for (path, expected) in [
            ("/users/create", "create"),
            ("/users/7", "user"),
            ("/files/images/info", "earlier literal"),
            ("/files/images/2026/thumb.png", "scoped wildcard"),
            ("/files/post-7", "prefixed parameter"),
            ("/ids/joe", "name"),
            ("/ids/7", "name"),
            ("/archive", "archive optional"),
            ("/archive/index", "archive index"),
            ("/archive/2026", "archive optional"),
            ("/tenant/fixed", "pattern host fixed"),
            ("/elsewhere", "catch-all"),
        ] {
            assert_eq!(send(address, path, 200).await.1, expected, "{path}");
        }
        server.abort();
        assert!(server.await.unwrap_err().is_cancelled());
    }
}
