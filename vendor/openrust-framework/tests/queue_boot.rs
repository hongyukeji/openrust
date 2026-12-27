use openrust::{
    config::queue::{DatabaseQueue, FailedJobs, Queue},
    contracts::{foundation::Application as _, http::Kernel as _},
    queue::{self, QueueManager},
    testing::TestApp,
};
use serde_json::{Value, json};

#[path = "support/queue_boot.rs"]
mod queue_boot;

#[derive(queue::Queueable)]
struct Report;

#[queue::job(name = "reports.export")]
impl Report {
    async fn handle(self) -> openrust::Result<()> {
        Ok(())
    }
}

#[derive(queue::Queueable)]
struct Finished;

#[queue::callback(name = "reports.export")]
impl Finished {
    async fn catch(self, _error: &openrust::Error) -> openrust::Result<()> {
        Ok(())
    }
}

#[test]
fn typed_settings_require_explicit_defaults_and_valid_tables_in_all_connections() {
    let validate: fn(&Queue) -> Result<(), String> = queue::validate;
    let mut settings = Queue::default();
    validate(&settings).unwrap();
    settings.default = "sync".into();
    settings.connections.remove("sync");
    assert!(validate(&settings).unwrap_err().contains("sync"));
    settings.default = "discard".into();
    for table in [
        "",
        ".x",
        "a.",
        "a.b.c",
        "3jobs",
        "foo.bar-baz",
        "jobs ",
        "表",
        "jobs;drop",
    ] {
        settings.add_connection(
            "other",
            DatabaseQueue {
                table: table.into(),
                ..Default::default()
            },
        );
        let error = validate(&settings).unwrap_err();
        assert!(error.contains("queue.connections.other.table"), "{error}");
    }
    settings.add_connection(
        "other",
        DatabaseQueue {
            table: "_main.jobs_2".into(),
            ..Default::default()
        },
    );
    settings.batches.table = "a.2".into();
    assert!(
        validate(&settings)
            .unwrap_err()
            .contains("queue.batching.table")
    );
    settings.batches.table = "main.job_batches".into();
    settings.batches.jobs_table.clear();
    assert!(
        validate(&settings)
            .unwrap_err()
            .contains("queue.batching.jobs_table")
    );
    settings.batches.jobs_table = "main.job_batch_jobs".into();
    let FailedJobs::Database(failed) = &mut settings.failed else {
        panic!("预期数据库失败任务配置")
    };
    failed.table.clear();
    assert!(
        validate(&settings)
            .unwrap_err()
            .contains("queue.failed.table")
    );
    settings.failed = FailedJobs::Discard;
    validate(&settings).unwrap();
}

#[test]
fn duplicate_diagnostics_are_stable_across_registration_orders() {
    let entries = [
        ("send", "billing::Send"),
        ("ship", "a::Ship"),
        ("send", "app::Send"),
        ("ship", "b::Ship"),
    ];
    let check = |entries: [(&str, &str); 4]| {
        queue::duplicate_names("任务", "job", entries.into_iter()).unwrap_err()
    };
    let error = check(entries);
    assert!(
        error.contains("send") && error.contains("app::Send") && error.contains("billing::Send")
    );
    let mut reversed = entries;
    reversed.reverse();
    assert_eq!(check(reversed), error);
}

fn application(settings: Value, late: bool) -> TestApp {
    TestApp::create(move |builder| {
        let configure = move |app: &openrust::Application| {
            app.config()?.set("queue", settings)?;
            Ok(())
        };
        if late {
            builder.booted_sync(configure)
        } else {
            builder.booting(configure)
        }
    })
    .unwrap()
}

#[tokio::test]
async fn invalid_settings_fail_before_serving_requests_and_running_commands() {
    for (settings, expected) in [
        (json!(false), "queue"),
        (json!({"default":12}), "queue.default"),
        (json!({"default":""}), "queue.default"),
        (json!({"default":"missing"}), "missing"),
        (json!({"connections":[]}), "queue.connections"),
        (
            json!({"connections":{"archive":{"driver":"database","table":"bad.name.extra"}}}),
            "queue.connections.archive.table",
        ),
        (json!({"batching":"broken"}), "queue.batching"),
        (json!({"batching":{"table":null}}), "queue.batching.table"),
        (
            json!({"batching":{"jobs_table":"x y"}}),
            "queue.batching.jobs_table",
        ),
        (json!({"failed":[]}), "queue.failed"),
        (json!({"failed":{"driver":false}}), "queue.failed.driver"),
        (json!({"failed":{"driver":12}}), "queue.failed.driver"),
        (json!({"failed":{"driver":""}}), "queue.failed.driver"),
        (
            json!({"failed":{"driver":"database-uuids","database":12}}),
            "queue.failed.database",
        ),
        (
            json!({"failed":{"driver":"database-uuids","table":"x."}}),
            "queue.failed.table",
        ),
        (
            json!({"connections":{"unavailable":{"driver":"absent"}}}),
            "absent",
        ),
    ] {
        for late in [false, true] {
            queue_boot::assert_rejected(|| application(settings.clone(), late), expected).await;
        }
    }
}

#[tokio::test]
async fn failed_job_provider_rejects_a_malformed_driver_even_after_boot() {
    use openrust::{
        contracts::container::Container as _, queue::failed::FailedJobProviderInterface,
    };
    use std::error::Error as _;

    for failed in [json!({}), json!({"driver":null}), json!({"driver":"null"})] {
        application(json!({"failed":failed}), true)
            .artisan(["queue:failed"])
            .await
            .assert_successful();
    }

    let mut app = application(json!({"failed":{"driver":"null"}}), false);
    app.boot().await.unwrap();
    app.app()
        .config()
        .unwrap()
        .set("queue.failed.driver", json!(false))
        .unwrap();
    let result = app.artisan(["queue:failed"]).await;
    result.assert_exit_code(1);
    assert!(result.stderr.contains("queue.failer"), "{result:?}");
    let error = app
        .app()
        .container()
        .get::<dyn FailedJobProviderInterface>("queue.failer")
        .err()
        .expect("无效配置应阻止创建失败任务存储");
    assert!(
        error
            .source()
            .is_some_and(|source| source.to_string().contains("queue.failed.driver")),
        "{error:?}"
    );
}

#[tokio::test]
async fn queue_settings_can_be_repaired_during_booted() {
    use openrust::{foundation::configuration::Routing, routing::Router};

    let create = || {
        TestApp::create(|builder| {
            builder
                .booting(|app| {
                    app.config()?.set("queue", json!(false))?;
                    Ok(())
                })
                .booted_sync(|app| {
                    app.config()?.set("queue", json!({"default":"sync"}))?;
                    Ok(())
                })
                .with_route_files(Routing::default().api(|router: &mut Router| {
                    router.get("/queue-ready", || async {
                        queue::manager().default_connection().to_owned()
                    });
                    Ok(())
                }))
        })
        .unwrap()
    };

    create()
        .get("/api/queue-ready")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("sync");
    create()
        .artisan(["queue:work", "--once", "--sleep=0"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn implicit_sync_and_independent_callback_namespace_work_without_a_backend() {
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.http_kernel().bootstrap().await.unwrap();
    assert_eq!(
        app.app()
            .make::<QueueManager>()
            .await
            .unwrap()
            .default_connection(),
        "sync"
    );
    app.app()
        .scope(async {
            Report.dispatch().await.unwrap();
        })
        .await;
    app.artisan(["list"]).await.assert_successful();
    application(
        json!({"default":"sync","failed":{"driver":"null","table":"ignored!"}}),
        false,
    )
    .boot()
    .await
    .unwrap();
}
