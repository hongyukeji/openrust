use openrust::{
    config::{
        Environment, Section,
        workflow::{DatabaseStore, StoreConfig, Workflow},
    },
    foundation::configuration::Routing,
    support::facades::Route,
    testing::TestApp,
};
use serde_json::json;

#[test]
fn workflow_driver_registration_checks_names_without_resolving_stores() {
    use openrust::workflow::{Drivers, store::MemoryStore};

    let mut config = Workflow::from_env(&Environment::from_iter([("WORKFLOW_STORE", "external")]));
    config.add_store(
        "external",
        StoreConfig::custom("External").settings("private-setting"),
    );
    let error = Drivers::default().register(&config).unwrap_err();
    assert!(error.contains("external"));
    let mut drivers = Drivers::default();
    drivers.extend::<MemoryStore, _, _>("EXTERNAL", |_, _| async {
        panic!("注册驱动时不应创建存储")
    });
    let factories = drivers.register(&config).unwrap();
    assert!(!format!("{factories:?}").contains("private-setting"));
}

#[tokio::test]
async fn workflow_configuration_is_available_to_http_and_artisan() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().web(|| {
            Route::get("/workflow-config", |config: Section<Workflow>| async move {
                openrust::http::Response::json(openrust::http::StatusCode::OK, json!(&*config))
            })?;
            Ok(())
        }))
    })
    .unwrap();
    std::fs::write(
        app.root().join(".env"),
        "WORKFLOW_STORE=memory\nDB_WORKFLOW_CONNECTION=reporting\n",
    )
    .unwrap();
    let response = app.get("/workflow-config").await.unwrap();
    response.assert_json_path("default", json!("memory"));
    response.assert_json_path("stores.database.connection", json!("reporting"));
    response.assert_json_path("stores.memory.driver", json!("memory"));
    app.artisan(["config:show", "workflow"])
        .await
        .assert_successful()
        .expects_output("  stores.database.connection  reporting");
}

#[tokio::test]
async fn workflow_configuration_rejects_an_unknown_default_at_startup() {
    let mut app = TestApp::create(|builder| builder).unwrap();
    std::fs::write(app.root().join(".env"), "WORKFLOW_STORE=unknown\n").unwrap();
    let error = app.boot().await.unwrap_err().to_string();
    assert!(error.contains("workflow.default"), "{error}");
}

#[test]
fn workflow_named_stores_round_trip_through_the_configuration_repository() {
    let env = Environment::from_iter([("WORKFLOW_STORE", "reporting")]);
    let mut config = Workflow::from_env(&env);
    config.add_store(
        "reporting",
        DatabaseStore::new().connection("reporting").tables(
            "audit.runs",
            "audit.steps",
            "audit.waits",
            "audit.resumes",
            "audit.attributes",
        ),
    );
    config.add_store(
        "external",
        StoreConfig::custom("external")
            .json_settings(json!({"namespace":"audit"}))
            .unwrap(),
    );
    config.validate().unwrap();
    let round_trip: Workflow =
        serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
    assert_eq!(round_trip, config);
    assert_eq!(round_trip.stores["external"].driver(), "external");
    assert_eq!(
        serde_json::to_value(&round_trip).unwrap()["stores"]["external"]["settings"]["namespace"],
        "audit"
    );
    config.add_store(
        "external",
        StoreConfig::custom("external").settings("runtime"),
    );
    assert!(serde_json::to_value(&config).is_err());
    config.add_store(
        "reporting",
        DatabaseStore::new().tables("audit..runs", "steps", "waits", "resumes", "attributes"),
    );
    assert!(config.validate().is_err());
}
