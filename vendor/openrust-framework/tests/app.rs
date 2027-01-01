use std::sync::Mutex;

use openrust::{
    Application,
    container::Inject,
    event::{self, Event},
    foundation::configuration::Routing,
    support::{ProviderResult, ServiceProvider, facades::Route},
    testing::TestApp,
};
use serde_json::json;

#[derive(Default)]
struct Registrations(Mutex<Vec<&'static str>>);

#[derive(event::Event)]
struct ApplicationEvent;

#[event::listener]
async fn application_listener(_: Event<ApplicationEvent>, registrations: Inject<Registrations>) {
    registrations.0.lock().unwrap().push("discovered app");
}

struct PackageProvider;

impl ServiceProvider for PackageProvider {
    fn register<'a>(
        &'a mut self,
        app: &'a Application,
    ) -> openrust::http::HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.register_services(|services| {
                services.events().listen(
                    |_: Event<ApplicationEvent>, registrations: Inject<Registrations>| async move {
                        registrations.0.lock().unwrap().push("registrar");
                    },
                );
            })
            .await?;
            event::Dispatcher::current()?.listen(
                |_: Event<ApplicationEvent>, registrations: Inject<Registrations>| async move {
                    registrations.0.lock().unwrap().push("provider register");
                },
            );
            Ok(())
        })
    }

    fn boot<'a>(
        &'a mut self,
        _: &'a Application,
    ) -> openrust::http::HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            ApplicationEvent.dispatch().await?;
            event::Dispatcher::current()?.listen(
                |_: Event<ApplicationEvent>, registrations: Inject<Registrations>| async move {
                    registrations.0.lock().unwrap().push("provider boot");
                },
            );
            Ok(())
        })
    }
}

#[tokio::test]
async fn app_discovery_runs_between_providers_and_builder_hooks_once_per_application() {
    assert_eq!(env!("CARGO_CRATE_NAME"), "app");
    for _ in 0..2 {
        let mut app = TestApp::create(|builder| {
            builder.with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
                .with_services(|services| {
                    services.instance(Registrations::default());
                })
                .with_providers(vec![Box::new(PackageProvider)])
                .with_events(|events, config| {
                    assert_eq!(config.get("app.locale"), Some(json!("en")));
                    events.discover("app").discover("app");
                    events.listen(|_: Event<ApplicationEvent>, registrations: Inject<Registrations>| async move {
                        registrations.0.lock().unwrap().push("builder first");
                    });
                    events.discover("app").discover("app");
                })
                .with_events(|events, _| {
                    events.listen(|_: Event<ApplicationEvent>, registrations: Inject<Registrations>| async move {
                        registrations.0.lock().unwrap().push("builder second");
                    });
                })
                .with_route_files(Routing::default().web(|| {
                    Route::get("/event-discovery", || async {
                        ApplicationEvent.dispatch().await?;
                        Ok::<_, openrust::Error>(openrust::http::Response::json(openrust::http::StatusCode::OK, json!(true))?)
                    })?;
                    Ok(())
                }))
        }).unwrap();
        app.boot().await.unwrap();
        let registrations = app.app().make::<Registrations>().await.unwrap();
        assert_eq!(
            std::mem::take(&mut *registrations.0.lock().unwrap()),
            [
                "registrar",
                "provider register",
                "discovered app",
                "builder first",
                "builder second"
            ]
        );
        assert!(
            app.get("/event-discovery")
                .await
                .unwrap()
                .try_json::<bool>()
                .unwrap()
        );
        assert_eq!(
            *registrations.0.lock().unwrap(),
            [
                "registrar",
                "provider register",
                "discovered app",
                "builder first",
                "builder second",
                "provider boot"
            ]
        );
    }
}
