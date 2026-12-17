use std::{
    collections::BTreeMap,
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use openrust::{
    auth::{AuthIdentifier, AuthManager},
    contracts::{auth::Authenticatable, http::Kernel as _, support::Responsable},
    database::{
        DatabaseManager, Value as SqlValue,
        eloquent::{Model, ModelMetadata, ModelState},
    },
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    routing::RouteModel,
    testing::TestApp,
    validation::{Rule, RuleSet},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};

#[openrust::input]
#[derive(Serialize)]
#[validate(anyone, form = "post")]
struct StorePost {
    #[validate(required, min_length(2))]
    title: String,
    #[validate(required)]
    count: u8,
    published: bool,
}

#[openrust::routing::debug_handler]
async fn store(Params(id): Params<u32>, Valid(post): Valid<StorePost>) -> Json<Value> {
    Json(json!({"id":id, "post": post}))
}

async fn owned_request(Params(id): Params<u32>, input: ValidRequest<StorePost>) -> Json<Value> {
    let (post, request) = input.into_parts();
    assert!(!request.is_precognitive());
    Json(json!({"id": id, "title": post.title}))
}

#[tokio::test]
async fn owned_validation_returns_the_web_session_after_dispatch() {
    use openrust::{contracts::session::Session as _, testing::MakesHttpRequests};
    let mut fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env":"testing","locale":"en","key":"a".repeat(32)}),
                    ),
                    (
                        "session".into(),
                        json!({"driver":"array","cookie":"owned_session"}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router
                    .post("/submit", |input: ValidRequest<StorePost>| async move {
                        let (post, mut request) = input.into_parts();
                        request.session_mut()?.put("title", json!(post.title))?;
                        Ok::<_, HttpError>("saved")
                    })
                    .middleware_name("precognitive");
                router.get("/read", |session: openrust::session::Session| async move {
                    session.get::<String>("title").unwrap_or_default()
                });
                Ok(())
            }))
    })
    .unwrap();
    fixture.boot().await.unwrap();
    let app = fixture.app();
    let submit = |title: &str| {
        MakesHttpRequests::post(app, "/submit")
            .header("accept", "application/json")
            .json(json!({"title":title,"count":1,"published":true}))
    };
    let saved = submit("First").await;
    saved.assert_ok().assert_session_has("title", "First");
    submit("Preview")
        .with_cookies_from(&saved)
        .header("precognition", "true")
        .await
        .assert_status(204)
        .assert_header("precognition-success", "true");
    submit("x")
        .with_cookies_from(&saved)
        .await
        .assert_status(422);
    MakesHttpRequests::get(app, "/read")
        .with_cookies_from(&saved)
        .await
        .assert_ok()
        .assert_content("First");
    let updated = submit("Second").with_cookies_from(&saved).await;
    updated.assert_ok();
    MakesHttpRequests::get(app, "/read")
        .with_cookies_from(&updated)
        .await
        .assert_ok()
        .assert_content("Second");
}

struct BorrowedReply {
    post: StorePost,
}

impl Responsable for BorrowedReply {
    async fn to_response(self, request: &mut Request) -> Result<Response, HttpError> {
        let marker = request.input(Some("marker")).await?;
        let id = request.input(Some("id")).await?;
        let guard = request.input(Some("guard")).await?;
        Response::json(
            StatusCode::OK,
            json!({"post": self.post, "marker": marker, "id": id, "guard": guard}),
        )
    }
}

fn borrow_request(
    Params(id): Params<u32>,
    auth: Inject<AuthManager>,
    mut input: BorrowedValidRequest<'_, StorePost>,
) -> HttpFuture<'_, Result<BorrowedReply, HttpError>> {
    Box::pin(async move {
        assert!(!input.request().is_precognitive());
        let marker = input.request().try_header("x-marker")?.map(str::to_owned);
        input.request_mut().merge(json!({"marker": marker})).await?;
        input.title.push('!');
        let (post, request) = input.into_parts();
        request
            .merge(json!({"id": id, "guard": auth.get_default_driver()}))
            .await?;
        Ok(BorrowedReply { post })
    })
}

fn explicit(request: &mut Request) -> HttpFuture<'_, Result<Json<StorePost>, HttpError>> {
    Box::pin(async move { Ok(Json(request.validate_input::<StorePost>().await?)) })
}

async fn via_facade() -> Result<Json<Value>, HttpError> {
    use openrust::support::facades::Request as CurrentRequest;
    let post = CurrentRequest::validate_input::<StorePost>().await?;
    let body = CurrentRequest::json_as::<Value>().await?;
    Ok(Json(json!({"post": post, "client": body["client"]})))
}

#[openrust::input]
#[serde(rename_all(serialize = "kebab-case"))]
#[serde(rename_all(deserialize = "camelCase"))]
#[validate(anyone)]
struct ContactDraft {
    #[validate(required, min_length(3))]
    display_title: String,
    #[serde(rename(serialize = "group-code-output"))]
    #[serde(default, rename(deserialize = "group.code"), alias = "group_code")]
    #[validate(required, min_length(2))]
    group_code: String,
    #[serde(default)]
    notifications_enabled: bool,
}

fn draft_reply(draft: ContactDraft) -> Json<Value> {
    Json(json!({
        "title": draft.display_title, "code": draft.group_code,
        "notify": draft.notifications_enabled
    }))
}

