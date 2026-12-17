use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::http::Kernel as _,
    database::DatabaseManager,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Json, Request, StatusCode, UploadedFile, abort},
    routing::Router,
    support::facades::Db,
    testing::TestApp,
    validation::{
        Field, InputValue, Message, Rule, RuleError, RuleSet, Rules, Valid, Validate,
        ValidationRule,
    },
};
use serde_json::{Value, json};

pub struct Slug;

impl ValidationRule for Slug {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        match field.value.and_then(|value| value.as_str()) {
            Some(value) if value.chars().all(|c| c.is_ascii_lowercase() || c == '-') => Ok(()),
            _ => Err(field.reject("The :attribute field must be a slug.")),
        }
    }
}

struct Reserved;

impl ValidationRule for Reserved {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        if field
            .value
            .and_then(|value| value.as_str())
            .is_some_and(|text| text.eq_ignore_ascii_case("fixed"))
        {
            return Err(RuleError::invalid("Reserved token :attribute / :position."));
        }
        Ok(())
    }
}

struct PostalCode(&'static str);

impl PostalCode {
    fn new(prefix: &'static str) -> Self {
        Self(prefix)
    }
}

impl ValidationRule for PostalCode {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let country = field
            .get("nation")
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        let region = field
            .input
            .get("region")
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        if region == "north"
            && country == "CA"
            && field
                .value
                .and_then(|value| value.as_str())
                .is_some_and(|text| text.starts_with(self.0))
        {
            return Ok(());
        }
        Err(field.reject(
            Message::new("Invalid :attribute for :country.")
                .with("country", country)
                .with("region", region)
                .with("field_label", field.label())
                .with("country_label", field.other_label("nation")),
        ))
    }
}

struct Confirmed;

impl ValidationRule for Confirmed {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        if field.value.and_then(|value| value.as_bool()) == Some(true) {
            return Ok(());
        }
        Err(field.reject("The :attribute field needs approval."))
    }

    fn implicit(&self) -> bool {
        true
    }
}

struct NamedUpload;

impl ValidationRule for NamedUpload {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let file = field.value.and_then(|value| value.as_file());
        let looked_up = field
            .input
            .get(field.name)
            .and_then(|value| value.as_file());
        let submitted = field.submitted_value().and_then(InputValue::as_file);
        if let (Some(file), Some(looked_up), Some(submitted)) = (file, looked_up, submitted)
            && std::ptr::eq(file, looked_up)
            && file.get_client_original_name() == "approved.txt"
            && submitted.get_client_original_name() == file.get_client_original_name()
        {
            return Ok(());
        }
        Err(field.reject("Choose an approved file for :attribute."))
    }
}

struct AllowedDomain;

impl ValidationRule for AllowedDomain {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let Some((_, domain)) = field
            .value
            .and_then(|value| value.as_str()?.rsplit_once('@'))
        else {
            return Ok(());
        };
        if domain == "unavailable.example" {
            let mut headers = http::HeaderMap::new();
            headers.insert(
                http::header::RETRY_AFTER,
                http::HeaderValue::from_static("10"),
            );
            return Err(abort(
                StatusCode::SERVICE_UNAVAILABLE,
                "Domain service unavailable.",
                headers,
            )
            .into());
        }
        if domain == "too-large.example" {
            return Err(openrust::validation::ValidationError::LimitsExceeded.into());
        }
        let blocked = Db::table("native_rule_domains")?
            .r#where("domain", "=", domain)
            .exists()
            .await?;
        if blocked {
            return Err(field.reject("The :attribute domain is blocked."));
        }
        Ok(())
    }
}

#[openrust::input]
#[validate(anyone)]
struct StoreArticle {
    #[validate(required, max_length(100), Slug, Reserved.message("Cannot override :attribute."))]
    slug: String,
}

async fn article(Valid(input): Valid<StoreArticle>) -> Json<Value> {
    Json(json!({"slug":input.slug}))
}

struct SlugLength<const MIN: usize, const MAX: usize>;

trait RuleFactory {
    fn rule() -> Slug;
}

