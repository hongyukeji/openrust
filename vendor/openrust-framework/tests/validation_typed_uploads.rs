use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::http::Kernel as _,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Request, Response, StatusCode, UploadedFile},
    support::facades::Route,
    validation::{Rule, RuleSet, Rules, Valid, Validate, ValidationError, rules::File},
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
        .store_as("validated", "avatar.bin")
        .disk("local")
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

async fn start_app(root: &Path) -> (reqwest::Client, String, tokio::task::JoinHandle<()>) {
    let app = Application::configure(root.into())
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
            Route::post("/file-rules", save_with_file_rules)?;
            Route::post("/keyed-files", check_keyed_files)?;
            Route::post("/standalone-files", validate_parsed_files)?;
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
    (client, base, listener)
}

#[tokio::test]
async fn validated_and_parsed_uploads_use_the_actual_multipart_field() {
    let root = tempfile::tempdir().unwrap();
    let (client, base, listener) = start_app(root.path()).await;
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

#[openrust::input]
#[validate(anyone)]
struct PostFiles {
    #[validate(required, file, image)]
    avatar: UploadedFile,
    #[serde(alias = "resume")]
    #[validate(mimes("APPLICATION/PDF", "JePg", "image/*"))]
    attachment: Option<UploadedFile>,
    #[validate(extensions("csv"))]
    contacts: UploadedFile,
    #[validate(required, min_items(1), min_kilobytes(1), max_kilobytes(1))]
    photos: Vec<UploadedFile>,
}

async fn save_with_file_rules(Valid(input): Valid<PostFiles>) -> Result<Response, HttpError> {
    Response::json(
        StatusCode::OK,
        json!({
            "avatar": input.avatar.get_client_original_name(),
            "attachment": input.attachment.is_some(),
            "contacts": input.contacts.get_size(),
            "photos": input.photos.len(),
        }),
    )
}

fn check_keyed_files(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = Rules::new().field(
            "files",
            [
                Rule::required(),
                Rule::uploaded_file(),
                Rule::mimes(["PDF", "image/*"]),
                Rule::extensions(["bin"]),
                Rule::max_kilobytes(1),
            ],
        );
        let rules = RuleSet::try_from(rules)?;
        request
            .validate_with(
                rules,
                [(
                    "files.max_kilobytes".into(),
                    "Each attachment must fit in :max KB.".into(),
                )]
                .into(),
                Default::default(),
            )
            .await?;
        Response::json(StatusCode::OK, json!({"verified": true}))
    })
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\x00\x10JFIF\x00";
const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n";

#[tokio::test]
async fn declared_file_rules_check_the_content_name_and_every_file_size() {
    let root = tempfile::tempdir().unwrap();
    let (client, base, listener) = start_app(root.path()).await;
    let exact = vec![0; 1024];
    let small = vec![0; 1023];
    let large = vec![0; 1025];
    let fields = [
        ("avatar", Some("preview.dat"), PNG),
        ("contacts", Some("people.CSV"), b"name\nAda".as_slice()),
        ("photos[]", Some("first.bin"), exact.as_slice()),
        ("photos[]", Some("second.bin"), exact.as_slice()),
        ("resume", Some("unknown.txt"), PDF),
    ];
    for fields in [&fields[..4], &fields] {
        let response = post(&client, &base, "/api/file-rules", fields).await;
        let status = response.status();
        let body = response.json::<Value>().await.unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["photos"], 2);
        assert_eq!(body["attachment"], fields.len() == 5);
    }
    let mut jpeg = fields;
    jpeg[4].2 = JPEG;
    let response = post(&client, &base, "/api/file-rules", &jpeg).await;
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "{}",
        response.text().await.unwrap()
    );

    for (index, name, bytes, error) in [
        (0, "renamed.png", b"text".as_slice(), "avatar"),
        (
            0,
            "graphic.svg",
            b"<svg xmlns='http://www.w3.org/2000/svg'/>".as_slice(),
            "avatar",
        ),
        (1, "people.txt", b"name\nAda".as_slice(), "contacts"),
        (3, "second.bin", small.as_slice(), "photos"),
        (3, "second.bin", large.as_slice(), "photos"),
        (4, "disguised.pdf", b"text".as_slice(), "resume"),
    ] {
        let mut invalid = fields;
        invalid[index].1 = Some(name);
        invalid[index].2 = bytes;
        let response = post(&client, &base, "/api/file-rules", &invalid).await;
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let document = response.json::<Value>().await.unwrap();
        assert!(document["errors"][error].is_array(), "{document}");
    }
    listener.abort();
    assert!(listener.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn programmatic_rules_reject_empty_mixed_or_wrong_format_keyed_files() {
    let root = tempfile::tempdir().unwrap();
    let (client, base, listener) = start_app(root.path()).await;
    let fields = [
        ("files[preview]", Some("PHOTO.BIN"), PNG),
        ("files[document]", Some("cv.bin"), PDF),
    ];
    let response = post(&client, &base, "/api/keyed-files", &fields).await;
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "{}",
        response.text().await.unwrap()
    );
    let mut large = PNG.to_vec();
    large.resize(1025, 0);
    for (case, fields) in [
        vec![],
        vec![fields[0], ("files[document]", None, b"text".as_slice())],
        vec![
            fields[0],
            ("files[document]", Some("cv.bin"), b"col1,col2".as_slice()),
        ],
        vec![fields[0], ("files[document]", Some("cv.csv"), PDF)],
        vec![
            fields[0],
            ("files[document]", Some("cv.bin"), large.as_slice()),
        ],
    ]
    .into_iter()
    .enumerate()
    {
        let response = post(&client, &base, "/api/keyed-files", &fields).await;
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = response.json::<Value>().await.unwrap();
        assert!(body["errors"]["files"].is_array(), "{body}");
        if case == 4 {
            assert_eq!(
                body["errors"]["files"][0],
                "Each attachment must fit in 1 KB."
            );
        }
    }
    listener.abort();
    assert!(listener.await.unwrap_err().is_cancelled());
}

