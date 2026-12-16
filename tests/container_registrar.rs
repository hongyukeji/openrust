use std::sync::Arc;

use openrust::{
    config::ConfigSection,
    console::{AsyncCommandCallback, ConsoleError},
    container::{Container, Registrar},
    contracts::{
        container::{BindingResolutionError, Container as _},
        foundation::Application as _,
    },
    foundation::{Application, configuration::Routing},
    http::{Body, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::RoutingError,
    support::{
        ProviderResult, ServiceProvider,
        facades::{Artisan, Route},
    },
    testing::TestApp,
};

struct Label(String);
#[derive(serde::Deserialize)]
struct AppSettings {
    name: String,
}
impl ConfigSection for AppSettings {
    const KEY: &'static str = "app";
}
#[derive(Debug)]
struct Missing;
#[derive(Debug)]
struct Unavailable;

trait Report: Send + Sync {
    fn title(&self) -> &str;
}

impl Report for Label {
    fn title(&self) -> &str {
        &self.0
    }
}

trait Description: Send + Sync {
    fn describe(&self) -> &str;
}
impl Description for Label {
    fn describe(&self) -> &str {
        &self.0
    }
}

struct Message(Arc<dyn Report>);
struct Summary(Arc<Message>);

#[openrust::container::singleton]
async fn discovered_label() -> Result<DiscoveredLabel, BindingResolutionError> {
    Ok(DiscoveredLabel::default())
}

#[derive(Default)]
struct DiscoveredLabel(std::sync::atomic::AtomicU32);

#[derive(openrust::event::Event)]
struct DiscoveryEvent;

#[openrust::event::listener]
async fn discovered_listener(
    _: openrust::event::Event<DiscoveryEvent>,
    label: openrust::container::Inject<DiscoveredLabel>,
) {
    label.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Run the discovered command.
#[openrust::console::command("discovery:probe", visible_alias = "discover-probe")]
async fn discovery_probe(
    value: u8,
    #[arg(long)] quiet_output: bool,
    label: openrust::container::Inject<DiscoveredLabel>,
    console: &mut openrust::console::Console<'_>,
) -> Result<u8, ConsoleError> {
    if !quiet_output {
        console.line(format!(
            "event-count={}",
            label.0.load(std::sync::atomic::Ordering::Relaxed)
        ));
    }
    Ok(value)
}

#[openrust::console::command(name = "discovery-named")]
async fn discovery_named() -> u8 {
    19
}

#[openrust::schedule::tasks]
fn discovered_task(schedule: &mut openrust::schedule::Schedule) {
    schedule
        .call_with_output(|_, output| {
            Box::pin(async move {
                output.stdout.push_str("discovered schedule\n");
                Ok(())
            })
        })
        .name("discovered-task")
        .every_minute();
}

struct DiscoveryProvider;

impl ServiceProvider for DiscoveryProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(app.register_services(|registrar| {
            registrar.discover(env!("CARGO_CRATE_NAME"));
            registrar.discover(env!("CARGO_CRATE_NAME"));
        }))
    }
}

#[tokio::test]
async fn registrar_discovers_crate_consumers_once_per_application() {
    let create = |enabled| {
        TestApp::create(|builder| {
            let builder = builder
                .with_config(|_, _| Ok([
                    ("app".into(), serde_json::json!({"name":"discover","env":"testing","locale":"en"})),
                    ("cache".into(), serde_json::json!({"default":"array","stores":{"array":{"driver":"array"}}})),
                ].into()))
                .with_route_files(Routing::default().web(|| {
                    Route::get("/discovery", || async {
                        openrust::event::dispatch(DiscoveryEvent).await?;
                        let label = openrust::resolve::<DiscoveredLabel>().await?;
                        Ok::<_, openrust::Error>(label.0.load(std::sync::atomic::Ordering::Relaxed).to_string())
                    })?;
                    Ok(())
                }));
            if enabled {
                builder.with_providers(vec![Box::new(DiscoveryProvider)])
                    .discover_services(env!("CARGO_CRATE_NAME"))
            } else {
                builder
            }
        }).unwrap()
    };
    let mut app = create(true);
    app.get("/discovery")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("1");
    let command = app.artisan(["discover-probe", "23"]).await;
    command.assert_exit_code(23).expects_output("event-count=1");
    let code: u8 = command.exit_code();
    assert_eq!(code, 23);
    app.artisan(["discovery:probe", "255"])
        .await
        .assert_exit_code(u8::MAX);
    let command = app
        .artisan(["discovery:probe", "0", "--quiet-output"])
        .await;
    command.assert_successful();
    assert!(!command.stdout.contains("event-count="));
    app.artisan(["discovery-named"]).await.assert_exit_code(19);
    let invalid = app.artisan(["discovery:probe", "invalid"]).await;
    assert_ne!(invalid.assert_failed().exit_code(), 0);
    let command = app.artisan(["schedule:run"]).await;
    command.assert_successful();
    assert_eq!(command.stdout.matches("discovered schedule").count(), 1);
    let mut other = create(false);
    assert_ne!(other.artisan(["discovery:probe", "0"]).await.status, 0);
    assert!(
        !other
            .artisan(["schedule:list", "--json"])
            .await
            .stdout
            .contains("discovered-task")
    );
}

