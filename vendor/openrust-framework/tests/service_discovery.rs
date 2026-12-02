use std::sync::Arc;

use openrust::{
    config::{ConfigError, Environment, Section},
    container::{Container, Inject, bind, singleton},
    contracts::{
        container::{BindingResolutionError, Container as _},
        foundation::Application as _,
    },
    foundation::{Application, configuration::Routing},
    http::{HttpError, StatusCode},
    support::facades::Route,
    testing::TestApp,
};

struct Word(&'static str);
#[derive(serde::Deserialize, serde::Serialize, Section)]
#[section(key = "display", load = display_settings)]
struct DisplaySettings {
    prefix: String,
}
fn display_settings(environment: &Environment) -> Result<DisplaySettings, ConfigError> {
    Ok(DisplaySettings {
        prefix: environment
            .get_utf8("TEST_DISPLAY_PREFIX")?
            .unwrap_or("draft")
            .to_owned(),
    })
}

#[bind]
async fn caption(settings: Section<DisplaySettings>) -> Result<Caption, BindingResolutionError> {
    Ok(Caption(settings.prefix.clone()))
}
struct Caption(String);

struct ScopedLookup(Arc<usize>);

#[bind]
async fn scoped_lookup(container: &Container) -> Result<ScopedLookup, BindingResolutionError> {
    Ok(ScopedLookup(container.make_async().await?))
}
struct Label(Arc<Word>);
trait DisplayLabel: Send + Sync {
    fn label(&self) -> &str;
}
impl DisplayLabel for Label {
    fn label(&self) -> &str {
        self.0.as_ref().0
    }
}

#[singleton]
async fn word() -> Result<Word, BindingResolutionError> {
    Ok(Word("discovered"))
}

#[bind(as = dyn DisplayLabel)]
async fn label(word: Inject<Word>) -> Result<Label, BindingResolutionError> {
    Ok(Label(word.into()))
}

#[singleton]
struct Page {
    #[inject]
    label: Inject<dyn DisplayLabel>,
    count: usize,
}

#[bind]
struct Tuple(#[inject] Arc<Word>, bool);

#[bind]
struct Unit;

struct Unavailable;

#[bind]
async fn unavailable() -> Result<Unavailable, BindingResolutionError> {
    let mut headers = openrust::http::HeaderMap::new();
    headers.insert("retry-after", http::HeaderValue::from_static("30"));
    Err(BindingResolutionError::FactoryFailed {
        service: "Unavailable",
        source: Box::new(openrust::http::abort(
            StatusCode::SERVICE_UNAVAILABLE,
            "",
            headers,
        )),
    })
}

#[derive(Debug)]
struct LookupDenied;

impl std::fmt::Display for LookupDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("lookup denied")
    }
}
impl std::error::Error for LookupDenied {}

struct Denied;

#[derive(Debug, openrust::errors::Status)]
#[status(503)]
enum ServiceStatus {
    #[status(StatusCode::CONFLICT)]
    Conflict,
    Unavailable,
}

impl std::fmt::Display for ServiceStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ServiceStatus {}

struct ConflictingLookup;

#[bind]
async fn conflicting_lookup() -> Result<ConflictingLookup, BindingResolutionError> {
    Err(BindingResolutionError::FactoryFailed {
        service: "ConflictingLookup",
        source: Box::new(ServiceStatus::Conflict),
    })
}

#[bind]
async fn denied() -> Result<Denied, BindingResolutionError> {
    Err(BindingResolutionError::FactoryFailed {
        service: "Denied",
        source: Box::new(LookupDenied),
    })
}

#[bind]
struct Broken {
    #[inject]
    _missing: Inject<Unbound>,
}