impl RuleFactory for Slug {
    fn rule() -> Slug {
        Slug
    }
}

impl<const MIN: usize, const MAX: usize> ValidationRule for SlugLength<MIN, MAX> {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let count = field
            .value
            .and_then(|value| value.as_str())
            .map_or(0, |text| text.len());
        if (MIN..=MAX).contains(&count) {
            return Ok(());
        }
        Err(field.reject(
            Message::new(":attribute needs :min to :max characters.")
                .with("min", MIN)
                .with("max", MAX),
        ))
    }
}

#[openrust::input]
#[validate(anyone)]
struct SlugBatch {
    #[validate(
        bail,
        required,
        <Slug as RuleFactory>::rule(),
        SlugLength::<2, 8>.message("Choose :min to :max characters for :attribute.")
    )]
    slug: String,
    #[validate(each({
        const CHECK: Slug = Slug;
        CHECK
    }).label("tag"))]
    tags: Vec<String>,
}

async fn syntax(Valid(input): Valid<SlugBatch>) -> Json<Value> {
    Json(json!({"slug":input.slug,"tags":input.tags}))
}

#[openrust::input]
struct Address {
    #[serde(alias = "nation")]
    #[validate(label = "destination country")]
    country: String,
    #[validate(
        label = "postal code",
        PostalCode::new("A").message(":position :attribute: :country / :region (:field_label, :country_label)")
    )]
    postal_code: String,
}

#[openrust::input]
#[validate(anyone)]
struct Shipment {
    region: String,
    addresses: Vec<Address>,
    #[validate(Confirmed)]
    approved: Option<bool>,
}

async fn shipment(Valid(input): Valid<Shipment>) -> Json<Value> {
    Json(json!({"region":input.region,"approved":input.approved,"addresses":input.addresses.len()}))
}

#[openrust::input]
#[validate(anyone)]
struct Attachment {
    #[validate(NamedUpload)]
    file: UploadedFile,
}

async fn upload(Valid(input): Valid<Attachment>) -> Json<Value> {
    Json(json!({"name":input.file.get_client_original_name()}))
}

struct AttachmentLayout;

impl ValidationRule for AttachmentLayout {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let names = field.input.array("documents").map(|items| {
            items
                .filter_map(InputValue::as_file)
                .map(UploadedFile::get_client_original_name)
                .collect::<Vec<_>>()
        });
        let receipt = field.input.object("proofs").and_then(|mut fields| {
            fields.find(|(name, value)| *name == "proof.pdf" && value.is_file())
        });
        let from_path = field
            .input
            .get(r"receipts.proof\.pdf")
            .and_then(InputValue::as_file);
        let valid_receipt = receipt
            .and_then(|(_, value)| value.as_file())
            .zip(from_path)
            .is_some_and(|(file, from_path)| std::ptr::eq(file, from_path));
        let literal_receipt = field
            .input
            .get("proofs")
            .and_then(|proofs| proofs.get("proof.pdf"))
            .and_then(InputValue::as_file)
            .zip(from_path)
            .is_some_and(|(file, from_path)| std::ptr::eq(file, from_path));
        let indexed_files = field.value.is_some_and(|files| {
            files.at(2).is_none()
                && files
                    .at(1)
                    .and_then(InputValue::as_file)
                    .map(UploadedFile::get_client_original_name)
                    == Some("second.txt")
        });
        let flags = field
            .input
            .get("about")
            .filter(|value| value.is_object())
            .and_then(InputValue::as_object);
        let pages = field
            .input
            .get("about.pageCount")
            .filter(|value| value.is_number())
            .and_then(InputValue::as_number);
        let enabled = field
            .input
            .get("about.enabled")
            .is_some_and(|value| value.is_bool() && value.as_bool() == Some(true));
        let source = field
            .input
            .get("about.source")
            .is_some_and(|value| value.is_string() && value.as_str() == Some("client"));
        let has_root = field
            .input
            .fields()
            .is_some_and(|mut root| root.any(|(key, value)| key == "files" && value.is_array()));
        let array_count = field.value.and_then(InputValue::as_array).map(<[_]>::len);
        let submitted = field.input.submitted();
        let submitted_names = submitted.array("documents").map(|items| {
            items
                .filter_map(InputValue::as_file)
                .map(UploadedFile::get_client_original_name)
                .collect::<Vec<_>>()
        });
        if names.as_deref() == Some(&["first.txt", "second.txt"])
            && submitted_names == names
            && submitted.get("files").is_none()
            && submitted
                .get("about.pageCount")
                .and_then(InputValue::as_str)
                == Some("2")
            && submitted.get("about.enabled").and_then(InputValue::as_str) == Some("on")
            && submitted
                .get(r"proofs.proof\.pdf")
                .is_some_and(InputValue::is_file)
            && field
                .submitted_value()
                .and_then(InputValue::as_array)
                .map(<[_]>::len)
                == Some(2)
            && valid_receipt
            && literal_receipt
            && indexed_files
            && flags
                .and_then(|flags| flags.get("enabled"))
                .and_then(Value::as_bool)
                == Some(true)
            && pages.and_then(serde_json::Number::as_u64) == Some(2)
            && enabled
            && source
            && has_root
            && array_count == Some(2)
        {
            return Ok(());
        }
        Err(field.reject("The attachment layout is invalid."))
    }
}

