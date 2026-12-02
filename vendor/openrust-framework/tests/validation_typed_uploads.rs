use std::{sync::Arc, time::Duration};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::http::Kernel as _,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Request, Response, StatusCode, UploadedFile},
    support::facades::Route,
    validation::{Valid, rules::File},
};
use serde_json::{Value, json};

#[openrust::input]
#[validate(anyone)]
struct Profile {
    #[validate(required)]
    name: String,
    #[validate(required, rule(File::default().max(1_usize)))]
    avatar: UploadedFile,
    #[serde(alias = "document")]
    resume: Option<UploadedFile>,
    #[validate(min_items(1))]
    photos: Vec<UploadedFile>,
}

fn document(input: &Profile) -> Value {
    json!({
        "name": input.name,
        "avatar": input.avatar.get_client_original_name(),
        "size": input.avatar.get_size(),
        "resume": input.resume.as_ref().map(UploadedFile::get_client_original_name),
        "photos": input.photos.iter().map(UploadedFile::get_client_original_name).collect::<Vec<_>>(),
    })
}

async fn save(Valid(input): Valid<Profile>) -> Result<Response, HttpError> {
    input
        .avatar
        .store_as("validated", "avatar.bin", Some("local"))
        .await?;
    Response::json(StatusCode::CREATED, document(&input))
}

fn parse(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let input: Profile = request.parse().await?;
        Response::json(StatusCode::OK, document(&input))
    })
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

const BOUNDARY: &str = "typed-multipart-fixture";

fn multipart(fields: &[(&str, Option<&str>, &[u8])]) -> Vec<u8> {
    let mut result = Vec::new();
    for (name, file, data) in fields {
        let disposition = match file {
            Some(file) => {
                format!("; filename=\"{file}\"\r\nContent-Type: application/octet-stream")
            }
            None => String::new(),
        };
        result.extend_from_slice(format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"{disposition}\r\n\r\n"
        ).as_bytes());
        result.extend_from_slice(data);
        result.extend_from_slice(b"\r\n");
    }
    result.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    result
}

async fn post(
    client: &reqwest::Client,
    base: &str,
    path: &str,
    fields: &[(&str, Option<&str>, &[u8])],
) -> reqwest::Response {
    client
        .post(format!("{base}{path}"))
        .header("accept", "application/json")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(multipart(fields))
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn validated_and_parsed_uploads_use_the_actual_multipart_field() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure(root.path().into())
        .with_config(|root, _| {
            Ok([
            ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
            ("filesystems".into(), json!({
                "default":"local", "disks":{"local":{"driver":"local","root":root.join("uploads")}},
            })),
        ].into())
        })
        .with_routing(Routing::default().api(|| {
            Route::post("/upload", save)?;
            Route::post("/parse", parse)?;
            Ok(())
        }))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let listener = tokio::spawn(async move {
        let service = transport.with_state(Arc::new(kernel)).into_make_service();
        axum::serve(listener, service).await.unwrap();
    });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let required = [
        ("name", None, b"Ada".as_slice()),
        ("avatar", Some("avatar.bin"), b"avatar content"),
        ("photos[]", Some("one.bin"), b"first"),
        ("photos[]", Some("two.bin"), b"second"),
    ];
    let document_with_resume = [
        required.as_slice(),
        &[("document", Some("resume.pdf"), b"a fixture".as_slice())],
    ]
    .concat();
    for (path, fields, alias, status) in [
        (
            "/api/upload",
            required.as_slice(),
            Value::Null,
            StatusCode::CREATED,
        ),
        (
            "/api/upload",
            document_with_resume.as_slice(),
            json!("resume.pdf"),
            StatusCode::CREATED,
        ),
        (
            "/api/parse",
            document_with_resume.as_slice(),
            json!("resume.pdf"),
            StatusCode::OK,
        ),
    ] {
        let response = post(&client, &base, path, fields).await;
        assert_eq!(response.status(), status);
        let body = response.json::<Value>().await.unwrap();
        assert_eq!(
            body,
            json!({"name":"Ada","avatar":"avatar.bin","size":14,
            "photos":["one.bin","two.bin"], "resume":alias})
        );
    }
    assert_eq!(
        std::fs::read(root.path().join("uploads/validated/avatar.bin")).unwrap(),
        b"avatar content"
    );

    let invalid_name = &document_with_resume[1..];
    let response = post(&client, &base, "/api/upload", invalid_name).await;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = response.json::<Value>().await.unwrap();
    assert_eq!(
        body["errors"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["name"]
    );

    let oversized = vec![0_u8; 1025];
    let mut fields = required;
    fields[1].2 = &oversized;
    let response = post(&client, &base, "/api/upload", &fields).await;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(response.json::<Value>().await.unwrap()["errors"]["avatar"].is_array());

    let mut fields = document_with_resume;
    fields.last_mut().unwrap().1 = None;
    fields.last_mut().unwrap().2 = b"0";
    let response = post(&client, &base, "/api/upload", &fields).await;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = response.json::<Value>().await.unwrap();
    assert!(body["errors"]["document"].is_array(), "{body}");

    let response = client
        .post(format!("{base}/api/upload"))
        .json(&json!({"name":"Ada","avatar":{"$uploaded_file":0},"photos":[0]}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(response.json::<Value>().await.unwrap()["errors"]["avatar"].is_array());

    listener.abort();
    assert!(listener.await.unwrap_err().is_cancelled());
}
