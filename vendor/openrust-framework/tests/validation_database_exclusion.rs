use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use openrust::{
    auth::{AuthIdentifier, AuthManager, Authenticate, guard::RequestGuard},
    contracts::{auth::Authenticatable, http::Kernel as _},
    database::{
        DatabaseManager,
        eloquent::{Column, Model, ModelMetadata, ModelState},
        query::col,
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Bound, RouteModel, Router},
    validation::{DatabaseRules, Rule, RuleSet, Rules, Unique, Valid},
};
use serde_json::{Value, json};

struct Account;

#[openrust::model::model(table = "validation_exclusion_users")]
#[derive(openrust::auth::Authenticatable)]
struct ExternalAccount {
    #[key]
    #[auth(id)]
    external_id: i64,
    email: String,
    #[serde(skip)]
    password: Option<openrust::hash::PasswordHash>,
    #[serde(skip)]
    remember_token: Option<openrust::auth::RememberToken>,
}

struct ExternalGuard;

impl RequestGuard for ExternalGuard {
    type User = ExternalAccount;

    async fn user(&self, _: &Request) -> openrust::Result<Option<ExternalAccount>> {
        Ok(ExternalAccount::find(18).await?)
    }
}

#[derive(Clone)]
struct TokenUser(Value);

impl openrust::auth::Authenticatable for TokenUser {
    type Id = Value;

    fn auth_id(&self) -> Value {
        self.0.clone()
    }

    fn auth_password(&self) -> Option<&openrust::hash::PasswordHash> {
        None
    }

    fn remember_token(&self) -> Option<&str> {
        None
    }
}

struct TokenGuard;

impl RequestGuard for TokenGuard {
    type User = TokenUser;

    async fn user(&self, request: &Request) -> openrust::Result<Option<TokenUser>> {
        Ok(match request.try_bearer_token()? {
            Some("number") => Some(TokenUser(json!(18))),
            Some("text") => Some(TokenUser(json!("18"))),
            Some("compound") => Some(TokenUser(json!([18, 9]))),
            _ => None,
        })
    }
}

struct InvalidId;

impl TryFrom<InvalidId> for openrust::database::Value {
    type Error = openrust::database::DatabaseError;

    fn try_from(_: InvalidId) -> Result<Self, Self::Error> {
        Err(Self::Error::InvalidQuery("invalid fixture identifier"))
    }
}

impl Authenticatable for Account {
    fn get_auth_identifier_name(&self) -> &str {
        "id"
    }
    fn get_auth_identifier(&self) -> AuthIdentifier {
        "17".into()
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

#[derive(Clone)]
struct Team(ModelState);

impl Team {
    const LABEL: Column<Self, String> = Column::new("label");
}

impl Model for Team {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("validation_exclusion_teams");
        &META
    }
    fn from_state(state: ModelState) -> Self {
        Self(state)
    }
    fn state(&self) -> &ModelState {
        &self.0
    }
    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}

static LOOKUPS: AtomicUsize = AtomicUsize::new(0);

impl RouteModel for Team {
    const PARAMETER: &'static str = "team";
    type Key = String;

    async fn find(slug: String) -> Result<Option<Self>, HttpError> {
        LOOKUPS.fetch_add(1, Ordering::Relaxed);
        let mut query = Self::query()?;
        query.r#where("slug", "=", slug);
        Ok(query.first().await?)
    }
}

#[openrust::input]
#[validate(anyone)]
struct UserEmail {
    #[validate(required, unique("validation_exclusion_users", "email", ignore = user))]
    email: String,
}

#[openrust::input]
#[validate(anyone)]
struct AlternateUserKey {
    #[validate(required, unique("validation_exclusion_users", "email", ignore = user("external_key")))]
    email: String,
}

#[openrust::input]
#[validate(anyone)]
struct TeamEdit {
    #[validate(required, unique(Team::LABEL, ignore = route("team")))]
    label: String,
}

#[openrust::input]
#[validate(anyone)]
struct TeamByTable {
    #[validate(required, unique("validation_exclusion_teams", "label", ignore = route::<Team>("team")))]
    label: String,
}

async fn own_email(Valid(form): Valid<UserEmail>) -> String {
    form.email
}
async fn alternate(Valid(form): Valid<AlternateUserKey>) -> String {
    form.email
}
async fn team_and_form(Bound(team): Bound<Team>, Valid(form): Valid<TeamEdit>) -> String {
    assert!(team.get_key().is_some());
    form.label
}
async fn team_by_table(Valid(form): Valid<TeamByTable>) -> String {
    form.label
}

struct Label(ModelState);

impl Label {
    const ID: Column<Self, i64> = Column::new("id");
    const TEAM_ID: Column<Self, i64> = Column::new("team_id");
    const NAME: Column<Self, String> = Column::new("name");
    const ARCHIVED_AT: Column<Self, Option<String>> = Column::new("archived_at");
    const ACTIVE: Column<Self, bool> = Column::new("active");
    const HIDDEN: Column<Self, bool> = Column::new("hidden");
}

impl Model for Label {
    type Key = String;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("validation_route_labels");
        &META
    }
    fn from_state(state: ModelState) -> Self {
        Self(state)
    }
    fn state(&self) -> &ModelState {
        &self.0
    }
    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}

