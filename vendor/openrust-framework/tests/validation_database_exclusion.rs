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
    auth::{AuthIdentifier, AuthManager},
    contracts::{auth::Authenticatable, http::Kernel as _},
    database::{
        DatabaseManager,
        eloquent::{Column, Model, ModelMetadata, ModelState},
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Bound, RouteModel, Router},
    validation::{Rule, RuleSet, Rules, Valid},
};
use serde_json::{Value, json};

struct Account;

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

fn unique_with_builder(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = Rules::new().field(
            "email",
            [
                Rule::unique_in::<String>("validation_exclusion_users", "email")
                    .ignore(17_i64, None)
                    .ignore_column("external_id"),
            ],
        );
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
            json!({"defaults":{"guard":"web"},"guards":{"web":{"driver":"exclusion-users"}}}),
        ),
        (
            "database".into(),
            json!({"default":"lookup","connections":{"lookup":connection}}),
        ),
    ]
    .into()
}

#[tokio::test]
async fn unique_exclusions_use_current_guard_and_share_real_route_binding() {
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
        "CREATE TABLE validation_exclusion_users (id BIGINT PRIMARY KEY, external_key VARCHAR(20), external_id BIGINT, email VARCHAR(80) NOT NULL)",
        "INSERT INTO validation_exclusion_users VALUES (17,'17',17,'mine'),(18,'18',18,'theirs'),(19,NULL,NULL,'duplicate'),(20,'17',17,'duplicate')",
        "CREATE TABLE validation_exclusion_teams (id BIGINT PRIMARY KEY, slug VARCHAR(80) NOT NULL, label VARCHAR(80) NOT NULL)",
        "INSERT INTO validation_exclusion_teams VALUES (14,'red-team','Red'),(19,'blue-team','Blue')",
    ] {
        db.statement(statement, &[]).await.unwrap();
    }
    let mut app = Application::configure(root.path().into())
        .with_config(|root, _| Ok(configuration(root)))
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.post("/own", own_email)?;
            router.post("/other-key", alternate)?;
            router.post("/teams/{team}", team_and_form)?;
            router.post("/tables/{team}", team_by_table)?;
            router.post("/builder", unique_with_builder)?;
            Ok(())
        }))
        .create()
        .unwrap();
    app.boot().await.unwrap();
    let manager = app.make::<AuthManager>().await.unwrap();
    manager.via_request("exclusion-users", |request| {
        let authenticated = request.header("x-example-user").unwrap() == Some("account");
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

    for (route, signed_in, email, expected) in [
        ("own", true, "mine", 200),
        ("own", false, "mine", 422),
        ("own", true, "theirs", 422),
        ("own", false, "available", 200),
        ("other-key", true, "mine", 200),
        ("other-key", true, "duplicate", 422),
        ("builder", false, "mine", 200),
        ("builder", false, "duplicate", 422),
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
    for table in ["validation_exclusion_users", "validation_exclusion_teams"] {
        db.statement(&format!("DROP TABLE {table}"), &[])
            .await
            .unwrap();
    }
}