fn parse_draft(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move { Ok(draft_reply(request.parse().await?)) })
}

async fn parse_current_draft() -> Result<Json<Value>, HttpError> {
    use openrust::support::facades::Request as CurrentRequest;
    Ok(draft_reply(CurrentRequest::parse().await?))
}

async fn save_draft(Valid(draft): Valid<ContactDraft>) -> Json<Value> {
    draft_reply(draft)
}

#[openrust::input]
#[serde(deny_unknown_fields)]
#[validate(anyone)]
struct StrictDraft {
    title: String,
}

fn parse_strict_draft(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let draft = request.parse::<StrictDraft>().await?;
        Ok(Json(json!({"title": draft.title})))
    })
}

async fn validate_strict_draft(Valid(draft): Valid<StrictDraft>) -> Json<Value> {
    Json(json!({"title": draft.title}))
}

#[derive(Deserialize, Validate)]
struct RenameTeam {
    #[validate(required, max_length(12))]
    name: String,
}

impl ValidatesRequest for RenameTeam {
    async fn authorize(request: &mut Request) -> Result<bool, HttpError> {
        Ok(request.try_header("x-admin")? == Some("yes"))
    }

    async fn rules(&self, _: &mut Request, rules: RuleSet) -> Result<RuleSet, HttpError> {
        if self.name.starts_with("team") {
            Ok(rules.append_field("name", [Rule::max_length(5)])?)
        } else {
            Ok(rules)
        }
    }
}

async fn rename(team: Valid<RenameTeam>) -> Json<Value> {
    Json(json!({"name": team.name}))
}

#[derive(Deserialize, Validate)]
#[validate(authenticated)]
struct Profile {
    #[validate(required)]
    name: String,
}

async fn profile(input: Valid<Profile>) -> String {
    input.into_inner().name
}

#[openrust::input]
#[validate(anyone)]
struct EditProfile {
    #[validate(required, min_length(2))]
    name: Sometimes<String>,
    #[validate(max_length(10))]
    bio: Sometimes<Option<String>>,
    #[validate(email)]
    email: Option<String>,
    #[transform(lowercase)]
    contact: Sometimes<Option<String>>,
}

async fn edit(Valid(input): Valid<EditProfile>) -> Json<Value> {
    Json(json!({
        "name": input.name.present(),
        "name_missing": input.name.is_missing(),
        "bio": input.bio.present(),
        "bio_missing": input.bio.is_missing(),
        "bio_clear": input.bio.is_null(),
        "email": input.email,
        "contact": input.contact.present(),
    }))
}

struct SignedInUser;

impl Authenticatable for SignedInUser {
    fn get_auth_identifier_name(&self) -> &str {
        "id"
    }
    fn get_auth_identifier(&self) -> AuthIdentifier {
        "test-user".into()
    }
    fn get_auth_password_name(&self) -> &str {
        "password"
    }
    fn get_auth_password(&self) -> Option<&str> {
        None
    }
    fn get_remember_token(&self) -> Option<&str> {
        None
    }
    fn set_remember_token(&mut self, _: Option<String>) {}
    fn get_remember_token_name(&self) -> &str {
        "remember_token"
    }
}

struct PolicyBefore;

#[openrust::auth::policy]
impl PolicyBefore {
    fn before(_: &SignedInUser, ability: &str) -> Option<bool> {
        match ability {
            "override_allow" => Some(true),
            "override_deny" => Some(false),
            _ => None,
        }
    }

    fn override_allow(_: &SignedInUser) -> bool {
        false
    }

    async fn override_deny(user: Option<&SignedInUser>) -> Result<Access, HttpError> {
        tokio::task::yield_now().await;
        Ok(if user.is_none() {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        })
    }

    fn check_title(_: &SignedInUser, title: &str) -> Access {
        if title == "draft" {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

fn policy_before(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let allowed = request.can(PolicyBefore::override_allow, ()).await?;
        Ok(Json(json!({"allowed": allowed})))
    })
}

fn policy_before_async(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        request.authorize(PolicyBefore::override_deny, ()).await?;
        Ok(Json(json!({"allowed": true})))
    })
}

fn policy_before_fallback(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let title = request.query(Some("title")).and_then(|value| {
            value
                .and_then(|value| value.as_str().map(str::to_owned))
                .ok_or(HttpError::InvalidRequest)
        })?;
        request
            .authorize(PolicyBefore::check_title, title.as_str())
            .await?;
        Ok(Json(json!({"allowed": true})))
    })
}

struct PolicyPost {
    state: ModelState,
    checked: AtomicBool,
}

impl Model for PolicyPost {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("policy_posts").timestamps(None, None);
        &META
    }

    fn from_state(state: ModelState) -> Self {
        Self {
            state,
            checked: AtomicBool::new(false),
        }
    }

    fn state(&self) -> &ModelState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.state
    }
}

struct PostPolicy;

#[derive(Clone)]
struct PolicyLookupPost(Arc<PolicyPost>);

static IMPLICIT_POLICY_LOADS: AtomicUsize = AtomicUsize::new(0);

impl RouteModel for PolicyLookupPost {
    const PARAMETER: &'static str = "post";
    type Key = i64;

    async fn find(key: Self::Key) -> Result<Option<Self>, HttpError> {
        IMPLICIT_POLICY_LOADS.fetch_add(1, Ordering::Relaxed);
        Ok(PolicyPost::find(key)
            .await?
            .map(|post| Self(Arc::new(post))))
    }
}

