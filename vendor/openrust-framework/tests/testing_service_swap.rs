use std::sync::Arc;

use openrust::{
    Application,
    container::ServiceKey,
    contracts::{container::Container as _, foundation::Application as _},
    foundation::configuration::Routing,
    http::{HttpError, HttpFuture},
    support::{
        ProviderFactory, ProviderResult, ServiceProvider,
        facades::{App, Artisan, Route},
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

fn application(provider: Box<dyn ServiceProvider>) -> TestApp {
    TestApp::create(|builder| {
        builder.with_providers(vec![provider]).with_route_files(
            Routing::default()
                .commands(|| {
                    Artisan::command("probe:label", |output| {
                        let container = App::get_container().unwrap();
                        let source = container.make::<Source>().unwrap();
                        let label = container.make::<dyn Label>().unwrap();
                        output
                            .stdout
                            .push_str(&format!("{}/{}", source.0, label.name()));
                    })?;
                    Ok(())
                })
                .web(|| {
                    Route::get("/probe", || async {
                        Ok::<_, HttpError>(App::make::<dyn Label>().await?.name())
                    })?;
                    Ok(())
                }),
        )
    })
    .unwrap()
}

async fn assert_command(app: &mut TestApp, expected: &str) {
    let result = app.artisan(["probe:label"]).await;
    result.assert_successful();
    assert_eq!(result.stdout.trim(), expected);
}

#[tokio::test]
async fn startup_and_http_use_the_application_service_swap() {
    let mut app = application(Box::new(Services));
    let fake = app.app().swap(Source("test"));
    app.app().swap_as(fake.clone() as Arc<dyn Label>);

    let other = TestApp::create(|builder| builder).unwrap();
    assert!(other.app().make::<Source>().await.is_err());
    assert!(Arc::ptr_eq(
        &app.app().make::<Source>().await.unwrap(),
        &fake
    ));
    assert_command(&mut app, "test/test").await;
    app.get("/probe").await.unwrap().assert_see("test");

    app.app()
        .container()
        .forget_instance(ServiceKey::typed::<Source>());
    assert_eq!(app.app().make::<Source>().await.unwrap().0, "factory");
    assert_command(&mut app, "factory/test").await;
    assert_eq!(fake.0, "test");
}

#[tokio::test]
async fn test_instance_boots_the_provider_before_replacing_each_binding() {
    struct Defaults;

    impl ServiceProvider for Defaults {
        fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
            Box::pin(async move {
                app.container().instance(Arc::new(Source("original")))?;
                app.container()
                    .instance::<dyn Label>(Arc::new(Source("label")))?;
                Ok(())
            })
        }

        fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
            Box::pin(async move {
                assert_eq!(app.make::<Source>().await?.0, "original");
                assert_eq!(app.make::<dyn Label>().await?.name(), "label");
                Ok(())
            })
        }
    }

    let mut app = application(Box::new(Defaults));
    let replacement = Arc::new(Source("later"));
    let resolved = app.instance(replacement.clone()).await.unwrap();
    assert!(Arc::ptr_eq(&replacement, &resolved));
    assert_command(&mut app, "later/label").await;
    app.instance::<dyn Label>(replacement).await.unwrap();
    app.get("/probe").await.unwrap().assert_see("later");
    assert_command(&mut app, "later/later").await;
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