#[openrust::input]
struct AttachmentMetadata {
    enabled: bool,
    #[serde(alias = "pageCount")]
    pages: u32,
    source: String,
}

#[openrust::input]
#[validate(anyone)]
struct Attachments {
    #[serde(alias = "documents")]
    #[validate(AttachmentLayout)]
    files: Vec<UploadedFile>,
    #[serde(alias = "proofs")]
    receipts: std::collections::BTreeMap<String, UploadedFile>,
    #[serde(alias = "about")]
    metadata: AttachmentMetadata,
}

async fn upload_group(Valid(input): Valid<Attachments>) -> Json<Value> {
    Json(
        json!({"files":input.files.len(),"receipts":input.receipts.len(),"pages":input.metadata.pages}),
    )
}

struct SubmittedContact;

impl ValidationRule for SubmittedContact {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        if field.value.and_then(InputValue::as_str) == Some("wholesale")
            && field.submitted_value().and_then(InputValue::as_str) == Some("WHOLESALE")
            && field
                .input
                .get(r"account\.kind")
                .and_then(InputValue::as_str)
                == Some("wholesale")
            && field
                .input
                .submitted()
                .get(r"account\.kind")
                .and_then(InputValue::as_str)
                == Some("WHOLESALE")
            && field.input.submitted().get("contact").is_none()
        {
            return Ok(());
        }
        Err(field.reject("Submit an uppercase account kind."))
    }
}

#[openrust::input]
#[validate(anyone)]
struct Contact {
    #[serde(alias = "account.kind")]
    #[transform(lowercase)]
    #[validate(SubmittedContact)]
    contact: String,
}

async fn contact(Valid(input): Valid<Contact>) -> String {
    input.contact
}

#[openrust::input]
#[validate(anyone)]
struct Subscriber {
    #[validate(bail, required, email, AllowedDomain)]
    email: String,
}

async fn subscriber(Valid(input): Valid<Subscriber>) -> Json<Value> {
    Json(json!({"email":input.email}))
}

struct RequestRegion;

impl ValidationRule for RequestRegion {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let request = field.request("request_region")?;
        let region = request
            .headers()
            .get("x-region")
            .and_then(|value| value.to_str().ok());
        if region.is_some() && field.value.and_then(|value| value.as_str()) == region {
            Ok(())
        } else {
            Err(field.reject("The region does not match this request."))
        }
    }
}

#[openrust::input]
#[validate(anyone)]
struct RegionalInput {
    #[validate(RequestRegion)]
    region: String,
}

async fn typed_region(Valid(input): Valid<RegionalInput>) -> Json<Value> {
    Json(json!({"region":input.region}))
}

fn raw_region(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let input = request
            .validate(
                RuleSet::new().field("region", [Rule::required(), Rule::custom(RequestRegion)])?,
            )
            .await?;
        Ok(Json(input.into_value()))
    })
}

