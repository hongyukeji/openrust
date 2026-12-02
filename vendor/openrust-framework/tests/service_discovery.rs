use std::sync::Arc;

use openrust::{
    container::{Inject, bind, singleton},
    contracts::{
        container::{BindingResolutionError, Container as _},
        foundation::Application as _,
    },
    foundation::{Application, configuration::Routing},
    support::facades::{App, Facade, Route},
    testing::TestApp,
};

struct Word(&'static str);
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
            .with_routing(Routing::default().api(|| {
                Route::get("/discovery", || async {
                    let page = App::get_facade_root()
                        .unwrap()
                        .make::<Page>()
                        .await
                        .unwrap();
                    format!("{}:{}", page.label.label(), page.count)
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.get("/api/discovery")
        .await
        .unwrap()
        .assert_see("override:0", false);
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

    let mut app = Application::configure(root.path().to_path_buf())
        .discover_services(env!("CARGO_CRATE_NAME"))
        .create()
        .unwrap();
    app.boot().await.unwrap();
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