struct Package;
impl ServiceProvider for Package {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(app.register_services(|services| {
            services.instance_as(Arc::new(Label("package".into())) as Arc<dyn Report>);
        }))
    }
}

fn register(services: &mut Registrar<'_>) {
    let name = services
        .config()
        .section::<AppSettings>()
        .unwrap()
        .name
        .clone();
    services
        .instance(Label(name.clone()))
        .instance_as(Arc::new(Label(name)) as Arc<dyn Report>)
        .bind(|container| Box::pin(async { Ok(Message(container.resolve::<dyn Report>().await?)) }))
        .bind_as(|container| {
            Box::pin(async {
                let label = container.resolve::<Label>().await?;
                Ok(Arc::new(Label(label.0.clone())) as Arc<dyn Description>)
            })
        })
        .singleton(|container| {
            Box::pin(async { Ok(Summary(container.resolve::<Message>().await?)) })
        })
        .singleton_as(|container| {
            Box::pin(async { Ok(container.resolve::<Label>().await? as Arc<dyn Report>) })
        })
        .bind(|container| {
            Box::pin(async {
                container.resolve::<Missing>().await?;
                Ok(Unavailable)
            })
        });
}

fn routes() -> Result<(), RoutingError> {
    Route::get("/probe", report)?;
    Ok(())
}

fn report(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let summary = openrust::resolve::<Summary>().await?;
        let description = openrust::resolve::<dyn Description>().await?;
        assert_eq!(summary.0.0.title(), description.describe());
        Ok(Response::new((
            StatusCode::OK,
            Body::from(description.describe().to_owned()),
        )))
    })
}

fn commands() -> Result<(), ConsoleError> {
    Artisan::command_with(
        "container:probe",
        AsyncCommandCallback::new(|_, _, output| {
            Box::pin(async move {
                let message = openrust::resolve::<Message>()
                    .await
                    .map_err(ConsoleError::from_source)?;
                output.stdout.push_str(message.0.title());
                Ok(0)
            })
        }),
    )?;
    Ok(())
}

fn host(name: &'static str) -> TestApp {
    fn config(name: &str) -> std::collections::BTreeMap<String, serde_json::Value> {
        [(
            "app".into(),
            serde_json::json!({"name": name, "env": "testing", "locale": "en"}),
        )]
        .into()
    }
    TestApp::create(|builder| {
        let builder = if name == "left" {
            builder.with_config(|_, _| Ok(config("left")))
        } else {
            builder.with_config(|_, _| Ok(config("right")))
        };
        builder
            .with_providers(vec![Box::new(Package)])
            .registered(|app| {
                assert_eq!(app.container().make::<dyn Report>()?.title(), "package");
                Ok(())
            })
            .with_services(register)
            .registered(move |app| {
                assert_eq!(app.container().make::<Label>()?.0, name);
                Ok(())
            })
            .with_route_files(Routing::default().web(routes).commands(commands))
    })
    .unwrap()
}

#[tokio::test]
async fn typed_registration_is_used_by_http_and_console_in_each_application() {
    let mut left = host("left");
    let mut right = host("right");
    let (one, two) = tokio::join!(left.get("/probe"), right.get("/probe"));
    one.unwrap().assert_ok().assert_see_html("left");
    two.unwrap().assert_ok().assert_see_html("right");
    let (one, two) = tokio::join!(
        left.artisan(["container:probe"]),
        right.artisan(["container:probe"])
    );
    one.assert_successful().expects_output("left");
    two.assert_successful().expects_output("right");
}

