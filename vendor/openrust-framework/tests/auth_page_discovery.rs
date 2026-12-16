use openrust::{
    auth::page,
    container::singleton,
    contracts::{container::Container as _, foundation::Application as _},
    foundation::configuration::{ApplicationBuilder, Routing},
    http::{HttpError, Response},
    support::facades::Route,
    testing::TestApp,
};
use serde_json::json;

const THIS_CRATE: &str = env!("CARGO_CRATE_NAME");

#[page(login)]
async fn login() -> &'static str {
    "Sign in"
}

async fn private() -> Result<Response, HttpError> {
    Err(HttpError::Unauthenticated)
}

#[singleton]
struct UnrelatedService;

fn app(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_config(|_, _| {
        Ok([
            (
                "app".into(),
                json!({"locale":"en","url":"http://example.test","key":"a".repeat(32)}),
            ),
            ("session".into(), json!({"driver":"array"})),
        ]
        .into())
    })
}

#[tokio::test]
async fn declared_pages_are_checked_without_registering_other_services() {
    let mut application = TestApp::create(|builder| {
        app(builder)
            .with_auth(|auth, _| {
                auth.discover(&String::from(THIS_CRATE))
                    .discover(THIS_CRATE);
            })
            .with_auth(|auth, _| {
                auth.discover(THIS_CRATE);
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/package-login", login)?;
                Route::get("/private", private)?;
                Ok(())
            }))
    })
    .unwrap();
    application.boot().await.unwrap();
    assert!(!application.app().container().bound::<UnrelatedService>());

    application
        .get("/private")
        .await
        .unwrap()
        .assert_redirect_to("http://example.test/package-login");
    application
        .get("/package-login")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("Sign in");
}

#[tokio::test]
async fn explicit_discovery_is_scoped_to_the_application() {
    let mut selected = TestApp::create(|builder| {
        app(builder)
            .with_auth(|auth, _| {
                auth.discover(THIS_CRATE);
            })
            .with_auth(|auth, _| {
                auth.discover("another_crate");
            })
    })
    .unwrap();
    let mut independent = TestApp::create(|builder| {
        app(builder).with_auth(|auth, _| {
            auth.discover("another_crate");
        })
    })
    .unwrap();
    let (selected, independent) = tokio::join!(selected.boot(), independent.boot());
    let error = format!("{:?}", selected.unwrap_err());
    assert!(error.contains("Login") && error.contains("GET"), "{error}");
    assert!(error.contains("auth_page_discovery.rs"), "{error}");
    independent.unwrap();
}

#[tokio::test]
async fn existing_page_and_service_discovery_paths_still_work() {
    let mut mounted = TestApp::create(|builder| {
        app(builder).with_route_files(Routing::default().web(|| {
            Route::get("/package-login", login)?;
            Route::get("/private", private)?;
            Ok(())
        }))
    })
    .unwrap();
    mounted
        .get("/private")
        .await
        .unwrap()
        .assert_redirect_to("http://example.test/package-login");

    let mut selected_through_services =
        TestApp::create(|builder| app(builder).discover_services(THIS_CRATE)).unwrap();
    let error = format!("{:?}", selected_through_services.boot().await.unwrap_err());
    assert!(error.contains("Login") && error.contains("GET"), "{error}");
    assert!(
        selected_through_services
            .app()
            .container()
            .bound::<UnrelatedService>()
    );
}