fn validate_parsed_files(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let report: PostFiles = request.parse().await?;
        report.validate().await?;
        Response::json(StatusCode::OK, json!({"verified": true}))
    })
}

#[openrust::input]
struct AttachmentGroup {
    #[validate(file, image)]
    cover: Option<Box<UploadedFile>>,
    #[validate(required, file, extensions("txt"))]
    entries: Vec<UploadedFile>,
}

#[openrust::input]
struct OfflineAttachments {
    lists: Vec<AttachmentGroup>,
    keyed: BTreeMap<String, AttachmentGroup>,
}

fn fixture_file(name: &str, content: &'static [u8]) -> UploadedFile {
    UploadedFile::from_bytes(name.into(), None, axum::body::Bytes::from_static(content))
}

#[tokio::test]
async fn standalone_validation_reads_files_from_constructed_nested_values() {
    let group = |cover| AttachmentGroup {
        cover,
        entries: vec![fixture_file("index.txt", b"entry")],
    };
    let mut work = OfflineAttachments {
        lists: vec![
            group(None),
            group(Some(Box::new(fixture_file("cover.bin", PNG)))),
        ],
        keyed: [("release.1".to_owned(), group(None))].into(),
    };
    work.validate().await.unwrap();
    work.lists[1].cover = Some(Box::new(fixture_file("cover.png", b"not an image")));
    work.keyed
        .get_mut("release.1")
        .unwrap()
        .entries
        .push(fixture_file("damage.csv", b"text"));
    let ValidationError::Invalid(error) = work.validate().await.unwrap_err() else {
        panic!("expected rules to reject invalid files")
    };
    assert!(error.errors().has("lists.1.cover"));
    assert!(error.errors().has("keyed.release.1.entries"));
    assert!(!error.errors().has("lists.0.cover"));
}

#[tokio::test]
async fn parsed_multipart_values_validate_independently_in_the_http_consumer() {
    let root = tempfile::tempdir().unwrap();
    let (client, base, listener) = start_app(root.path()).await;
    let exact = vec![0; 1024];
    let mut fields = [
        ("avatar", Some("photo.bin"), PNG),
        ("contacts", Some("contacts.csv"), b"name\nAda".as_slice()),
        ("photos[]", Some("photo.bin"), exact.as_slice()),
    ];
    let response = post(&client, &base, "/api/standalone-files", &fields).await;
    let status = response.status();
    let body = response.json::<Value>().await.unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({"verified": true}));
    fields[0].2 = b"text";
    let response = post(&client, &base, "/api/standalone-files", &fields).await;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = response.json::<Value>().await.unwrap();
    assert_eq!(
        body["errors"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["avatar"]
    );
    listener.abort();
    assert!(listener.await.unwrap_err().is_cancelled());
}
