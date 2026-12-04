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
            .with_routing(Routing::default().web(routes).commands(commands))
    })
    .unwrap()
}

#[tokio::test]
async fn typed_registration_is_used_by_http_and_console_in_each_application() {
    let mut left = host("left");
    let mut right = host("right");
    let (one, two) = tokio::join!(left.get("/probe"), right.get("/probe"));
    one.unwrap().assert_ok().assert_see("left", false);
    two.unwrap().assert_ok().assert_see("right", false);
    let (one, two) = tokio::join!(
        left.artisan(["container:probe"]),
        right.artisan(["container:probe"])
    );
    one.assert_successful().expects_output("left");
    two.assert_successful().expects_output("right");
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
