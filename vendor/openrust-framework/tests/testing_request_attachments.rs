use openrust::{
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    http::{
        HttpError, HttpFuture, Json, Request, Response, StatusCode, UploadedFile,
        client::Attachment,
    },
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
    validation::Valid,
};
use serde_json::{Value, json};

fn inspect(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let avatar = request
            .file("avatar")
            .await?
            .ok_or(HttpError::InvalidRequest)?;
        let note = request
            .file("files.0")
            .await?
            .ok_or(HttpError::InvalidRequest)?;
        let document = request
            .file("files.1")
            .await?
            .ok_or(HttpError::InvalidRequest)?;
        Response::json(
            StatusCode::OK,
            json!({
                "title":request.input(Some("title")).await?,
                "method":request.method().as_str(),
                "avatar": {"name":avatar.get_client_original_name(),"type":avatar.get_client_mime_type(),"detected":avatar.extension()},
                "files":[
                    {"name":note.get_client_original_name(),"type":note.get_client_mime_type(),"size":note.get_size()},
                    {"name":document.get_client_original_name(),"type":document.get_client_mime_type(),"body":document.get().as_ref()},
                ],
            }),
        )
    })
}

#[openrust::input]
#[validate(anyone)]
struct AvatarForm {
    #[validate(required, image, max_kilobytes(1))]
    avatar: UploadedFile,
}

async fn validate_avatar(Valid(form): Valid<AvatarForm>) -> Json<Value> {
    Json(json!({"size": form.avatar.get_size(), "type": form.avatar.extension()}))
}

fn fixture() -> TestApp {
    let fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"locale":"en","key":"a".repeat(32),"url":"https://example.test"}),
                    ),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_routing(Routing::default().web(|router: &mut Router| {
                router.post("/upload/inspect", inspect)?;
                router.post("/upload/preserve", || {
                    Response::empty(StatusCode::TEMPORARY_REDIRECT)
                        .header(http::header::LOCATION, "/upload/inspect".parse().unwrap())
                })?;
                router.post("/upload/avatar", validate_avatar)?;
                Ok(())
            }))
    })
    .unwrap();
    std::fs::write(fixture.app().base_path().join("fixture.bin"), b"root\0file").unwrap();
    fixture
}

#[tokio::test]
async fn multipart_uploads_use_real_files_fields_and_preserve_the_request_on_redirect() {
    let fixture = fixture();
    let request = fixture
        .app()
        .post("/upload/preserve")
        .form([("title", "Ada & Lin")])
        .attach("avatar", Attachment::fake_image("avatar.png", 2, 3))
        .attach("files[]", Attachment::fake("one.txt", 1))
        .attach(
            "files[]",
            Attachment::from_path("fixture.bin")
                .named("报告.bin")
                .mime("application/octet-stream"),
        )
        .follow_redirects();
    let variant = request.clone().form([("title", "Other title")]);
    let (response, variant) = tokio::join!(request.send(), variant.send());
    variant
        .unwrap()
        .assert_ok()
        .assert_json_path("title", &json!("Other title"))
        .assert_json_path("avatar.detected", &json!("png"))
        .assert_json_path("files.1.body", &json!(b"root\0file".as_slice()));
    response
        .unwrap()
        .assert_ok()
        .assert_json_path("title", &json!("Ada & Lin"))
        .assert_json_path("method", &json!("POST"))
        .assert_json_path("avatar.name", &json!("avatar.png"))
        .assert_json_path("avatar.type", &json!("image/png"))
        .assert_json_path("avatar.detected", &json!("png"))
        .assert_json_path("files.0.size", &json!(1024))
        .assert_json_path("files.1.name", &json!("报告.bin"))
        .assert_json_path("files.1.type", &json!("application/octet-stream"))
        .assert_json_path("files.1.body", &json!(b"root\0file".as_slice()));
}

#[tokio::test]
async fn attached_files_exercise_typed_validation_and_report_preparation_errors() {
    let fixture = fixture();
    let app = fixture.app();
    app.post("/upload/avatar")
        .attach("avatar", Attachment::fake_image("avatar.png", 2, 3))
        .await
        .assert_ok()
        .assert_json_path("type", &json!("png"));
    app.post("/upload/avatar")
        .header("accept", "application/json")
        .attach(
            "avatar",
            Attachment::from_data(vec![7; 2048], "pretend.png").mime("image/png"),
        )
        .await
        .assert_status(422)
        .assert_json_validation_errors(&["avatar"]);
    for request in [
        app.post("/upload/avatar")
            .attach("avatar", Attachment::from_path("missing.png")),
        app.post("/upload/avatar")
            .attach("avatar", Attachment::from_path(".")),
        app.post("/upload/avatar")
            .body("raw")
            .attach("avatar", Attachment::fake("fake.txt", 1)),
        app.post("/upload/avatar")
            .json(json!({"avatar":"not a file"}))
            .attach("avatar", Attachment::fake("fake.txt", 1)),
        app.post("/upload/avatar")
            .attach("avatar\r\n", Attachment::fake("fake.txt", 1)),
        app.post("/upload/avatar")
            .attach("avatar", Attachment::fake("fake\n.txt", 1)),
    ] {
        assert!(request.send().await.is_err());
    }
}