#[tokio::test]
async fn provider_catalog_matches_http_and_artisan_registration() {
    use std::any::type_name;

    use openrust::{
        container::ServiceKey,
        contracts::support::DeferrableProvider,
        foundation::{DiscoveredPackage, PackageManifest},
        support::{
            DeferredProvider,
            facades::{App, Facade as _},
        },
    };

    struct ApplicationProvider;
    impl ServiceProvider for ApplicationProvider {
        fn name(&self) -> &'static str {
            "application-provider-diagnostic"
        }
    }

    struct DeferredProbe;
    impl ServiceProvider for DeferredProbe {}
    impl DeferrableProvider for DeferredProbe {
        fn provides() -> Vec<ServiceKey> {
            vec![ServiceKey::typed::<DeferredProbe>()]
        }
    }

    fn package() -> Vec<Box<dyn ServiceProvider>> {
        vec![Box::new(Package)]
    }
    static PACKAGES: [DiscoveredPackage; 1] = [DiscoveredPackage::new(
        "probe-package",
        "1.0.0",
        "probe_package",
        &[],
        package,
    )];

    let registered = [
        type_name::<Package>(),
        type_name::<ApplicationProvider>(),
        type_name::<DeferredProbe>(),
    ];
    let mut fixture = TestApp::create(|builder| {
        builder
            .with_packages(PackageManifest::new(&PACKAGES))
            .with_providers_config(|providers| {
                providers.add(ApplicationProvider).add(Package);
            })
            .with_providers(vec![Box::new(DeferredProvider::new(|| DeferredProbe))])
            .with_route_files(
                Routing::default()
                    .web(|| {
                        Route::get("/providers", || async {
                            let app = App::get_facade_root().unwrap();
                            openrust::http::Json(app.providers().names().collect::<Vec<_>>())
                        })?;
                        Ok(())
                    })
                    .commands(|| {
                        Artisan::command_with(
                            "providers:probe",
                            AsyncCommandCallback::new(|app, _, output| {
                                Box::pin(async move {
                                    assert!(app.provider_is_loaded(type_name::<DeferredProbe>()));
                                    for provider in app.providers().names() {
                                        output.stdout.push_str(provider);
                                        output.stdout.push('\n');
                                    }
                                    Ok(0)
                                })
                            }),
                        )?;
                        Ok(())
                    }),
            )
    })
    .unwrap();

    assert_eq!(fixture.app().providers().names().len(), registered.len());
    assert_eq!(
        fixture.app().providers().names().collect::<Vec<_>>(),
        registered
    );
    assert!(
        !fixture
            .app()
            .provider_is_loaded(type_name::<DeferredProbe>())
    );
    fixture
        .get("/providers")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(registered);
    assert!(
        !fixture
            .app()
            .provider_is_loaded(type_name::<DeferredProbe>())
    );
    let console = fixture.artisan(["providers:probe"]).await;
    console.assert_successful();
    assert_eq!(console.stdout.lines().collect::<Vec<_>>(), registered);
}

#[tokio::test]
async fn application_config_and_factory_lifetimes_share_the_existing_container() {
    assert!(matches!(
        Container::default().config(),
        Err(BindingResolutionError::NotBound { .. })
    ));
    let mut host = host("left");
    host.boot().await.unwrap();
    let container = host.app().container();
    assert_eq!(
        container.config().unwrap().string("app.name").unwrap(),
        "left"
    );
    assert_eq!(
        container
            .config()
            .unwrap()
            .section::<AppSettings>()
            .unwrap()
            .name,
        "left"
    );
    let (left, right) = tokio::join!(
        container.resolve::<Message>(),
        container.resolve::<Message>()
    );
    assert!(!Arc::ptr_eq(&left.unwrap(), &right.unwrap()));
    let (left, right) = tokio::join!(
        container.resolve::<Summary>(),
        container.resolve::<Summary>()
    );
    assert!(Arc::ptr_eq(&left.unwrap(), &right.unwrap()));
    let (left, right) = tokio::join!(
        container.resolve::<dyn Description>(),
        container.resolve::<dyn Description>()
    );
    assert!(!Arc::ptr_eq(&left.unwrap(), &right.unwrap()));
    assert!(matches!(
        container.resolve::<Unavailable>().await,
        Err(BindingResolutionError::NotBound { .. })
    ));
}
