use std::{ffi::OsString, path::Path, sync::Arc};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::http::Kernel as _,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::Method,
    routing::{RouteGroup, Router, RoutingError},
};
use serde_json::json;

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/contacts/{id}", || "parameter");
    router.get("/contacts/current", || "current");
    router.post("/contacts/create", || "create");

    router
        .on(&[Method::HEAD], "/report", || "ignored")
        .name("report.head");
    router.get("/report", || "from GET").name("report.get");
    router.get("/reports/latest", || "implicit HEAD");
    router.on(&[Method::HEAD], "/reports/{year}", || "explicit");
    router.on(&[Method::HEAD], "/files/{*rest}", || "catch-all");
    router.get("/files/{id}/download", || "download");

    router.group_with(
        RouteGroup::new().domain("{company}.example.test"),
        |router| {
            router.get("/domain/{page}", || "domain parameter");
            Ok(())
        },
    )?;
    router.group_with(RouteGroup::new().domain("acme.example.test"), |router| {
        router.get("/domain/news", || "literal host");
        router.post("/domain/join", || "joined");
        Ok(())
    })?;
    router.group_with(
        RouteGroup::new().domain("{company}.example.test"),
        |router| {
            router.get("/domain/news", || "parameter host");
            Ok(())
        },
    )?;
    router.fallback(|| "fallback");
    Ok(())
}

fn app(root: &Path) -> Application {
    Application::configure_at(root.to_path_buf())
        .with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
        .with_route_files(Routing::default().web(routes).api(|router: &mut Router| {
            router.get("/items/{item}", || json!({"kind": "parameter"}));
            router.post("/items/draft", || json!({"kind": "draft"}));
            Ok(())
        }))
        .create()
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

#[tokio::test]
async fn paths_match_within_each_method_and_host() {
    let root = tempfile::tempdir().unwrap();
    for cached in [false, true] {
        if cached {
            assert_eq!(
                app(root.path())
                    .handle_command(&[OsString::from("route:cache")])
                    .await
                    .unwrap(),
                0
            );
        }
        let mut kernel = Kernel::new(app(root.path()));
        kernel.bootstrap().await.unwrap();
        assert_eq!(kernel.get_application().routes_are_cached(), cached);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                transport.with_state(Arc::new(kernel)).into_make_service(),
            )
            .await
            .unwrap();
        });
        let client = reqwest::Client::new();

        let parameter = client
            .get(format!("{origin}/contacts/create"))
            .send()
            .await
            .unwrap();
        assert_eq!(parameter.text().await.unwrap(), "parameter");
        let literal = client
            .get(format!("{origin}/contacts/current"))
            .send()
            .await
            .unwrap();
        assert_eq!(literal.text().await.unwrap(), "current");
        let rejected = client
            .delete(format!("{origin}/contacts/create"))
            .send()
            .await
            .unwrap();
        assert_eq!(rejected.status(), 405);
        assert_eq!(rejected.headers()["allow"], "GET, HEAD, POST");
        let options = client
            .request(
                reqwest::Method::OPTIONS,
                format!("{origin}/contacts/create"),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(options.status(), 200);
        assert_eq!(options.headers()["allow"], "GET, HEAD, POST");
        let matched = client
            .post(format!("{origin}/contacts/create"))
            .send()
            .await
            .unwrap();
        assert_eq!(matched.text().await.unwrap(), "create");
        let parameter = client
            .get(format!("{origin}/contacts/123"))
            .send()
            .await
            .unwrap();
        assert_eq!(parameter.text().await.unwrap(), "parameter");
        let fallback = client.get(format!("{origin}/none")).send().await.unwrap();
        assert_eq!(fallback.text().await.unwrap(), "fallback");
        for method in ["POST", "PUT", "PATCH", "DELETE", "OPTIONS", "QUERY"] {
            let response = client
                .request(method.parse().unwrap(), format!("{origin}/none"))
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 404, "{method} fallback");
            assert!(!response.headers().contains_key("allow"));
        }
        let head = client
            .head(format!("{origin}/report"))
            .send()
            .await
            .unwrap();
        assert_eq!(head.headers()["content-length"], "7");
        for (path, body) in [
            ("reports/latest", "implicit HEAD"),
            ("reports/2026", "explicit"),
            ("files/7/download", "download"),
            ("files/7/preview", "catch-all"),
        ] {
            let head = client
                .head(format!("{origin}/{path}"))
                .send()
                .await
                .unwrap();
            assert_eq!(head.content_length().unwrap_or_default(), 0);
            assert_eq!(
                head.headers()["content-length"],
                body.len().to_string(),
                "{path}"
            );
            assert!(head.bytes().await.unwrap().is_empty());
        }

        for (host, content) in [
            ("acme.example.test", "literal host"),
            ("other.example.test", "parameter host"),
        ] {
            let reply = client
                .get(format!("{origin}/domain/news"))
                .header("host", host)
                .send()
                .await
                .unwrap();
            assert_eq!(reply.text().await.unwrap(), content);
        }
        for (method, content) in [("GET", "domain parameter"), ("POST", "joined")] {
            let reply = client
                .request(method.parse().unwrap(), format!("{origin}/domain/join"))
                .header("host", "acme.example.test")
                .send()
                .await
                .unwrap();
            assert_eq!(reply.text().await.unwrap(), content);
        }
        let options = client
            .request(reqwest::Method::OPTIONS, format!("{origin}/domain/join"))
            .header("host", "acme.example.test")
            .send()
            .await
            .unwrap();
        assert_eq!(options.status(), 200);
        assert_eq!(options.headers()["allow"], "GET, HEAD, POST");

        for (method, kind) in [("GET", "parameter"), ("POST", "draft")] {
            let reply = client
                .request(method.parse().unwrap(), format!("{origin}/api/items/draft"))
                .send()
                .await
                .unwrap();
            assert_eq!(reply.status(), 200);
            assert_eq!(
                reply.json::<serde_json::Value>().await.unwrap()["kind"],
                kind
            );
        }
        let rejected = client
            .delete(format!("{origin}/api/items/draft"))
            .header("accept", "text/html")
            .send()
            .await
            .unwrap();
        assert_eq!(rejected.status(), 405);
        assert_eq!(rejected.headers()["allow"], "GET, HEAD, POST");
        assert!(
            rejected.headers()["content-type"]
                .to_str()
                .unwrap()
                .starts_with("application/json")
        );
        server.abort();
    }
}
