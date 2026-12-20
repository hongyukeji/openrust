use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::{http::Kernel as _, validation::ValidationRule},
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::Validator,
    validation::{Data, Rule, RuleSet},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};
#[path = "fixtures/rule_generated/checked.rs"]
mod checked;
#[path = "fixtures/rule_generated/implicit.rs"]
mod implicit;
#[path = "fixtures/rule_generated/implicit_checked.rs"]
mod implicit_checked;
#[path = "fixtures/rule_generated/plain.rs"]
mod plain;

// DOC modules

fn validate(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let input: Value = serde_json::from_slice(&request.body_bytes().await?)?;
        let path = request.uri().path();
        let custom = match path {
            "/plain" => Rule::custom(plain::Uppercase),
            "/implicit" => Rule::custom(implicit::RequiredTitle),
            "/checked" | "/nullable" => Rule::custom(checked::Checked),
            _ => Rule::custom(implicit_checked::ImplicitChecked),
        };
        let mut rules = vec![custom];
        if path.contains("nullable") {
            rules.insert(0, Rule::nullable());
        }
        let mut validator =
            Validator::make(Data::new(input)?, RuleSet::new().field("title", rules)?)?;
        let data = Box::pin(validator.validate_request(request)).await?;
        Response::json(StatusCode::OK, data.into_value())
    })
}

// DOC transport

#[tokio::test]
async fn generated_rules_execute_through_the_real_http_validator() {
    assert!(!plain::Uppercase.is_implicit());
    assert!(implicit::RequiredTitle.is_implicit());

    // DOC checks

    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned())
        .with_config(|_, _| {
            Ok(BTreeMap::from([(
                "app".into(),
                json!({"locale":"en","supported_locales":[]}),
            )]))
        })
        .with_route_files(Routing::new(|_| {
            let mut r = Router::new();
            for path in [
                "/plain",
                "/implicit",
                "/checked",
                "/nullable",
                "/implicit-checked",
                "/implicit-nullable",
            ] {
                r.post(path, validate);
            }
            Ok(r)
        }))
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport.with_state(Arc::new(kernel)).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    for path in ["/plain", "/implicit"] {
        for body in ["{}", r#"{"title":null}"#, r#"{"title":""}"#] {
            assert_eq!(send(address, "POST", path, body, "").await.0, 200);
        }
    }
    for body in ["{}", r#"{"title":""}"#] {
        assert_eq!(send(address, "POST", "/checked", body, "").await.0, 200);
    }
    assert_eq!(
        send(address, "POST", "/nullable", r#"{"title":null}"#, "")
            .await
            .0,
        200
    );
    for path in ["/implicit-checked", "/implicit-nullable"] {
        for body in ["{}", r#"{"title":null}"#, r#"{"title":""}"#] {
            let (status, data, _) = send(address, "POST", path, body, "").await;
            assert_eq!(status, 422, "{path} {body} {data}");
            assert_eq!(data["errors"]["title"][0], "The title is required.");
        }
        assert_eq!(
            send(address, "POST", path, r#"{"title":"Hello"}"#, "")
                .await
                .0,
            200
        );
    }
    server.abort();
    let _ = server.await;
}
