use openrust::{
    config::{
        Environment, Section,
        workflow::{DatabaseStore, StoreConfig, Workflow},
    },
    contracts::foundation::Application as _,
    foundation::{BootstrapError, configuration::Routing},
    support::facades::{Config, Route},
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

#[tokio::test]
async fn search_and_workflow_startup_checks_use_the_final_configuration() {
    let mut repaired = TestApp::create(|builder| {
        builder
            .booting(|app| {
                app.config()?.set("search.engine", json!("before-booted"))?;
                app.config()?
                    .set("workflow.default", json!("before-booted"))?;
                Ok(())
            })
            .booted_sync(|app| {
                app.config()?.set("search.engine", json!("discard"))?;
                app.config()?.set("workflow.default", json!("memory"))?;
                Ok(())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/configured-drivers", || async {
                    openrust::workflow::store().await.unwrap();
                    Config::string("search.engine").unwrap()
                })?;
                Ok(())
            }))
    })
    .unwrap();
    repaired
        .get("/configured-drivers")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("discard");
    repaired
        .artisan(["config:show", "workflow"])
        .await
        .assert_successful()
        .expects_output("  default  memory");

    for (key, diagnostic) in [
        ("search.engine", "after-booted"),
        ("workflow.default", "workflow.default"),
    ] {
        let invalid_application = || {
            TestApp::create(move |builder| {
                builder.booted_sync(move |app| {
                    app.config()?.set(key, json!("after-booted"))?;
                    Ok(())
                })
            })
            .unwrap()
        };
        let mut invalid = invalid_application();
        let error = invalid.boot().await.unwrap_err();
        assert!(
            matches!(
                (key, &error),
                ("search.engine", BootstrapError::Search(_))
                    | ("workflow.default", BootstrapError::Workflow(_))
            ),
            "{error}"
        );
        assert!(error.to_string().contains(diagnostic), "{error}");
        assert!(!invalid.app().is_booted());
        let worker = invalid_application()
            .artisan(["queue:work", "--once", "--sleep=0"])
            .await;
        worker.assert_exit_code(1);
        assert!(worker.stderr.contains(diagnostic), "{worker:?}");
    }
}

#[tokio::test]
async fn registrar_workflow_configuration_is_validated_after_booted() {
    use openrust::workflow::{self, store::MemoryStore};

    let application = |repair: bool| {
        TestApp::create(move |builder| {
            builder
                .with_services(|services| {
                    let mut config = Workflow {
                        default: "before-booted".into(),
                        ..Workflow::default()
                    };
                    config.add_store(
                        "external",
                        StoreConfig::custom("mock").settings("external-settings"),
                    );
                    services.workflow().configure(config).extend(
                        "mock",
                        |_, definition| async move {
                            assert_eq!(
                                definition.settings::<&'static str>()?,
                                &"external-settings"
                            );
                            Ok(MemoryStore::default())
                        },
                    );
                })
                .booted_sync(move |app| {
                    if repair {
                        app.config()?.set("workflow.default", json!("external"))?;
                    }
                    Ok(())
                })
                .with_route_files(Routing::default().web(|| {
                    Route::get("/workflows", || async {
                        let store = workflow::store().await?;
                        let runs = store.list(workflow::store::Filter::new(10)).await?;
                        Ok::<_, openrust::Error>(format!("{}", runs.len()))
                    })?;
                    Ok(())
                }))
        })
        .unwrap()
    };

    application(true)
        .get("/workflows")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("0");
    application(true)
        .artisan(["workflow:list", "--json"])
        .await
        .assert_successful()
        .expects_output("[]");

    let error = application(false).boot().await.unwrap_err();
    assert!(
        matches!(error, BootstrapError::Workflow(ref message) if message.contains("workflow.default")),
        "{error}"
    );
    let worker = application(false)
        .artisan(["queue:work", "--once", "--sleep=0"])
        .await;
    worker.assert_exit_code(1);
    assert!(worker.stderr.contains("workflow.default"), "{worker:?}");
}

#[tokio::test]
async fn search_startup_rejects_non_object_configuration() {
    for value in [json!(false), json!([]), json!("discard")] {
        let mut app = TestApp::create(move |builder| {
            builder.booted_sync(move |app| {
                app.config()?.set("search", value)?;
                Ok(())
            })
        })
        .unwrap();
        let error = app.boot().await.unwrap_err();
        assert!(
            matches!(error, BootstrapError::Search(ref message)
            if message.contains("search") && message.contains("对象")),
            "{error}"
        );
    }
}

#[tokio::test]
async fn workflow_consumers_reject_non_object_configuration() {
    for value in [json!([]), json!(["memory"])] {
        let application = || {
            let value = value.clone();
            TestApp::create(move |builder| {
                builder.booted_sync(move |app| {
                    app.config()?.set("workflow", value)?;
                    Ok(())
                })
            })
            .unwrap()
        };
        let error = application().boot().await.unwrap_err();
        assert!(
            matches!(error, BootstrapError::Workflow(ref message) if message.contains("workflow")),
            "{error}"
        );
        let worker = application()
            .artisan(["queue:work", "--once", "--sleep=0"])
            .await;
        worker.assert_exit_code(1);
        assert!(worker.stderr.contains("workflow"), "{worker:?}");
    }

    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().web(|| {
            Route::get("/read-store", || async {
                Config::set("workflow", json!(["memory"]))?;
                openrust::workflow::store().await?;
                Ok::<_, openrust::Error>("resolved")
            })?;
            Ok(())
        }))
    })
    .unwrap();
    app.get("/read-store").await.unwrap().assert_status(500);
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