#[tokio::test]
async fn application_discovers_factories_for_http_and_allows_explicit_override() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    serde_json::json!({
                        "locale": "en", "fallback_locale": "en"
                    }),
                )]
                .into())
            })
            .discover_services(env!("CARGO_CRATE_NAME"))
            .discover_services(env!("CARGO_CRATE_NAME"))
            .registered(|app| {
                app.container().instance(Arc::new(Word("override")))?;
                Ok(())
            })
            .with_scoped_singletons::<usize, _>(|_| Ok(Arc::new(12)))
            .with_exceptions(|exceptions| {
                exceptions.render::<LookupDenied>(|_, _| {
                    Some(openrust::http::Response::empty(StatusCode::FORBIDDEN))
                });
            })
            .with_routing(Routing::default().api(|| {
                Route::get("/conflict", |_: Inject<ConflictingLookup>| async {
                    "unreachable"
                })?;
                Route::get("/derived-default", || async {
                    Err::<String, _>(HttpError::Internal {
                        source: Box::new(ServiceStatus::Unavailable),
                    })
                })?;
                Route::get("/unavailable", |_: Inject<Unavailable>| async {
                    "unreachable"
                })?;
                Route::get("/denied", |_: Inject<Denied>| async { "unreachable" })?;
                Route::get(
                    "/scope-lookup",
                    |lookup: Inject<ScopedLookup>, direct: Inject<usize>| async move {
                        let direct: Arc<usize> = direct.into();
                        assert!(Arc::ptr_eq(&lookup.0, &direct));
                        lookup.0.to_string()
                    },
                )?;
                Route::get("/discovery", |page: Inject<Page>| async move {
                    format!("{}:{}", page.label.label(), page.count)
                })?;
                Route::get(
                    "/section",
                    |settings: Section<DisplaySettings>, caption: Inject<Caption>| async move {
                        format!("{}:{}", settings.prefix, caption.0)
                    },
                )?;
                Route::get("/trait", |label: Inject<dyn DisplayLabel>| async move {
                    Ok::<_, HttpError>(label.label().to_owned())
                })?;
                Route::get(
                    "/scope",
                    |left: Inject<usize>, right: Inject<usize>| async move {
                        assert!(Arc::<usize>::ptr_eq(&left.into(), &right.into()));
                        "shared within request"
                    },
                )?;
                Route::get("/missing", |_: Inject<Unbound>| async {
                    panic!("依赖缺失时不应调用处理器");
                    #[allow(unreachable_code)]
                    ""
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.get("/api/discovery")
        .await
        .unwrap()
        .assert_see("override:0", false);
    app.get("/api/trait")
        .await
        .unwrap()
        .assert_see("override", false);
    app.get("/api/scope").await.unwrap().assert_ok();
    app.get("/api/scope-lookup")
        .await
        .unwrap()
        .assert_see("12", false);
    let fake = app.fake_exceptions(&[]).await.unwrap();
    app.get("/api/missing")
        .await
        .unwrap()
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    fake.assert_reported::<HttpError>();
    app.get("/api/conflict")
        .await
        .unwrap()
        .assert_status(StatusCode::CONFLICT);
    app.get("/api/derived-default")
        .await
        .unwrap()
        .assert_status(StatusCode::SERVICE_UNAVAILABLE);
    app.get("/api/unavailable")
        .await
        .unwrap()
        .assert_status(StatusCode::SERVICE_UNAVAILABLE)
        .assert_header("retry-after", "30");
    app.get("/api/denied")
        .await
        .unwrap()
        .assert_status(StatusCode::FORBIDDEN);
    app.get("/api/section")
        .await
        .unwrap()
        .assert_see("draft:draft", false);
    let repository = app.app().config().unwrap();
    repository
        .set("display", serde_json::json!({"prefix":3}))
        .unwrap();
    app.get("/api/section")
        .await
        .unwrap()
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn discovery_respects_crate_selection_and_factory_lifetimes() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().to_path_buf())
        .discover_services("unlinked_service_crate")
        .create()
        .unwrap();
    app.boot().await.unwrap();
    assert!(!app.container().bound::<Word>());
    assert!(!app.config().unwrap().has("display"));

    let mut app = Application::configure(root.path().to_path_buf())
        .discover_services(env!("CARGO_CRATE_NAME"))
        .with_config(|_, _| {
            Ok([("display".into(), serde_json::json!({"prefix":"configured"}))].into())
        })
        .create()
        .unwrap();
    app.boot().await.unwrap();
    assert_eq!(app.make::<Caption>().await.unwrap().0, "configured");
    let first = app.make::<Label>().await.unwrap();
    let second = app.make::<Label>().await.unwrap();
    assert!(!Arc::ptr_eq(&first, &second));
    assert!(Arc::ptr_eq(&first.0, &second.0));
    assert_eq!(first.label(), "discovered");

    let tuple = app.make::<Tuple>().await.unwrap();
    assert!(Arc::ptr_eq(&tuple.0, &first.0));
    assert!(!tuple.1);
    assert!(app.make::<Unit>().await.is_ok());
    let error = app.make::<Broken>().await.err().unwrap();
    assert!(matches!(error, BindingResolutionError::NotBound { .. }));
}

struct Unbound;