impl PostPolicy {
    async fn update(user: &SignedInUser, post: &PolicyPost) -> Result<Access, HttpError> {
        tokio::task::yield_now().await;
        Ok(match post.get_attribute("owner") {
            Some(SqlValue::Text(owner)) if owner == "hidden" => Access::deny_as_not_found(),
            Some(SqlValue::Text(owner))
                if AuthIdentifier::from(owner.as_str()) == user.get_auth_identifier() =>
            {
                post.checked.store(true, Ordering::Release);
                Access::allow()
            }
            _ => Access::deny("此文章由其他用户管理。"),
        })
    }

    async fn browse(user: Option<&SignedInUser>) -> bool {
        tokio::task::yield_now().await;
        user.is_none()
    }

    async fn update_implicit(
        user: &SignedInUser,
        post: &PolicyLookupPost,
    ) -> Result<Access, HttpError> {
        Self::update(user, &post.0).await
    }

    fn compare_mixed(_: &SignedInUser, explicit: &PolicyPost, implicit: &PolicyLookupPost) -> bool {
        explicit.get_attribute("id") != implicit.0.get_attribute("id")
    }

    fn compare(_: &SignedInUser, a: &PolicyPost, b: &PolicyPost, c: &PolicyPost) -> bool {
        a.get_attribute("id") != b.get_attribute("id")
            && b.get_attribute("id") != c.get_attribute("id")
    }

    fn create(_: &SignedInUser) -> bool {
        true
    }
}

#[openrust::input]
#[validate(authorize(PostPolicy::update, route("post")))]
struct UpdateArticle {
    #[validate(required, min_length(2))]
    title: String,
}

#[openrust::input]
#[validate(authorize(PostPolicy::update_implicit, route("post")))]
struct UpdateImplicitArticle {
    #[validate(required, min_length(2))]
    title: String,
}

#[openrust::input]
#[validate(authorize(PostPolicy::compare_mixed, route("first"), route("second")))]
struct MixedArticles {
    title: String,
}

#[openrust::input]
#[validate(authorize(PostPolicy::browse))]
struct PublicArticle {
    title: String,
}

#[openrust::input]
#[validate(authorize(PostPolicy::compare, route("first"), route("second"), route("third")))]
struct CompareArticles {
    title: String,
}

async fn update_article(input: ValidRequest<UpdateArticle>) -> Json<Value> {
    let (article, request) = input.into_parts();
    let bound = request.route_model::<PolicyPost>("post").unwrap();
    Json(json!({"title": article.title, "checked": bound.checked.load(Ordering::Acquire)}))
}

async fn update_implicit_article(
    input: ValidRequest<UpdateImplicitArticle>,
) -> Result<Json<Value>, HttpError> {
    let (article, request) = input.into_parts();
    let loaded = request.model::<PolicyLookupPost>("post").await?;
    let bound = request.route_model::<PolicyLookupPost>("post").unwrap();
    assert!(Arc::ptr_eq(&loaded.0, &bound.0));
    Ok(Json(
        json!({"title": article.title, "checked": bound.0.checked.load(Ordering::Acquire)}),
    ))
}

async fn mixed_articles(Valid(input): Valid<MixedArticles>) -> Json<Value> {
    Json(json!({"title":input.title}))
}

async fn public_article(Valid(input): Valid<PublicArticle>) -> Json<Value> {
    Json(json!({"title":input.title}))
}

async fn compare_articles(Valid(input): Valid<CompareArticles>) -> Json<Value> {
    Json(json!({"title":input.title}))
}

fn can_create(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move { Ok(Json(json!(request.can(PostPolicy::create, ()).await?))) })
}

#[openrust::input]
#[validate(anyone)]
struct ErrorBudgetInput {
    values: Vec<u8>,
}

#[openrust::input]
#[validate(anyone)]
struct KeyedErrorBudgetInput {
    values: BTreeMap<String, u8>,
}

static STABLE_ITEM_READS: AtomicUsize = AtomicUsize::new(0);

#[derive(Serialize)]
#[serde(transparent)]
struct TrackedSequenceItem(u32);

impl<'de> Deserialize<'de> for TrackedSequenceItem {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        let value = u32::deserialize(input)?;
        if value == 613 {
            STABLE_ITEM_READS.fetch_add(1, Ordering::Relaxed);
        }
        Ok(Self(value))
    }
}

#[openrust::input]
#[validate(anyone)]
struct TrackedSequenceInput {
    #[serde(alias = "items")]
    values: Vec<TrackedSequenceItem>,
}

#[derive(Deserialize)]
struct FixedSequenceInput {
    values: FixedSequence,
}

#[derive(Deserialize)]
struct TicketBatch {
    tickets: Vec<TicketInput>,
}

#[derive(Deserialize)]
struct TicketInput {
    event_id: uuid::Uuid,
}

struct FixedSequence(Vec<u32>);

impl<'de> Deserialize<'de> for FixedSequence {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        struct FixedSequenceVisitor;

