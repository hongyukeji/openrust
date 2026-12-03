use std::{ffi::OsString, path::Path, sync::Arc};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::http::Kernel as _,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::HttpError,
    routing::{Params, RouteGroup, Router, RoutingError},
};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Document {
    key: String,
}

#[derive(Deserialize)]
struct Missing {
    #[serde(rename = "fallbackPlaceholder")]
    path: String,
}

async fn document(Params(Document { key }): Params<Document>) -> String {
    key
}

async fn document_link() -> Result<String, HttpError> {
    Ok(openrust::route!(document, "sales/2025")?)
}

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/documents/sales/2025", || "literal")?;
    router.get("/documents/{key}", document)?;
    router.get("/document-link", document_link)?;
    router.get(
        "/wild/{*key}",
        |Params(Document { key }): Params<Document>| async move { key },
    )?;
    router
        .get(
            "/checked/{key}",
            |Params(Document { key }): Params<Document>| async move { key },
        )?
        .r#where("key", "[a-z/]+")?;
    router
        .get("/numeric/{id}/report", || "numbers only")?
        .where_number("id")?;
    router
        .get("/mixed/{id}/{key}", |params: Params<Document>| {
            document(params)
        })?
        .where_number("id")?;
    router
        .get("/mixed-leading/{key}/{id}", |params: Params<Document>| {
            document(params)
        })?
        .where_number("id")?;
    router
        .get(
            "/mixed-constrained/{id}/{key}",
            |params: Params<Document>| document(params),
        )?
        .where_number("id")?
        .r#where("key", "(?:[a-z]+/)+[a-z]+")?;
    router
        .get("/mixed-repeat/{first}/{key}", |params: Params<Document>| {
            document(params)
        })?
        .r#where("key", r"\k<first>")?;
    router.group_with(RouteGroup::new().prefix("/absent"), |router| {
        router.fallback(|Params(Missing { path }): Params<Missing>| async move { path })?;
        Ok(())
    })?;
    Ok(())
}

fn app(root: &Path) -> Application {
    Application::configure(root.to_path_buf())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"locale":"en","url":"http://localhost"}),
            )]
            .into())
        })
        .with_routing(Routing::default().web(routes))
        .create()
        .unwrap()
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

#[tokio::test]
async fn decoded_slash_remains_data_with_or_without_route_cache() {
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

        for (path, expected) in [
            ("/documents/sales%2F2025", "sales/2025"),
            ("/documents/sales%2f2025", "sales/2025"),
            ("/documents/sales%252F2025", "sales%2F2025"),
            ("/documents/sales/2025", "literal"),
            ("/documents/x%00%2Fy", "x\0/y"),
            ("/wild/sales%2f2025/q4", "sales/2025/q4"),
            ("/checked/sales%2fcurrent", "sales/current"),
            ("/absent/sales%2Fcurrent/archive", "sales/current/archive"),
            ("/mixed/17/sales%2Fcurrent", "sales/current"),
            ("/mixed-leading/caf%C3%A9%2Farchives/17", "café/archives"),
            ("/mixed-constrained/17/sales%2Fcurrent", "sales/current"),
            ("/mixed-repeat/demo/demo", "demo"),
        ] {
            let result = client.get(format!("{origin}{path}")).send().await.unwrap();
            assert_eq!(result.status(), 200, "{path}");
            assert_eq!(
                result.text().await.unwrap(),
                expected,
                "{path}, cached={cached}"
            );
        }

        for path in [
            "/documents%2Fsales%2F2025",
            "/numeric/17%2Freport",
            "/absent%2Fsales",
            "/mixed/no/sales%2Fcurrent",
            "/mixed/17/sales/current",
            "/mixed-leading/path/17%2F18",
            "/mixed-constrained/17/sales%2F2025",
            "/mixed-repeat/demo/different",
        ] {
            assert_eq!(
                client
                    .get(format!("{origin}{path}"))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                404,
                "{path}"
            );
        }
        let link = client
            .get(format!("{origin}/document-link"))
            .send()
            .await
            .unwrap();
        assert_eq!(link.status(), 200);
        let link = reqwest::Url::parse(&link.text().await.unwrap()).unwrap();
        assert_eq!(link.path(), "/documents/sales%2F2025");
        let result = client
            .get(format!("{origin}{}", link.path()))
            .send()
            .await
            .unwrap();
        assert_eq!(result.text().await.unwrap(), "sales/2025");
        server.abort();
    }
}