struct ExactAmounts {
    submitted_name: &'static str,
    related_amount: &'static str,
}

impl ValidationRule for ExactAmounts {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let spelling = |value: Option<InputValue<'_>>| {
            value
                .and_then(InputValue::as_exact_number)
                .map(|number| number.as_str().to_owned())
        };
        let related = field.input.get("entries.0.amount");
        for input in [field.input, field.input.submitted()] {
            let entries = input.get("entries");
            let indexed = entries
                .and_then(|items| items.at(0))
                .and_then(|entry| entry.get("amount"));
            let iterated = entries
                .and_then(InputValue::array)
                .and_then(|mut entries| entries.next())
                .and_then(InputValue::object)
                .and_then(|mut fields| fields.find(|(name, _)| *name == "amount"))
                .map(|(_, value)| value);
            if [indexed, iterated]
                .into_iter()
                .any(|value| spelling(value).as_deref() != Some(self.related_amount))
            {
                return Err(field.reject("The nested number spelling is invalid."));
            }
        }
        let nested = field
            .input
            .object("entries.0")
            .and_then(|mut items| items.find(|(key, _)| *key == "amount"))
            .map(|(_, value)| value);
        if spelling(field.value).as_deref() == Some("12.000")
            && spelling(field.submitted_value()).as_deref() == Some("12.000")
            && spelling(field.input.submitted().get(self.submitted_name)).as_deref()
                == Some("12.000")
            && [related, nested]
                .iter()
                .all(|value| spelling(*value).as_deref() == Some(self.related_amount))
            && related.is_some_and(|value| value.is_number() && value.as_str().is_none())
        {
            Ok(())
        } else {
            Err(field.reject("The request number spelling is invalid."))
        }
    }
}

#[openrust::input]
struct AmountEntry {
    amount: f64,
}

#[openrust::input]
#[validate(anyone)]
struct Amounts {
    #[serde(alias = "reported.total")]
    #[validate(ExactAmounts { submitted_name: r"reported\.total", related_amount: "2.50e1" })]
    total: f64,
    entries: Vec<AmountEntry>,
}

async fn typed_amounts(Valid(input): Valid<Amounts>) -> Json<Value> {
    Json(json!({"total": input.total, "amount": input.entries[0].amount}))
}

fn raw_amounts(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        request
            .validate(RuleSet::new().field(
                "total",
                [Rule::custom(ExactAmounts {
                    submitted_name: "total",
                    related_amount: "1e400",
                })],
            )?)
            .await?;
        Ok(Json(json!({"validated": true})))
    })
}

fn configure(
    app: openrust::foundation::configuration::ApplicationBuilder,
) -> openrust::foundation::configuration::ApplicationBuilder {
    app.with_config(|base, _| {
        let connection = if let Ok(url) = std::env::var("TEST_MYSQL_URL") {
            json!({"driver":"mysql","url":url})
        } else if let Ok(url) = std::env::var("TEST_POSTGRES_URL") {
            json!({"driver":"postgres","url":url})
        } else {
            assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
            assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
            json!({"driver":"sqlite","database":base.join("custom.sqlite")})
        };
        Ok([
            ("app".into(), json!({"locale":"en","supported_locales":[]})),
            (
                "database".into(),
                json!({"default":"fixture","connections":{"fixture":connection}}),
            ),
        ]
        .into())
    })
    .with_route_files(Routing::default().api(|router: &mut Router| {
        router.post("/article", article);
        router.post("/syntax", syntax);
        router.post("/shipment", shipment);
        router.post("/upload", upload);
        router.post("/upload-group", upload_group);
        router.post("/contact", contact);
        router.post("/subscriber", subscriber);
        router.post("/typed-region", typed_region);
        router.post("/raw-region", raw_region);
        router.post("/typed-amounts", typed_amounts);
        router.post("/raw-amounts", raw_amounts);
        Ok(())
    }))
}