        impl<'de> serde::de::Visitor<'de> for FixedSequenceVisitor {
            type Value = FixedSequence;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("four unsigned integers")
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut sequence: A,
            ) -> Result<Self::Value, A::Error> {
                if let Some(actual) = sequence.size_hint()
                    && actual != 4
                {
                    return Err(serde::de::Error::invalid_length(actual, &self));
                }
                let mut values = Vec::with_capacity(4);
                while let Some(value) = sequence.next_element()? {
                    values.push(value);
                }
                if values.len() != 4 {
                    return Err(serde::de::Error::invalid_length(values.len(), &self));
                }
                Ok(FixedSequence(values))
            }
        }

        input.deserialize_seq(FixedSequenceVisitor)
    }
}

fn parse_tracked_sequence(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let values = request.parse::<TrackedSequenceInput>().await?.values;
        Ok(Json(json!(values)))
    })
}

fn decode_tracked_sequence(
    request: &mut Request,
) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let values = request.json_as::<TrackedSequenceInput>().await?.values;
        Ok(Json(json!(values)))
    })
}

fn decode_fixed_sequence(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let FixedSequenceInput { values } = request.json_as().await?;
        Ok(Json(json!(values.0)))
    })
}

fn decode_ticket_batch(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let batch = request.json_as::<TicketBatch>().await?;
        let ids: Vec<_> = batch
            .tickets
            .into_iter()
            .map(|ticket| ticket.event_id)
            .collect();
        Ok(Json(json!(ids)))
    })
}

async fn validate_error_budget(Valid(input): Valid<ErrorBudgetInput>) -> Json<Value> {
    Json(json!(input.values.len()))
}

fn parse_error_budget(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let input = request.parse::<ErrorBudgetInput>().await?;
        Ok(Json(json!(input.values.len())))
    })
}

fn parse_keyed_error_budget(
    request: &mut Request,
) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let input = request.parse::<KeyedErrorBudgetInput>().await?;
        Ok(Json(json!(input.values.len())))
    })
}

fn rule_error_budget(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let mode = request.route("mode").unwrap();
        let integer = match mode {
            "bytes" | "exclusion" => Rule::integer().message("验".repeat(90_000)),
            _ => Rule::integer(),
        };
        let mut rules = RuleSet::new().field("values.*", [integer])?;
        if mode == "exclusion" {
            rules = rules
                .field("values", [Rule::exclude()])?
                .field("name", [Rule::required()])?;
        }
        let data = openrust::validation::Data::from_request(request).await?;
        let validated = openrust::support::facades::Validator::make(data, rules)?
            .validate_request(request)
            .await?;
        Ok(Json(validated.into_value()))
    })
}

fn routes(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
    router
        .post("/posts/{id}", store)
        .middleware_name("precognitive");
    router.post("/explicit", explicit);
    router.post("/facade", via_facade);
    router.post("/parse-draft", parse_draft);
    router.post("/parse-current-draft", parse_current_draft);
    router.post("/parse-strict-draft", parse_strict_draft);
    router.post("/validate-strict-draft", validate_strict_draft);
    router.post("/validate-draft", save_draft);
    router.post("/budget/validate", validate_error_budget);
    router.post("/budget/parse", parse_error_budget);
    router.post("/budget/parse-keyed", parse_keyed_error_budget);
    router.post("/decode/tracked-sequence", parse_tracked_sequence);
    router.post("/decode/json-sequence", decode_tracked_sequence);
    router.post("/decode/fixed-sequence", decode_fixed_sequence);
    router.post("/decode/tickets", decode_ticket_batch);
    router.post("/budget/rules/{mode}", rule_error_budget);
    router
        .post("/owned/{id}", owned_request)
        .middleware_name("precognitive");
    router
        .post("/borrow/{id}", borrow_request)
        .middleware_name("precognitive");
    router.post("/teams", rename);
    router.post("/profile", profile);
    router.patch("/profile/edit", edit);
    router
        .post("/policy/{post}", update_article)
        .model::<PolicyPost>("post")?;
    router.post("/policy-implicit/{post}", update_implicit_article);
    router
        .post("/policy-mixed/{first}/{second}", mixed_articles)
        .model::<PolicyPost>("first")?;
    router.post("/policy-public", public_article);
    router.get("/policy-before", policy_before);
    router.get("/policy-before-async", policy_before_async);
    router.get("/policy-before-fallback", policy_before_fallback);
    router.post("/policy-can", can_create);
    router
        .post("/policy-compare/{first}/{second}/{third}", compare_articles)
        .model::<PolicyPost>("first")?
        .model::<PolicyPost>("second")?
        .model::<PolicyPost>("third")?;
    Ok(())
}

fn build(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|root, _| {
            Ok([
                ("app".into(), json!({"env": "testing", "locale": "en", "url": "http://localhost"})),
                ("auth".into(), json!({"defaults": {"guard": "test"}, "guards": {"test": {"driver": "typed-test"}}})),
                ("database".into(), json!({"default":"sqlite","connections":{"sqlite":{"driver":"sqlite","database":root.join("policy.sqlite")}}})),
            ].into())
        })
        .with_middleware(|middleware, _| {
            middleware.skip_trim_strings_when(|request| request.uri().path().starts_with("/api/policy"));
            middleware.convert_empty_strings_to_null(|request| request.uri().path().starts_with("/api/policy"));
        })
        .with_route_files(Routing::default().api(routes))
}

async fn post(
    address: SocketAddr,
    uri: &str,
    medium: &str,
    body: &str,
    headers: &str,
    status: u16,
) -> String {
    send(address, "POST", uri, medium, headers, body, status).await
}

