extern crate self as app;

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use openrust::{
    contracts::{container::Container as _, foundation::Application as _, http::Kernel as _},
    foundation::{configuration::Routing, http::Kernel},
    prelude::*,
    support::facades::Config,
    testing::MakesHttpRequests,
};
use serde_json::json;

pub mod testing {
    pub fn create() -> openrust::Application {
        super::application(false)
    }
}

#[derive(Default)]
struct Counter(AtomicUsize);

fn application(named: bool) -> Application {
    let directory = tempfile::tempdir().unwrap();
    Application::configure(directory.path().to_owned())
        .with_config(if named {
            |_, _| Ok(config_values("显式测试工厂"))
        } else {
            |_, _| Ok(config_values("默认测试工厂"))
        })
        .with_services(move |services| {
            services.instance(directory);
            services.instance(Counter::default());
        })
        .with_routing(Routing::default().routes(|router: &mut Router| {
            router.get("/test-counter", count)?;
            Ok(())
        }))
        .booted_sync(|app| {
            app.container()
                .make::<Counter>()?
                .0
                .store(1, Ordering::SeqCst);
            Ok(())
        })
        .create()
        .unwrap()
}

async fn count(counter: Inject<Counter>) -> String {
    (*counter).0.fetch_add(1, Ordering::SeqCst).to_string()
}

fn named_factory() -> Application {
    application(true)
}

fn config_values(name: &str) -> std::collections::BTreeMap<String, serde_json::Value> {
    [(
        "app".into(),
        json!({"locale":"en","name":name,"url":"http://localhost"}),
    )]
    .into()
}

#[openrust::test]
fn synchronous_unit_test_retains_result() -> Result<(), String> {
    assert!(tokio::runtime::Handle::try_current().is_err());
    assert_eq!("42".parse::<u32>().map_err(|error| error.to_string())?, 42);
    Ok(())
}

#[openrust::test]
async fn async_unit_test_runs_its_own_runtime() -> Result<(), tokio::task::JoinError> {
    assert_eq!(tokio::spawn(async { 42 }).await?, 42);
    assert!(Config::string("app.name").is_err());
    Ok(())
}

#[openrust::test]
async fn default_factory_boots_before_the_test_and_shares_the_http_container(app: Application) {
    assert_eq!(Config::string("app.name").unwrap(), "默认测试工厂");
    let counter = app.container().make::<Counter>().unwrap();
    assert_eq!(counter.0.load(Ordering::SeqCst), 1);
    MakesHttpRequests::get(&app, "/test-counter")
        .await
        .assert_content("1");
    assert_eq!(counter.0.load(Ordering::SeqCst), 2);
    assert_eq!(
        app.handle_command(&["route:list".into(), "--json".into()])
            .await
            .unwrap(),
        0
    );
}

#[openrust::test]
fn sync_default_factory_gets_an_independent_application(app: Application) {
    assert_eq!(Config::string("app.name").unwrap(), "默认测试工厂");
    assert_eq!(
        app.container()
            .make::<Counter>()
            .unwrap()
            .0
            .load(Ordering::SeqCst),
        1
    );
}

#[openrust::test(app = named_factory,)]
fn named_factory_without_parameter_can_use_facades() {
    assert_eq!(Config::string("app.name").unwrap(), "显式测试工厂");
}

#[openrust::test(app = named_factory)]
async fn named_factory_with_parameter_runs_actual_http(app: Application) {
    async fn transport(
        axum::extract::State(kernel): axum::extract::State<Arc<Kernel>>,
        request: axum::extract::Request,
    ) -> axum::response::Response {
        kernel.handle_transport(request).await
    }

    let counter = app.container().make::<Counter>().unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let app = axum::Router::new()
        .fallback(transport)
        .with_state(Arc::new(kernel));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    for expected in ["1", "2"] {
        let response = reqwest::get(format!("http://{address}/test-counter"))
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(response.text().await.unwrap(), expected);
    }
    assert_eq!(counter.0.load(Ordering::SeqCst), 3);
    assert_eq!(Config::string("app.name").unwrap(), "显式测试工厂");
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

fn failed_factory() -> Application {
    let directory = tempfile::tempdir().unwrap();
    Application::configure(directory.path().to_owned())
        .with_services(move |services| {
            services.instance(directory);
        })
        .booted_sync(|_| Err(std::io::Error::other("启动夹具失败").into()))
        .create()
        .unwrap()
}

#[openrust::test(app = failed_factory)]
#[should_panic(expected = "测试应用启动失败")]
fn boot_failure_stops_before_the_body() {
    panic!("测试体不得运行");
}

#[openrust::test]
#[should_panic(expected = "故意触发的测试异常")]
async fn should_panic_is_preserved() {
    panic!("故意触发的测试异常");
}