#[openrust::input]
#[validate(anyone)]
struct AssignLabels {
    #[validate(
        bail,
        max_items(4),
        each(exists(
            Label::ID,
            filter = Label::TEAM_ID.eq(route::<Team>("team"))
                & Label::ARCHIVED_AT.is_null()
                & (Label::ACTIVE.eq(true) | !Label::HIDDEN.eq(true))
        ))
    )]
    labels: Vec<i64>,
}

async fn assign_labels(Bound(team): Bound<Team>, Valid(form): Valid<AssignLabels>) -> String {
    assert!(team.get_key().is_some());
    form.labels.len().to_string()
}

#[openrust::input]
#[validate(anyone)]
struct LabelByTable {
    #[validate(exists(
        "validation_route_labels",
        "id",
        filter = col("team_id").eq(route::<Team>("team")) & col("archived_at").is_null()
    ))]
    label: i64,
}

async fn label_by_table(Valid(form): Valid<LabelByTable>) -> String {
    form.label.to_string()
}

fn unique_label_name(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = Rules::new().field(
            "name",
            [Rule::unique(Label::NAME).filter_with_request(|request| {
                let team = request.model::<Team>("team");
                Box::pin(async move {
                    let team = team.await?;
                    let id = team.get_key().cloned().ok_or(HttpError::NotFound)?;
                    Ok(col("team_id").eq(id))
                })
            })],
        );
        request.validate(RuleSet::try_from(rules)?).await?;
        Response::json(StatusCode::OK, json!({"verified":true}))
    })
}

fn unique_with_builder(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rule: Unique = Rule::unique_in::<String>("validation_exclusion_users", "email");
        let rule = match request.route("mode") {
            Some("user") => rule.ignore_user(),
            Some("column-first") => rule.ignore_column("external_id").ignore(17_i64),
            Some("null") => rule.ignore(None::<i64>),
            Some("text") => rule.ignore("NULL").ignore_column("external_key"),
            Some("invalid") => rule.ignore(InvalidId),
            _ => rule.ignore(17_i64).ignore_column("external_id"),
        };
        let rules = Rules::new().field("email", [rule]);
        request.validate(RuleSet::try_from(rules)?).await?;
        Response::json(StatusCode::OK, json!({"verified":true}))
    })
}

fn configuration(root: &Path) -> BTreeMap<String, Value> {
    let connection = if let Ok(url) = std::env::var("TEST_MYSQL_URL") {
        json!({"driver":"mysql","url":url})
    } else if let Ok(url) = std::env::var("TEST_POSTGRES_URL") {
        json!({"driver":"postgres","url":url})
    } else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        json!({"driver":"sqlite","database":root.join("lookup.sqlite")})
    };
    [
        ("app".into(), json!({"locale":"en","supported_locales":[]})),
        (
            "auth".into(),
            json!({"defaults":{"guard":"example"},"guards":{"example":{"driver":"exclusion-users"}}}),
        ),
        (
            "database".into(),
            json!({"default":"lookup","connections":{"lookup":connection}}),
        ),
    ]
    .into()
}