async fn send(
    address: SocketAddr,
    method: &str,
    uri: &str,
    medium: &str,
    headers: &str,
    body: &str,
    status: u16,
) -> String {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let request = format!(
            "{method} {uri} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nContent-Type: {medium}\r\nContent-Length: {}\r\n{headers}Connection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut wire = String::new();
        stream.read_to_string(&mut wire).await.unwrap();
        assert!(wire.starts_with(&format!("HTTP/1.1 {status} ")), "{uri} expected {status}: {wire}");
        wire
    }).await.unwrap()
}

fn json_body(response: &str) -> Value {
    serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
}

#[tokio::test]
async fn typed_parse_skips_settled_sequence_items_and_preserves_submitted_indices() {
    use openrust::contracts::foundation::Application as _;

    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let config = kernel.get_application().config().unwrap();
    config.set("app.request_field_limit", json!(6000)).unwrap();
    config.set("server.max_input_vars", json!(6000)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let route = "/api/decode/tracked-sequence";

    STABLE_ITEM_READS.store(0, Ordering::Relaxed);
    let response = post(
        address,
        route,
        "application/json",
        r#"{"items":[613,"bad",7,"also bad"]}"#,
        "",
        422,
    )
    .await;
    let document = json_body(&response);
    let errors = document["errors"].as_object().unwrap();
    assert_eq!(errors.len(), 2);
    assert!(errors.contains_key("items.1"));
    assert!(errors.contains_key("items.3"));
    // 首读一次，恢复两个数值各尝试 null 和 0；字段诊断无需再读 613。
    assert!(STABLE_ITEM_READS.load(Ordering::Relaxed) <= 5);

    let response = post(
        address,
        route,
        "application/json",
        r#"{"items":[613,1,7,3]}"#,
        "",
        200,
    )
    .await;
    assert_eq!(json_body(&response), json!([613, 1, 7, 3]));

    // 以相反顺序提交尾部错误，合法前缀超过诊断探查次数。
    let mut sparse = (1..=5000)
        .map(|i| format!("items[{}]=1", i * 2))
        .collect::<Vec<_>>();
    sparse.push("items[10007]=bad".into());
    sparse.push("items[10003]=bad".into());
    let response = post(
        address,
        route,
        "application/x-www-form-urlencoded",
        &sparse.join("&"),
        "",
        422,
    )
    .await;
    let document = json_body(&response);
    let errors = document["errors"].as_object().unwrap();
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors.contains_key("items.10003"));
    assert!(errors.contains_key("items.10007"));

    let mut values = vec![json!(613)];
    values.extend(std::iter::repeat_n(json!("bad"), 1001));
    STABLE_ITEM_READS.store(0, Ordering::Relaxed);
    let response = post(
        address,
        route,
        "application/json",
        &json!({"items": &values}).to_string(),
        "",
        422,
    )
    .await;
    assert_eq!(
        json_body(&response)["errors"].as_object().unwrap().len(),
        1000
    );
    assert_eq!(STABLE_ITEM_READS.load(Ordering::Relaxed), 1);

    values.truncate(301);
    STABLE_ITEM_READS.store(0, Ordering::Relaxed);
    let response = post(
        address,
        "/api/decode/json-sequence",
        "application/json",
        &json!({"items": &values}).to_string(),
        "",
        422,
    )
    .await;
    let document = json_body(&response);
    let errors = document["errors"].as_object().unwrap();
    assert_eq!(errors.len(), 171);
    assert!(errors.contains_key("items.171"));
    assert!(!errors.contains_key("items.172"));
    assert_eq!(STABLE_ITEM_READS.load(Ordering::Relaxed), 171);

    let fixed_route = "/api/decode/fixed-sequence";
    let response = post(
        address,
        fixed_route,
        "application/json",
        r#"{"values":[1,"bad",3,"also bad"]}"#,
        "",
        422,
    )
    .await;
    let document = json_body(&response);
    let errors = document["errors"].as_object().unwrap();
    assert_eq!(errors.len(), 2);
    assert!(errors.contains_key("values.1"));
    assert!(errors.contains_key("values.3"));

    let response = post(
        address,
        fixed_route,
        "application/json",
        r#"{"values":[1,2,3,4]}"#,
        "",
        200,
    )
    .await;
    assert_eq!(json_body(&response), json!([1, 2, 3, 4]));
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn json_sequence_reuses_successful_placeholder_text_for_repeated_fields() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let route = "/api/decode/tickets";

    let body = json!({"tickets": vec![json!({}); 250]}).to_string();
    let response = post(address, route, "application/json", &body, "", 422).await;
    let document = json_body(&response);
    let errors = document["errors"].as_object().unwrap();
    assert_eq!(errors.len(), 250);
    for index in 0..250 {
        assert!(errors.contains_key(&format!("tickets.{index}.event_id")));
    }

    let id = "37504000-0000-4000-8000-000000000001";
    let body = json!({"tickets": [{"event_id": id}]}).to_string();
    let response = post(address, route, "application/json", &body, "", 200).await;
    assert_eq!(json_body(&response), json!([id]));
    server.abort();
}