#[tokio::test]
async fn field_rules_run_over_http_and_reuse_the_validator() {
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("custom.sqlite")).unwrap();
    let mut app = configure(Application::configure_at(root.path().into())).create();
    app.boot().await.unwrap();
    let connection = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api", listener.local_addr().unwrap());
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let post = |path| {
        client
            .post(format!("{url}/{path}"))
            .header("accept", "application/json")
    };
    for (path, submitted, status) in [
        (
            "typed-amounts",
            r#"{"reported.total":12.000,"entries":[{"amount":2.50e1}]}"#,
            200,
        ),
        (
            "raw-amounts",
            r#"{"total":12.000,"entries":[{"amount":1e400}]}"#,
            200,
        ),
        (
            "raw-amounts",
            r#"{"total":12.000,"entries":[{"amount":"1e400"}]}"#,
            422,
        ),
    ] {
        let response = post(path)
            .header("content-type", "application/json")
            .body(submitted)
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status().as_u16(),
            status,
            "{}",
            response.text().await.unwrap()
        );
    }
    for path in ["typed-region", "raw-region"] {
        for (header, status) in [("north", 200), ("south", 422)] {
            let response = post(path)
                .header("x-region", header)
                .json(&json!({"region":"north"}))
                .send()
                .await
                .unwrap();
            assert_eq!(response.status().as_u16(), status);
            if status == 422 {
                assert_eq!(
                    response.json::<Value>().await.unwrap()["errors"]["region"][0],
                    "The region does not match this request."
                );
            }
        }
    }
    for (path, input, status, field, message) in [
        ("article", json!({"slug":"test-slug"}), 200, "", ""),
        (
            "article",
            json!({"slug":"Test Slug"}),
            422,
            "slug",
            "The slug field must be a slug.",
        ),
        (
            "shipment",
            json!({"region":"north","addresses":[{"nation":"CA","postal_code":"A123"}],"approved":true}),
            200,
            "",
            "",
        ),
        (
            "shipment",
            json!({"region":"north","addresses":[{"nation":"CA","postal_code":"A123"},{"nation":"US","postal_code":"12345"}],"approved":true}),
            422,
            "addresses.1.postal_code",
            "2 postal code: US / north (postal code, destination country)",
        ),
        (
            "shipment",
            json!({"region":"north","addresses":[]}),
            422,
            "approved",
            "The approved field needs approval.",
        ),
        ("subscriber", json!({"email":"invalid"}), 422, "email", ""),
        (
            "subscriber",
            json!({"email":"reader@example.org"}),
            500,
            "",
            "",
        ),
        (
            "subscriber",
            json!({"email":"reader@unavailable.example"}),
            503,
            "",
            "",
        ),
        (
            "subscriber",
            json!({"email":"reader@too-large.example"}),
            413,
            "",
            "",
        ),
    ] {
        let response = post(path).json(&input).send().await.unwrap();
        let actual = response.status();
        if actual == StatusCode::SERVICE_UNAVAILABLE {
            assert_eq!(response.headers()[http::header::RETRY_AFTER], "10");
        }
        let body: Value = response.json().await.unwrap();
        assert_eq!(actual, status, "{path}: {body}");
        if !message.is_empty() {
            assert_eq!(body["errors"][field], json!([message]), "{path}: {body}");
        }
    }
    let literal = post("article")
        .json(&json!({"slug":"FIXED"}))
        .send()
        .await
        .unwrap();
    assert_eq!(literal.status(), 422);
    let body: Value = literal.json().await.unwrap();
    assert_eq!(
        body["errors"]["slug"],
        json!([
            "The slug field must be a slug.",
            "Reserved token :attribute / :position.",
        ])
    );
    for (input, expected, field, message) in [
        (json!({"slug":"sample","tags":["one","two"]}), 200, "", ""),
        (
            json!({"slug":"A","tags":["okay"]}),
            422,
            "slug",
            "The slug field must be a slug.",
        ),
        (
            json!({"slug":"a","tags":["okay"]}),
            422,
            "slug",
            "Choose 2 to 8 characters for slug.",
        ),
        (
            json!({"slug":"sample","tags":["okay","BAD"]}),
            422,
            "tags.1",
            "The tag field must be a slug.",
        ),
    ] {
        let result = post("syntax").json(&input).send().await.unwrap();
        let actual = result.status();
        let body: Value = result.json().await.unwrap();
        assert_eq!(actual, expected, "{body}");
        if expected == 422 {
            assert_eq!(body["errors"][field], json!([message]), "{body}");
        }
    }
    connection
        .statement(
            "CREATE TABLE native_rule_domains (domain VARCHAR(120) PRIMARY KEY)",
            &[],
        )
        .await
        .unwrap();
    connection
        .statement(
            "INSERT INTO native_rule_domains VALUES ('blocked.example')",
            &[],
        )
        .await
        .unwrap();
    for (email, status) in [("reader@blocked.example", 422), ("reader@example.org", 200)] {
        let response = post("subscriber")
            .json(&json!({"email":email}))
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            status,
            "{}",
            response.text().await.unwrap()
        );
    }
    for (name, status) in [("approved.txt", 200), ("denied.txt", 422)] {
        let form = reqwest::multipart::Form::new().part(
            "file",
            reqwest::multipart::Part::text("document").file_name(name),
        );
        let response = post("upload").multipart(form).send().await.unwrap();
        assert_eq!(
            response.status(),
            status,
            "{}",
            response.text().await.unwrap()
        );
    }
    for (second, status) in [("second.txt", 200), ("wrong.txt", 422)] {
        use reqwest::multipart::{Form, Part};
        let form = Form::new()
            .part(
                "documents[0]",
                Part::text("first body").file_name("first.txt"),
            )
            .part("documents[1]", Part::text("second body").file_name(second))
            .part(
                "proofs[proof.pdf]",
                Part::text("proof body").file_name("proof.pdf"),
            )
            .text("about[enabled]", "on")
            .text("about[pageCount]", "2")
            .text("about[source]", "client");
        let response = post("upload-group").multipart(form).send().await.unwrap();
        assert_eq!(response.status().as_u16(), status);
        let body = response.json::<Value>().await.unwrap();
        if status == 200 {
            assert_eq!(body, json!({"files":2,"receipts":1,"pages":2}));
        } else {
            assert_eq!(
                body["errors"]["documents"][0],
                "The attachment layout is invalid."
            );
        }
    }
    for (kind, status) in [("WHOLESALE", 200), ("wholesale", 422)] {
        let response = post("contact")
            .json(&json!({"account.kind":kind}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), status);
        if status == 200 {
            assert_eq!(response.text().await.unwrap(), "wholesale");
        } else {
            assert_eq!(
                response.json::<Value>().await.unwrap()["errors"]["account.kind"][0],
                "Submit an uppercase account kind."
            );
        }
    }
    let rules = Rules::new().field("slug", [Rule::nullable(), Rule::custom(Slug)]);
    assert!(
        rules
            .validate(json!({"slug":"test-slug"}).as_object().unwrap())
            .await
            .is_ok()
    );
    assert!(
        rules
            .validate(json!({"slug":"Test Slug"}).as_object().unwrap())
            .await
            .is_err()
    );
    let implicit = Rules::new().field("slug", [Rule::nullable(), Rule::custom(Confirmed)]);
    for value in [json!({}), json!({"slug":null}), json!({"slug":" "})] {
        assert!(rules.validate(value.as_object().unwrap()).await.is_ok());
        assert!(implicit.validate(value.as_object().unwrap()).await.is_err());
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    let mut cli = TestApp::create(configure).unwrap();
    let routes = cli.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(routes.stdout.contains("api/subscriber"));
}

#[tokio::test]
async fn a_request_rule_without_http_returns_an_execution_error() {
    let error = RegionalInput {
        region: "north".into(),
    }
    .validate()
    .await
    .unwrap_err();
    assert!(matches!(
        error,
        openrust::validation::ValidationError::Execution { .. }
    ));
    let mut cause: &dyn std::error::Error = &error;
    while let Some(source) = cause.source() {
        cause = source;
    }
    assert!(cause.to_string().contains("request_region"));
}