#[tokio::test]
async fn database_rules_use_current_guard_and_share_real_route_binding() {
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("lookup.sqlite")).unwrap();
    let config = configuration(root.path());
    let db = DatabaseManager::new(
        Arc::new(openrust::config::Repository::new(config)),
        root.path(),
    )
    .connection(None)
    .unwrap();
    for statement in [
        "CREATE TABLE validation_exclusion_users (id BIGINT PRIMARY KEY, external_key VARCHAR(20), external_id BIGINT, email VARCHAR(80) NOT NULL, password VARCHAR(255), remember_token VARCHAR(100))",
        "INSERT INTO validation_exclusion_users (id, external_key, external_id, email) VALUES (17,'17',17,'mine'),(18,'18',27,'theirs'),(19,NULL,NULL,'duplicate'),(20,'17',17,'duplicate'),(21,'NULL',21,'literal-null'),(22,'22',18,'external')",
        "CREATE TABLE validation_exclusion_teams (id BIGINT PRIMARY KEY, slug VARCHAR(80) NOT NULL, label VARCHAR(80) NOT NULL)",
        "INSERT INTO validation_exclusion_teams VALUES (14,'red-team','Red'),(19,'blue-team','Blue')",
        "CREATE TABLE validation_route_labels (id BIGINT PRIMARY KEY, team_id BIGINT NOT NULL, name VARCHAR(80), archived_at VARCHAR(20), active BOOLEAN NOT NULL, hidden BOOLEAN NOT NULL)",
        "INSERT INTO validation_route_labels VALUES (201,14,'red',NULL,TRUE,TRUE),(202,14,'amber',NULL,FALSE,FALSE),(203,14,'hidden',NULL,FALSE,TRUE),(204,19,'blue',NULL,TRUE,FALSE),(205,14,'old','2026-11-01',TRUE,FALSE)",
    ] {
        db.statement(statement, &[]).await.unwrap();
    }
    let mut app = Application::configure_at(root.path().into())
        .with_config(|root, _| Ok(configuration(root)))
        .with_auth(|auth, _| {
            auth.session::<openrust::auth::Users<ExternalAccount>>();
        })
        .with_services(|services| {
            services.instance(TokenGuard);
            services.instance(ExternalGuard);
        })
        .with_route_files(Routing::default().api(|router: &mut Router| {
            router
                .post("/external/email", own_email)
                .middleware(Arc::new(Authenticate::via::<ExternalGuard>()));
            router
                .post("/external/builder/{mode}", unique_with_builder)
                .middleware(Arc::new(Authenticate::via::<ExternalGuard>()));
            router
                .post("/token/email", own_email)
                .middleware(Arc::new(Authenticate::via::<TokenGuard>()));
            router
                .post("/token/builder/{mode}", unique_with_builder)
                .middleware(Arc::new(Authenticate::via::<TokenGuard>()));
            router.post("/own", own_email);
            router.post("/other-key", alternate);
            router.post("/teams/{team}", team_and_form);
            router.post("/tables/{team}", team_by_table);
            router.post("/builder", unique_with_builder);
            router.post("/builder/{mode}", unique_with_builder);
            router.post("/teams/{team}/labels", assign_labels);
            router.post("/tables/{team}/labels", label_by_table);
            router.post("/teams/{team}/unique", unique_label_name);
            Ok(())
        }))
        .create();
    app.boot().await.unwrap();
    let manager = app.make::<AuthManager>().await.unwrap();
    manager.via_request("exclusion-users", |request| {
        let authenticated = request.try_header("x-example-user").unwrap() == Some("account");
        Box::pin(
            async move { Ok(authenticated.then(|| Box::new(Account) as Box<dyn Authenticatable>)) },
        )
    });
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/api", listener.local_addr().unwrap());
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap();
    let post = |path| {
        client
            .post(format!("{endpoint}/{path}"))
            .header("accept", "application/json")
    };

    // 请求守卫标识为 18，默认守卫为 17，正文中的 id 不得改变排除对象。
    for route in ["token/email", "token/builder/user"] {
        for (token, email, expected) in [
            ("number", "theirs", 200),
            ("text", "theirs", 200),
            ("number", "mine", 422),
            ("compound", "available", 500),
            ("unknown", "theirs", 401),
        ] {
            let response = post(route)
                .header("x-example-user", "account")
                .bearer_auth(token)
                .json(&json!({"email":email,"id":17}))
                .send()
                .await
                .unwrap();
            let status = response.status();
            let body = response.text().await.unwrap();
            assert_eq!(status, expected, "{route} {token} {email}: {body}");
            if expected == 422 {
                assert!(
                    serde_json::from_str::<Value>(&body).unwrap()["errors"]["email"].is_array()
                );
            }
        }
    }

    // 同一个 18，只有会话登记的模型按 external_id 排除，其他模型按 id 排除。
    for (route, signed_in, email, expected) in [
        ("external/email", false, "external", 200),
        ("external/email", false, "theirs", 422),
        ("external/builder/user", false, "external", 200),
        ("external/builder/user", false, "theirs", 422),
        ("own", true, "mine", 200),
        ("own", false, "mine", 422),
        ("own", true, "theirs", 422),
        ("own", false, "available", 200),
        ("other-key", true, "mine", 200),
        ("other-key", true, "duplicate", 422),
        ("builder", false, "mine", 200),
        ("builder", false, "duplicate", 422),
        ("builder/user", false, "mine", 422),
        ("builder/user", true, "mine", 200),
        ("builder/user", true, "theirs", 422),
        ("builder/column-first", false, "mine", 200),
        ("builder/null", false, "mine", 422),
        ("builder/null", false, "available", 200),
        ("builder/text", false, "literal-null", 200),
        ("builder/invalid", false, "available", 500),
    ] {
        let request = post(route).json(&json!({"email":email,"id":18}));
        let request = if signed_in {
            request.header("x-example-user", "account")
        } else {
            request
        };
        let response = request.send().await.unwrap();
        assert_eq!(
            response.status(),
            expected,
            "{route} {email}: {}",
            response.text().await.unwrap()
        );
    }

    for (route, payload, expected, invalid) in [
        (
            "teams/red-team/labels",
            json!({"labels":[201,202]}),
            200,
            None,
        ),
        (
            "teams/red-team/labels",
            json!({"labels":[201,204]}),
            422,
            Some("labels.1"),
        ),
        (
            "teams/red-team/labels",
            json!({"labels":[203]}),
            422,
            Some("labels.0"),
        ),
        (
            "teams/red-team/labels",
            json!({"labels":[205]}),
            422,
            Some("labels.0"),
        ),
        ("tables/red-team/labels", json!({"label":201}), 200, None),
        (
            "tables/red-team/labels",
            json!({"label":204}),
            422,
            Some("label"),
        ),
        ("tables/missing/labels", json!({"label":201}), 404, None),
        ("teams/red-team/unique", json!({"name":"blue"}), 200, None),
        (
            "teams/red-team/unique",
            json!({"name":"red"}),
            422,
            Some("name"),
        ),
        ("teams/missing/unique", json!({"name":"red"}), 404, None),
    ] {
        let before = LOOKUPS.load(Ordering::Relaxed);
        let response = post(route).json(&payload).send().await.unwrap();
        let status = response.status();
        let body = response.text().await.unwrap();
        assert_eq!(status, expected, "{route}: {body}");
        if let Some(field) = invalid {
            let body: Value = serde_json::from_str(&body).unwrap();
            assert!(body["errors"][field].is_array(), "{body}");
        }
        assert_eq!(LOOKUPS.load(Ordering::Relaxed), before + 1, "{route}");
    }

    for (route, label, expected) in [
        ("teams/red-team", "Red", 200),
        ("teams/red-team", "Blue", 422),
        ("tables/red-team", "Red", 200),
        ("tables/red-team", "Blue", 422),
        ("tables/missing", "Red", 404),
    ] {
        let before = LOOKUPS.load(Ordering::Relaxed);
        let response = post(route).form(&[("label", label)]).send().await.unwrap();
        assert_eq!(
            response.status(),
            expected,
            "{route}: {}",
            response.text().await.unwrap()
        );
        assert_eq!(LOOKUPS.load(Ordering::Relaxed), before + 1, "{route}");
    }

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    for table in [
        "validation_exclusion_users",
        "validation_exclusion_teams",
        "validation_route_labels",
    ] {
        db.statement(&format!("DROP TABLE {table}"), &[])
            .await
            .unwrap();
    }
}