#[tokio::test]
async fn generated_validation_errors_respect_field_and_byte_limits_over_real_tcp() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    let body = json!({"values": vec!["invalid"; 1001]}).to_string();
    for route in [
        "/api/budget/validate",
        "/api/budget/parse",
        "/api/budget/rules/fields",
    ] {
        let response = post(address, route, "application/json", &body, "", 422).await;
        let document = json_body(&response);
        let errors = document["errors"].as_object().unwrap();
        assert_eq!(errors.len(), 1000, "{route}");
        assert!(errors.contains_key("values.0"), "{route}");
        assert!(errors.contains_key("values.999"), "{route}");
        assert!(!errors.contains_key("values.1000"), "{route}");
    }

    let route = "/api/budget/rules/bytes";
    let body = r#"{"values":["invalid","invalid"]}"#;
    let response = post(address, route, "application/json", body, "", 422).await;
    let document = json_body(&response);
    let errors = document["errors"].as_object().unwrap();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors["values.0"][0].as_str().unwrap().len(), 270_000);
    post(
        address,
        route,
        "application/json",
        r#"{"values":[1,2]}"#,
        "",
        200,
    )
    .await;

    let keys = (0..400)
        .map(|index| (format!("{index:03}-{}", "a".repeat(400)), "invalid"))
        .collect::<BTreeMap<_, _>>();
    let response = post(
        address,
        "/api/budget/parse-keyed",
        "application/json",
        &json!({"values": keys}).to_string(),
        "",
        422,
    )
    .await;
    let document = json_body(&response);
    let errors = document["errors"].as_object().unwrap();
    assert!((250..400).contains(&errors.len()));
    let message_bytes = errors
        .iter()
        .map(|(key, messages)| key.len() + messages[0].as_str().unwrap().len())
        .sum::<usize>();
    assert!(message_bytes <= 256 * 1024 + 1_000);

    let response = post(
        address,
        "/api/budget/rules/exclusion",
        "application/json",
        body,
        "",
        422,
    )
    .await;
    let document = json_body(&response);
    let errors = document["errors"].as_object().unwrap();
    assert_eq!(errors.len(), 1);
    assert!(errors.contains_key("name"));
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn policy_annotations_run_before_input_validation_and_share_bound_models() {
    assert!(SignedInUser.can(PostPolicy::create, ()).await.unwrap());
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("policy.sqlite")).unwrap();
    let mut app = build(Application::configure_at(root.path().to_owned())).create();
    app.boot().await.unwrap();
    app.make::<AuthManager>()
        .await
        .unwrap()
        .via_request("typed-test", |request| {
            Box::pin(async move {
                Ok((request.try_bearer_token()? == Some("fixture"))
                    .then(|| Box::new(SignedInUser) as Box<dyn Authenticatable>))
            })
        });
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement(
        "CREATE TABLE policy_posts (id INTEGER PRIMARY KEY, owner TEXT NOT NULL)",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "INSERT INTO policy_posts VALUES (1, 'test-user'), (2, 'other'), (3, 'hidden')",
        &[],
    )
    .await
    .unwrap();

    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let media = "application/json";
    let signed_in = "Authorization: Bearer fixture\r\n";

    let body = r#"{"title":"Article"}"#;
    let accepted = post(address, "/api/policy/1", media, body, signed_in, 200).await;
    assert_eq!(
        json_body(&accepted),
        json!({"title":"Article","checked":true})
    );
    let unauthorized = post(address, "/api/policy/2", media, "{", signed_in, 403).await;
    assert_eq!(
        json_body(&unauthorized)["message"],
        "此文章由其他用户管理。"
    );
    post(address, "/api/policy/1", media, "{", "", 403).await;
    post(address, "/api/policy/1", media, "{}", signed_in, 422).await;
    post(address, "/api/policy/3", media, "{", signed_in, 404).await;
    post(address, "/api/policy/99", media, "{", signed_in, 404).await;
    for (uri, payload, auth, status) in [
        ("/api/policy-implicit/1", body, signed_in, 200),
        ("/api/policy-implicit/1", "{", "", 403),
        ("/api/policy-implicit/1", "{}", signed_in, 422),
        ("/api/policy-implicit/2", "{", signed_in, 403),
        ("/api/policy-implicit/3", "{", signed_in, 404),
        ("/api/policy-implicit/99", "{", signed_in, 404),
        ("/api/policy-mixed/1/2", body, signed_in, 200),
        ("/api/policy-mixed/1/1", "{", signed_in, 403),
    ] {
        let before = IMPLICIT_POLICY_LOADS.load(Ordering::Relaxed);
        let response = post(address, uri, media, payload, auth, status).await;
        assert_eq!(
            IMPLICIT_POLICY_LOADS.load(Ordering::Relaxed) - before,
            1,
            "{uri}"
        );
        if uri == "/api/policy-implicit/1" && status == 200 {
            assert_eq!(
                json_body(&response),
                json!({"title":"Article","checked":true})
            );
        }
    }
    post(address, "/api/policy-public", media, body, "", 200).await;
    post(address, "/api/policy-public", media, "{", signed_in, 403).await;
    post(
        address,
        "/api/policy-compare/1/2/3",
        media,
        body,
        signed_in,
        200,
    )
    .await;
    post(
        address,
        "/api/policy-compare/1/1/3",
        media,
        "{",
        signed_in,
        403,
    )
    .await;
    assert_eq!(
        json_body(&post(address, "/api/policy-can", media, "{}", "", 200).await),
        false
    );
    assert_eq!(
        json_body(&post(address, "/api/policy-can", media, "{}", signed_in, 200).await),
        true
    );
    for (path, auth, status, allowed) in [
        ("/api/policy-before", "", 200, Some(false)),
        ("/api/policy-before", signed_in, 200, Some(true)),
        ("/api/policy-before-async", "", 200, Some(true)),
        ("/api/policy-before-async", signed_in, 403, None),
        (
            "/api/policy-before-fallback?title=draft",
            signed_in,
            200,
            Some(true),
        ),
        (
            "/api/policy-before-fallback?title=other",
            signed_in,
            404,
            None,
        ),
    ] {
        let response = send(address, "GET", path, media, auth, "", status).await;
        if let Some(allowed) = allowed {
            assert_eq!(json_body(&response)["allowed"], allowed, "{path}");
        }
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    let mut artisan = TestApp::create(build).unwrap();
    let routes = artisan.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(routes.stdout.contains("api/policy/{post}"), "{routes:?}");
    assert!(
        routes.stdout.contains("api/policy-implicit/{post}"),
        "{routes:?}"
    );
}

