use std::sync::Arc;

use openrust::{
    Application,
    container::ServiceKey,
    contracts::{container::Container as _, foundation::Application as _},
    foundation::configuration::Routing,
    http::{HttpError, HttpFuture},
    support::{
        ProviderFactory, ProviderResult, ServiceProvider,
        facades::{App, Route},
    },
    testing::TestApp,
};

struct Source(&'static str);

trait Label: Send + Sync {
    fn name(&self) -> &'static str;
}

impl Label for Source {
    fn name(&self) -> &'static str {
        self.0
    }
}

struct Services;

impl ServiceProvider for Services {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container();
            assert_eq!(container.make::<Source>()?.0, "test");
            container.singleton::<Source, _>(|_| Ok(Arc::new(Source("factory"))))?;
            container.instance::<dyn Label>(Arc::new(Source("provider")))?;
            assert_eq!(container.make::<dyn Label>()?.name(), "test");
            Ok(())
        })
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            assert_eq!(App::make::<Source>().await?.0, "test");
            assert_eq!(app.make::<dyn Label>().await?.name(), "test");
            Ok(())
        })
    }
}

#[tokio::test]
async fn startup_and_http_use_the_application_service_swap() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(vec![Box::new(Services)])
            .with_route_files(Routing::default().web(|| {
                Route::get("/probe", || async {
                    Ok::<_, HttpError>(App::make::<dyn Label>().await?.name())
                })?;
                Ok(())
            }))
    })
    .unwrap();
    let fake = app.app().swap(Source("test"));
    app.app().swap_as(fake.clone() as Arc<dyn Label>);

    let other = TestApp::create(|builder| builder).unwrap();
    assert!(other.app().make::<Source>().await.is_err());
    assert!(Arc::ptr_eq(
        &app.app().make::<Source>().await.unwrap(),
        &fake
    ));
    app.get("/probe").await.unwrap().assert_see("test");

    app.app()
        .container()
        .forget_instance(ServiceKey::typed::<Source>());
    assert_eq!(app.app().make::<Source>().await.unwrap().0, "factory");
    assert_eq!(fake.0, "test");
}

struct Deferred;

impl ServiceProvider for Deferred {
    fn is_deferred(&self) -> bool {
        true
    }

    fn provides(&self) -> Vec<ServiceKey> {
        vec![ServiceKey::typed::<dyn Label>()]
    }

    fn deferred_factory(&self) -> Option<Arc<ProviderFactory>> {
        Some(Arc::new(|| Box::new(Self)))
    }

    fn register<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async { Err(std::io::Error::other("deferred registration failed").into()) })
    }
}

#[tokio::test]
async fn a_swap_avoids_loading_the_deferred_provider_for_that_service() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().into())
        .with_providers(vec![Box::new(Deferred)])
        .create();
    app.swap_as(Arc::new(Source("deferred substitute")) as Arc<dyn Label>);
    app.boot().await.unwrap();
    assert_eq!(
        app.make::<dyn Label>().await.unwrap().name(),
        "deferred substitute"
    );

    app.container()
        .forget_instance(ServiceKey::typed::<dyn Label>());
    assert!(app.make::<dyn Label>().await.is_err());
}
