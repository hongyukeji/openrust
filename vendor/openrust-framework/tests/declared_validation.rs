use std::sync::Arc;

use openrust::{
    console::{Application as Console, AsyncCommandCallback, ConsoleError},
    contracts::http::Kernel as _,
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    support::facades::Validator,
    testing::TestApp,
    validation::{Rule, ValidationError},
};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
};

#[derive(Validate)]
#[validate(form = "post")]
struct ImportedPost {
    #[validate(required, min_length(2), max_length(3))]
    title: String,
    #[validate(required)]
    body: String,
    #[validate(min_length(2))]
    summary: Option<String>,
}

fn post(title: &str) -> ImportedPost {
    ImportedPost {
        title: title.into(),
        body: "Imported body".into(),
        summary: None,
    }
}

#[tokio::test]
async fn validates_imported_structs_and_preserves_missing_optional_fields() {
    assert_eq!(ImportedPost::form(), "post");
    assert!(post("欢迎🦀").validate().await.is_ok());
    for title in ["", "🦀", "欢迎你🦀"] {
        let Err(ValidationError::Invalid(error)) = post(title).validate().await else {
            panic!("invalid title accepted");
        };
        assert!(!error.errors().get("title", None).is_empty());
        assert!(error.errors().get("summary", None).is_empty());
    }

    #[derive(Validate)]
    struct RequiredOptional<T> {
        #[validate(required)]
        value: Option<T>,
    }

    let missing = RequiredOptional::<String> { value: None };
    assert_eq!(missing.validation_data().unwrap().as_value(), &json!({}));
    assert!(matches!(
        missing.validate().await,
        Err(ValidationError::Invalid(_))
    ));

    #[derive(Validate)]
    struct TextOnly {
        #[validate(max_length(2))]
        value: u32,
    }
    assert!(matches!(
        (TextOnly { value: 1 }).validate().await,
        Err(ValidationError::Invalid(_))
    ));
}

async fn accept() -> Result<&'static str, HttpError> {
    post("🦀🦀").validate().await?;
    Ok("accepted")
}

async fn reject() -> Result<&'static str, HttpError> {
    post("🦀").validate().await?;
    Ok("accepted")
}

fn routes(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
    router.get("/accept", accept)?;
    router.get("/reject", reject)?;
    Ok(())
}

#[derive(Validate)]
struct ImportTarget {
    #[validate(rule(Rule::parse("allowed_target").unwrap()))]
    target: String,
}

fn register_console(artisan: &mut Console) -> Result<(), ConsoleError> {
    artisan.command_with(
        "import:check {target}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let target = input.argument("target").unwrap();
                let row = ImportTarget {
                    target: target.as_str().unwrap().into(),
                };
                Validator::extend(
                    "allowed_target",
                    |_, value, _, _| Ok(value.and_then(|value| value.as_str()) == Some("posts")),
                    Some("Import target is disabled."),
                )
                .map_err(|error| ConsoleError::new(error.to_string()))?;
                match row.validate().await {
                    Ok(()) => {
                        output.comment("Import accepted");
                        Ok(0)
                    }
                    Err(ValidationError::Invalid(error)) => {
                        output.comment(error.message());
                        Ok(3)
                    }
                    Err(error) => Err(ConsoleError::new(error.to_string())),
                }
            })
        }),
    )?;
    Ok(())
}

fn build(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|_, _| {
            Ok([("app".into(), json!({"env": "testing", "locale": "en", "url": "http://localhost", "key": "a".repeat(32)}))].into())
        })
        .with_routing(Routing::default().routes(routes))
        .with_artisan_commands(register_console)
}

#[tokio::test]
async fn declared_rules_feed_the_http_error_pipeline_and_the_artisan_validator() {
    let directory = tempfile::tempdir().unwrap();
    let app = build(Application::configure(directory.path().to_owned()))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    for (path, status, expected) in [("/accept", 200, "accepted"), ("/reject", 422, "\"title\"")] {
        let mut client = TcpStream::connect(address).await.unwrap();
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: localhost\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
        );
        client.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).await.unwrap();
        assert!(
            response.starts_with(&format!("HTTP/1.1 {status} ")),
            "{response}"
        );
        assert!(
            response
                .split_once("\r\n\r\n")
                .unwrap()
                .1
                .contains(expected),
            "{response}"
        );
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());

    let mut app = TestApp::create(build).unwrap();
    let success = app.artisan(["import:check", "posts"]).await;
    success.assert_successful();
    assert!(success.stdout.contains("Import accepted"), "{success:?}");
    let failure = app.artisan(["import:check", "secrets"]).await;
    failure.assert_exit_code(3);
    assert!(
        failure.stdout.contains("Import target is disabled."),
        "{failure:?}"
    );
}