#[tokio::test]
async fn typed_input_checks_authorization_rules_and_shape_over_real_tcp() {
    let root = tempfile::tempdir().unwrap();
    let mut app = build(Application::configure_at(root.path().to_owned())).create();
    app.boot().await.unwrap();
    app.make::<AuthManager>()
        .await
        .unwrap()
        .via_request("typed-test", |request| {
            Box::pin(async move {
                Ok((request.try_bearer_token()? == Some("fixture"))
                    .then(|| Box::new(SignedInUser) as Box<dyn Authenticatable>))
            })
        });
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let media = "application/json";

    for route in ["/api/parse-strict-draft", "/api/validate-strict-draft"] {
        let success = post(address, route, media, r#"{"title":"Draft"}"#, "", 200).await;
        assert_eq!(json_body(&success), json!({"title":"Draft"}));
        for (content_type, body) in [
            (media, r#"{"title":"Draft","admin":true,"extra":""}"#),
            (
                "application/x-www-form-urlencoded",
                "title=Draft&admin=true&extra=",
            ),
        ] {
            let errors = json_body(&post(address, route, content_type, body, "", 422).await);
            assert_eq!(
                errors["errors"]["admin"][0], "The admin field is prohibited.",
                "{errors}"
            );
            assert_eq!(
                errors["errors"]["extra"][0], "The extra field is prohibited.",
                "{errors}"
            );
        }
    }

    let omitted = send(address, "PATCH", "/api/profile/edit", media, "", "{}", 200).await;
    let decoded = json_body(&omitted);
    assert_eq!(decoded["name_missing"], true);
    assert_eq!(decoded["bio_missing"], true);
    assert_eq!(decoded["bio_clear"], false);
    let declared = send(
        address,
        "PATCH",
        "/api/profile/edit",
        media,
        "",
        r#"{"name":"Ada","bio":null,"email":null,"contact":"MiXeD"}"#,
        200,
    )
    .await;
    let decoded = json_body(&declared);
    assert_eq!(decoded["name"], "Ada");
    assert_eq!(decoded["bio_missing"], false);
    assert_eq!(decoded["bio_clear"], true);
    assert_eq!(decoded["email"], Value::Null);
    assert_eq!(decoded["contact"], "mixed");
    for body in [r#"{"name":null}"#, r#"{"name":""}"#, r#"{"name":"A"}"#] {
        let rejected = send(address, "PATCH", "/api/profile/edit", media, "", body, 422).await;
        assert!(
            json_body(&rejected)["errors"]["name"].is_array(),
            "{rejected}"
        );
    }
    let rejected = send(
        address,
        "PATCH",
        "/api/profile/edit",
        media,
        "",
        r#"{"email":"invalid"}"#,
        422,
    )
    .await;
    assert!(
        json_body(&rejected)["errors"]["email"].is_array(),
        "{rejected}"
    );

    let reply = post(
        address,
        "/api/posts/7",
        media,
        r#"{"title":"Post","count":2,"published":true,"is_admin":true}"#,
        "",
        200,
    )
    .await;
    assert_eq!(
        json_body(&reply),
        json!({"id":7, "post":{"title":"Post","count":2,"published":true}})
    );

    let reply = post(
        address,
        "/api/borrow/4",
        media,
        r#"{"title":"Post","count":2,"published":true}"#,
        "X-Marker: same-request\r\n",
        200,
    )
    .await;
    assert_eq!(
        json_body(&reply),
        json!({"id":4,"marker":"same-request","guard":"test","post":{"title":"Post!","count":2,"published":true}})
    );
    post(address, "/api/borrow/4", media, "{}", "", 422).await;

    let reply = post(
        address,
        "/api/facade",
        media,
        r#"{"title":"Post","count":2,"published":true,"client":"api"}"#,
        "",
        200,
    )
    .await;
    assert_eq!(
        json_body(&reply),
        json!({"client":"api","post":{"title":"Post","count":2,"published":true}})
    );

    let reply = post(
        address,
        "/api/parse-draft",
        media,
        r#"{"displayTitle":"A","group.code":"1"}"#,
        "",
        200,
    )
    .await;
    assert_eq!(
        json_body(&reply),
        json!({"title":"A","code":"1","notify":false})
    );

    let reply = post(
        address,
        "/api/parse-current-draft",
        "application/x-www-form-urlencoded",
        "displayTitle=Draft&notificationsEnabled=on",
        "",
        200,
    )
    .await;
    assert_eq!(
        json_body(&reply),
        json!({"title":"Draft","code":"","notify":true})
    );

    let reply = post(
        address,
        "/api/parse-draft",
        media,
        r#"{"displayTitle":8,"group.code":"ok"}"#,
        "",
        422,
    )
    .await;
    assert!(
        json_body(&reply)["errors"]["displayTitle"].is_array(),
        "{reply}"
    );

    let reply = post(
        address,
        "/api/validate-draft",
        media,
        r#"{"displayTitle":"A","group.code":"1"}"#,
        "",
        422,
    )
    .await;
    let errors = json_body(&reply);
    assert!(errors["errors"]["displayTitle"].is_array(), "{reply}");
    assert!(errors["errors"]["group.code"].is_array(), "{reply}");

    post(
        address,
        "/api/validate-draft",
        media,
        r#"{"displayTitle":"Draft","group.code":"OK"}"#,
        "",
        200,
    )
    .await;

    let reply = post(
        address,
        "/api/validate-draft",
        "application/x-www-form-urlencoded",
        "displayTitle=Draft&group_code=OK",
        "",
        200,
    )
    .await;
    assert_eq!(
        json_body(&reply),
        json!({"title":"Draft","code":"OK","notify":false})
    );

    let reply = post(
        address,
        "/api/validate-draft",
        media,
        r#"{"display-title":"Draft","group-code-output":"OK"}"#,
        "",
        422,
    )
    .await;
    let errors = json_body(&reply);
    assert!(errors["errors"]["displayTitle"].is_array(), "{reply}");
    assert!(errors["errors"]["group.code"].is_array(), "{reply}");

    let reply = post(
        address,
        "/api/explicit",
        "application/x-www-form-urlencoded",
        "title=008&count=2&published=on",
        "",
        200,
    )
    .await;
    assert_eq!(
        json_body(&reply),
        json!({"title":"008","count":2,"published":true})
    );

    let reply = post(
        address,
        "/api/posts/7",
        media,
        r#"{"count":"not-number","published":true}"#,
        "",
        422,
    )
    .await;
    let reply = json_body(&reply);
    assert!(reply["errors"]["count"].is_array(), "{reply}");
    assert!(reply["errors"]["title"].is_array(), "{reply}");

    post(address, "/api/teams", media, r#"{"name":9}"#, "", 403).await;
    post(
        address,
        "/api/teams",
        media,
        r#"{"name":"team123"}"#,
        "X-Admin: yes\r\n",
        422,
    )
    .await;
    post(
        address,
        "/api/teams",
        media,
        r#"{"name":"very long prefix name"}"#,
        "X-Admin: yes\r\n",
        422,
    )
    .await;
    post(
        address,
        "/api/teams",
        media,
        r#"{"name":"team1"}"#,
        "X-Admin: yes\r\n",
        200,
    )
    .await;
    post(address, "/api/profile", media, "{}", "", 401).await;
    let reply = post(
        address,
        "/api/profile",
        media,
        r#"{"name":"Ada"}"#,
        "Authorization: Bearer fixture\r\n",
        200,
    )
    .await;
    assert!(reply.ends_with("Ada"), "{reply}");

    let preflight = "Precognition: true\r\nPrecognition-Validate-Only: title\r\n";
    let complete = r#"{"title":"Post","count":1,"published":true}"#;
    let reply = post(address, "/api/owned/4", media, complete, "", 200).await;
    assert!(reply.contains(r#""title":"Post""#), "{reply}");
    for path in ["/api/owned/4", "/api/borrow/4"] {
        let full = "Precognition: true\r\n";
        let reply = post(address, path, media, complete, full, 204).await;
        assert!(reply.contains("precognition-success: true"), "{reply}");
        post(address, path, media, r#"{"title":"Post"}"#, full, 422).await;
        post(address, path, media, r#"{"title":"P"}"#, preflight, 422).await;
        let reply = post(address, path, media, r#"{"title":"Post"}"#, preflight, 204).await;
        assert!(reply.contains("precognition-success: true"), "{reply}");
    }
    let reply = post(
        address,
        "/api/posts/7",
        media,
        r#"{"title":"Post"}"#,
        preflight,
        204,
    )
    .await;
    assert!(reply.contains("precognition-success: true"), "{reply}");
    let reply = post(
        address,
        "/api/posts/7",
        media,
        r#"{"title":"P"}"#,
        preflight,
        422,
    )
    .await;
    let reply = json_body(&reply);
    assert!(reply["errors"]["title"].is_array(), "{reply}");
    assert!(reply["errors"]["count"].is_null(), "{reply}");

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());

    let mut app = TestApp::create(build).unwrap();
    let routes = app.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(routes.stdout.contains("api/posts/{id}"), "{routes:?}");
}

#[tokio::test]
async fn standalone_validation_skips_only_missing_sometimes_fields() {
    let mut edit = EditProfile {
        name: Sometimes::Missing,
        bio: Sometimes::Present(None),
        email: None,
        contact: Sometimes::Missing,
    };
    assert!(edit.validate().await.is_ok());
    assert_eq!(
        edit.validation_data().unwrap().as_value(),
        &json!({"bio":null})
    );
    edit.name = Sometimes::Present(String::new());
    assert!(edit.validate().await.is_err());
}
