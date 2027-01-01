use openrust::database::Db;
use std::sync::Mutex;

use openrust::{
    container::Inject,
    foundation::configuration::Routing,
    queue::{self, Attempt, Job, JobId, JobOptions},
    support::facades::Route,
    testing::TestApp,
};
use serde_json::json;

type JobRecord = (JobId, String, String, u32, String);

#[derive(Default)]
struct Recorded(Mutex<Vec<JobRecord>>);

#[derive(Default)]
struct MiddlewareEvents(Mutex<Vec<String>>);

#[queue::middleware]
async fn trace(
    events: Inject<MiddlewareEvents>,
    attempt: &Attempt,
    next: queue::Next,
    label: &'static str,
) -> openrust::Result<()> {
    assert_eq!(attempt.connection(), "sync");
    events.0.lock().unwrap().push(format!("{label}:before"));
    let result = next.run().await;
    events.0.lock().unwrap().push(format!("{label}:after"));
    result
}

struct SkipWork;

impl queue::Middleware for SkipWork {
    async fn handle(self, _attempt: &Attempt, _next: queue::Next) -> openrust::Result<()> {
        Ok(())
    }
}

#[derive(queue::Queueable)]
struct MiddlewareJob {
    skip: bool,
}

#[queue::job]
impl MiddlewareJob {
    fn middleware(&self) -> impl queue::IntoMiddleware {
        (
            trace("outer"),
            queue::MiddlewareGroup::new()
                .with(trace("inner"))
                .with(self.skip.then_some(SkipWork)),
        )
    }

    async fn handle(self, events: Inject<MiddlewareEvents>) {
        events.0.lock().unwrap().push("handle".into());
    }
}

#[tokio::test]
async fn typed_job_middleware_wraps_and_conditionally_skips_the_actual_handler() {
    let mut app = TestApp::create(|builder| {
        builder.with_services(|services| {
            services.instance(MiddlewareEvents::default());
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            MiddlewareJob { skip: false }.dispatch_sync().await.unwrap();
            MiddlewareJob { skip: true }.dispatch_sync().await.unwrap();
        })
        .await;
    let events = app.app().make::<MiddlewareEvents>().await.unwrap();
    assert_eq!(
        *events.0.lock().unwrap(),
        [
            "outer:before",
            "inner:before",
            "handle",
            "inner:after",
            "outer:after",
            "outer:before",
            "inner:before",
            "inner:after",
            "outer:after"
        ]
    );
}

#[derive(queue::Queueable)]
struct Notice {
    message: String,
}

#[queue::job(name = "test.typed.notice", queue = "notices", tries = 3, max_errors = 2, backoff = [1.seconds(), 5.seconds()], timeout = 20.seconds(), retry_for = 60.seconds())]
impl Notice {
    async fn handle(self, recorded: Inject<Recorded>, attempt: &Attempt) -> openrust::Result<()> {
        recorded.0.lock().unwrap().push((
            attempt.id(),
            attempt.connection().into(),
            attempt.queue().into(),
            attempt.number(),
            self.message,
        ));
        Ok(())
    }
}

#[derive(queue::Queueable)]
struct IsolatedProbe;

#[queue::job(name = "test.typed.isolated")]
impl IsolatedProbe {
    async fn handle(self, attempt: &Attempt) -> openrust::Result<()> {
        assert_eq!(attempt.connection(), "offline");
        assert_eq!(attempt.queue(), "default");
        assert_eq!(attempt.number(), 1);
        attempt.fail(openrust::fail("superseded"));
        attempt.delete();
        Ok(())
    }
}

#[tokio::test]
async fn isolated_attempts_do_not_resolve_a_delivery_driver() {
    use openrust::testing::RunsJobs;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"env":"testing","locale":"en"})),
                    (
                        "queue".into(),
                        json!({"default":"offline","connections":{"offline":{"driver":"null"}}}),
                    ),
                ]
                .into())
            })
            .with_services(|services| {
                services.instance(Recorded::default());
            })
    })
    .unwrap();
    // 启动时校验连接配置，只有实际解析驱动才会调用工厂。
    app.boot().await.unwrap();
    let manager = app.app().make::<queue::QueueManager>().await.unwrap();
    let resolutions = Arc::new(AtomicUsize::new(0));
    let calls = Arc::clone(&resolutions);
    manager.extend("null", move |_, _, _| {
        calls.fetch_add(1, Ordering::Relaxed);
        Err(queue::QueueError::InvalidConfiguration)
    });
    app.app()
        .job(IsolatedProbe)
        .attempt(0)
        .await
        .assert_deleted();
    app.app()
        .job(Notice {
            message: "local".into(),
        })
        .await
        .assert_succeeded();
    let recorded = app.app().make::<Recorded>().await.unwrap();
    let entries = recorded.0.lock().unwrap();
    assert_eq!(entries[0].1, "offline");
    assert_eq!(entries[0].2, "notices");
    assert_eq!(resolutions.load(Ordering::Relaxed), 0);
    assert!(manager.connection(None).is_err());
    assert_eq!(resolutions.load(Ordering::Relaxed), 1);
}

#[tokio::test]
async fn borrowed_dispatch_captures_route_payload_and_call_site_before_polling() {
    use openrust::contracts::foundation::Application as _;

    let mut app = TestApp::create(|builder| builder.with_config(database_config)).unwrap();
    app.boot().await.unwrap();
    let mut other = TestApp::create(|builder| builder.with_config(database_config)).unwrap();
    other.boot().await.unwrap();
    let config = app.app().config().unwrap();
    app.app()
        .scope(async {
            let fake = queue::fake();
            let mut job = ChainRecord("before".into());
            let caller = std::panic::Location::caller();
            let pending = queue::dispatch_borrowed(&job, None, None, caller);
            job.0 = "after".into();
            config.set("queue.default", json!("alternate")).unwrap();
            let id = other
                .app()
                .scope(async {
                    let other_fake = queue::fake();
                    let id = pending.await.unwrap();
                    other_fake.assert_nothing_pushed();
                    id
                })
                .await;
            let next = queue::dispatch_borrowed(&job, None, Some("other"), caller)
                .await
                .unwrap();
            assert_ne!(id, next);
            let records = fake.pushed::<ChainRecord>();
            assert_eq!(records.len(), 2);
            assert_eq!(records[0].id(), id);
            assert_eq!(records[0].job().0, "before");
            assert_eq!(records[0].queue(), "people");
            assert_eq!(records[0].connection(), "database");
            assert_eq!(records[1].id(), next);
            assert_eq!(records[1].job().0, "after");
            assert_eq!(records[1].queue(), "other");
            assert_eq!(records[1].connection(), "alternate");
            let error = queue::dispatch_borrowed(&job, Some("missing"), None, caller)
                .await
                .unwrap_err();
            assert_eq!(error.location(), Some(caller));
            assert!(error.to_string().contains("missing"), "{error}");
            fake.assert_pushed_times::<ChainRecord>(2);
        })
        .await;
}

#[tokio::test]
async fn scheduled_typed_jobs_use_fresh_ids_and_the_selected_queue() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"env":"testing","locale":"en"})),
                    ("cache".into(), json!({"default":"array","stores":{"array":{"driver":"array"}}})),
                    ("queue".into(), json!({"default":"sync","connections":{"sync":{"driver":"sync"},"alternate":{"driver":"sync"}}})),
                ].into())
            })
            .with_services(|services| { services.instance(Recorded::default()); })
            .with_schedule(|schedule, _| {
                schedule.job(Notice { message: "default".into() });
                schedule.job(Notice { message: "routed".into() })
                    .name("routed notices")
                    .on_connection("alternate")
                    .on_queue("scheduled");
                schedule.job(Notice { message: "unreachable".into() })
                    .name("unknown connection")
                    .on_connection("missing");
            })
    }).unwrap();

    let listed = app.artisan(["schedule:list", "--json"]).await;
    listed.assert_successful();
    assert!(listed.stdout.contains(Notice::NAME));
    assert!(listed.stdout.contains("routed notices"));

    for _ in 0..2 {
        let run = app.artisan(["schedule:run"]).await;
        run.assert_exit_code(1);
        assert!(run.stderr.contains("missing"), "{}", run.stderr);
    }
    let recorded = app.app().make::<Recorded>().await.unwrap();
    let records = recorded.0.lock().unwrap().clone();
    assert_eq!(records.len(), 4);
    assert_eq!(
        records
            .iter()
            .map(|row| row.0)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        4
    );
    for window in records.as_chunks::<2>().0 {
        assert_eq!(
            (
                window[0].1.as_str(),
                window[0].2.as_str(),
                window[0].4.as_str()
            ),
            ("sync", "notices", "default")
        );
        assert_eq!(
            (
                window[1].1.as_str(),
                window[1].2.as_str(),
                window[1].4.as_str()
            ),
            ("alternate", "scheduled", "routed")
        );
    }

    for queue_override in [true, false] {
        let mut invalid = TestApp::create(|builder| {
            builder.with_schedule(move |schedule, _| {
                let task = schedule.call(|| async {});
                if queue_override {
                    task.on_queue("wrong");
                } else {
                    task.on_connection("sync");
                }
            })
        })
        .unwrap();
        let rejected = invalid.artisan(["schedule:list", "--json"]).await;
        assert_ne!(rejected.status, 0);
        assert!(rejected.stderr.contains(if queue_override {
            "on_queue"
        } else {
            "on_connection"
        }));
    }
}

#[tokio::test]
async fn typed_job_dispatches_through_the_actual_http_queue() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    ("queue".into(), json!({"default":"sync"})),
                ]
                .into())
            })
            .with_services(|services| {
                services.instance(Recorded::default());
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/typed-job", || async {
                    let id = Notice {
                        message: "hello".into(),
                    }
                    .dispatch()
                    .await?;
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        id,
                    )?)
                })?;
                Ok(())
            }))
    })
    .unwrap();
    let id: JobId = app.get("/typed-job").await.unwrap().try_json().unwrap();
    let recorded = app.app().make::<Recorded>().await.unwrap();
    assert_eq!(Notice::NAME, "test.typed.notice");
    let options: JobOptions = Notice::options();
    assert_eq!(options.max_tries, Some(3));
    assert_eq!(options.max_exceptions, Some(2));
    assert_eq!(
        options.backoff,
        vec![
            std::time::Duration::from_secs(1),
            std::time::Duration::from_secs(5)
        ]
    );
    assert_eq!(
        *recorded.0.lock().unwrap(),
        vec![(id, "sync".into(), "notices".into(), 1, "hello".into())]
    );
    app.app()
        .scope(async {
            Notice {
                message: "sync".into(),
            }
            .dispatch_sync()
            .await
            .unwrap();
        })
        .await;
    assert_eq!(recorded.0.lock().unwrap()[1].4, "sync");
}

#[openrust::model::model(table = "typed_job_people")]
struct Person {
    id: i64,
    name: String,
}

#[tokio::test]
async fn model_events_without_listeners_record_only_committed_changes() {
    use openrust::{
        event,
        model::{Created, Deleted, Updated, without_events},
    };

    let mut app = TestApp::create(|builder| builder.with_config(database_config)).unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let db = Db::connection(None).unwrap();
            db.unprepared(
                "CREATE TABLE typed_job_people (id BIGINT PRIMARY KEY, name VARCHAR(100) NOT NULL)",
            )
            .await
            .unwrap();
            let events = event::fake();
            let mut tx = Db::begin_transaction().await.unwrap();
            tx.scope(async |_| {
                Person::create().id(1).name("first").await?;
                Ok(())
            })
            .await
            .unwrap();
            tx.begin_transaction().await.unwrap();
            tx.scope(async |_| {
                let mut person = Person::find_or_fail(1).await?;
                person.update().name("discarded").await?;
                person.delete().await?;
                Ok(())
            })
            .await
            .unwrap();
            tx.roll_back(Some(1)).await.unwrap();
            events.assert_nothing_dispatched();
            tx.commit().await.unwrap();
            events
                .assert_dispatched_times::<Created<Person>>(1)
                .assert_dispatched_where::<Created<Person>>(|e| e.model.name == "first")
                .assert_not_dispatched::<Updated<Person>>()
                .assert_not_dispatched::<Deleted<Person>>();

            let mut person = Person::find_or_fail(1).await.unwrap();
            person.update().name("first").await.unwrap();
            without_events(async { person.update().name("silent").await.unwrap() }).await;
            assert_eq!(Person::find_or_fail(1).await.unwrap().name, "silent");
            events.assert_not_dispatched::<Updated<Person>>();
            person.update().name("published").await.unwrap();
            person.delete().await.unwrap();
            events
                .assert_dispatched_times::<Updated<Person>>(1)
                .assert_dispatched_where::<Updated<Person>>(|e| {
                    e.model.name == "published" && e.changes.columns().eq(["name"])
                })
                .assert_dispatched_times::<Deleted<Person>>(1)
                .assert_dispatched_where::<Deleted<Person>>(|e| e.model.id == 1);
            db.unprepared("DROP TABLE typed_job_people").await.unwrap();
        })
        .await;
}

mod prelude_consumer {
    use super::{ContextProbe, Person, database_config};
    use openrust::{database::Db, testing::prelude::*};

    #[tokio::test]
    async fn testing_prelude_supplies_model_list_and_job_methods() {
        let mut app = TestApp::create(|builder| builder.with_config(database_config)).unwrap();
        app.boot().await.unwrap();
        app.app().scope(async {
            let connection = Db::connection(None).unwrap();
            connection.unprepared("CREATE TABLE typed_job_people (id BIGINT PRIMARY KEY, name VARCHAR(100) NOT NULL)").await.unwrap();
            connection.unprepared("INSERT INTO typed_job_people (id, name) VALUES (1, 'Ada'), (2, 'Grace')").await.unwrap();
            let models = Person::query().order_by("id").get().await.unwrap();
            assert_eq!(models.keys(), vec![1_i64.into(), 2_i64.into()]);
            ContextProbe.dispatch_sync().await.unwrap();
            connection.unprepared("DROP TABLE typed_job_people").await.unwrap();
        }).await;
    }
}

#[tokio::test]
async fn delivery_placement_resolves_each_default_independently() {
    use openrust::contracts::foundation::Application as _;
    let mut app = TestApp::create(|builder| builder.with_config(database_config)).unwrap();
    app.boot().await.unwrap();
    let services = app.app().container();
    let mut placement = queue::Placement::default();
    assert_eq!(
        placement.resolve(services, None, None).unwrap(),
        ("database".to_owned(), "default".to_owned())
    );
    placement.queue = Some("priority".into());
    assert_eq!(
        placement
            .resolve(services, Some("alternate"), Some("mail"))
            .unwrap(),
        ("alternate".to_owned(), "priority".to_owned())
    );
    placement.connection = Some("database".into());
    placement.queue = None;
    assert_eq!(
        placement
            .resolve(services, Some("alternate"), Some("mail"))
            .unwrap(),
        ("database".to_owned(), "mail".to_owned())
    );
    placement.connection = Some("not-configured".into());
    assert!(placement.resolve(services, Some("database"), None).is_err());
}

#[tokio::test]
async fn worker_checks_the_dispatch_clock_at_the_retry_deadline_and_after_rollback() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
            .with_services(|services| {
                services.instance(Recorded::default());
            })
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let at = |time: &str| {
        openrust::support::Date::from_utc(
            time.parse().unwrap(),
            openrust::support::DateTimezone::UTC,
        )
    };
    app.travel_to(at("2033-05-18T12:00:00.500Z"));
    app.app()
        .scope(async {
            for message in ["rollback", "before", "expired"] {
                Notice {
                    message: message.into(),
                }
                .dispatch()
                .await
                .unwrap();
            }
        })
        .await;
    for (now, expected) in [
        ("2033-05-18T11:59:59.500Z", "success"),
        ("2033-05-18T12:01:00.499Z", "success"),
        ("2033-05-18T12:01:00.500Z", "failed"),
    ] {
        app.travel_to(at(now));
        let output = app
            .artisan([
                "queue:work",
                "database",
                "--queue=notices",
                "--once",
                "--json",
                "--force",
            ])
            .await;
        output.assert_successful();
        let row: serde_json::Value =
            serde_json::from_str(output.stdout.lines().last().unwrap()).unwrap();
        assert_eq!(row["status"], expected, "{now}: {row}");
    }
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 1);
        })
        .await;
}

#[tokio::test]
async fn queue_fake_uses_application_time_for_absolute_delays() {
    use openrust::time::{Timestamp, ToSpan};
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app.travel_to(openrust::support::Date::from_utc(
        "2033-05-18T12:00:00Z".parse().unwrap(),
        openrust::support::DateTimezone::UTC,
    ));
    app.app()
        .scope(async {
            let fake = queue::fake();
            for (message, at) in [
                ("future", "2033-05-18T12:00:07Z"),
                ("past", "2033-05-18T11:59:59Z"),
            ] {
                Notice {
                    message: message.into(),
                }
                .dispatch()
                .delay(at.parse::<Timestamp>().unwrap())
                .await
                .unwrap();
            }
            Notice {
                message: "relative".into(),
            }
            .dispatch()
            .delay(3.seconds())
            .await
            .unwrap();
            fake.assert_pushed_times::<Notice>(3)
                .assert_pushed_where::<Notice>(|job| {
                    job.message == "future" && job.delay() == 7.seconds()
                })
                .assert_pushed_where::<Notice>(|job| {
                    job.message == "past" && job.delay() == 0.seconds()
                })
                .assert_pushed_where::<Notice>(|job| {
                    job.message == "relative" && job.delay() == 3.seconds()
                });
        })
        .await;
}

#[tokio::test]
async fn typed_queue_fake_records_http_dispatch_and_restores_nested_selection() {
    use openrust::time::ToSpan;
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    ("queue".into(), json!({"default":"sync"})),
                ]
                .into())
            })
            .with_services(|services| {
                services.instance(Recorded::default());
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/fake-job", || async {
                    let id = Notice {
                        message: "http".into(),
                    }
                    .dispatch()
                    .on_queue("notices")
                    .await?;
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        id,
                    )?)
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.boot().await.unwrap();
    let outer = app.app().scope(async { queue::fake() }).await;
    let response = app.get("/fake-job").await.unwrap();
    assert_eq!(response.status(), 200, "{}", response.text());
    let id: JobId = response.try_json().unwrap();
    outer
        .assert_pushed::<Notice>()
        .assert_pushed_times::<Notice>(1)
        .assert_pushed_where::<Notice>(|job| {
            job.id() == id
                && job.message == "http"
                && job.connection() == "sync"
                && job.queue() == "notices"
        })
        .assert_pushed_without_chain::<Notice>();
    app.app()
        .scope(async {
            let inner = queue::fake().only::<Notice>().except::<Notice>();
            Notice {
                message: "real".into(),
            }
            .dispatch_sync()
            .await
            .unwrap();
            inner.assert_nothing_pushed().assert_not_pushed::<Notice>();
            drop(inner);
            queue::chain(Notice {
                message: "head".into(),
            })
            .then(Notice {
                message: "tail".into(),
            })
            .delay(3.seconds())
            .await
            .unwrap();
        })
        .await;
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        outer.assert_chained::<(Notice, IsolatedProbe)>();
    }))
    .unwrap_err();
    let message = failure.downcast_ref::<String>().unwrap();
    assert!(message.contains(r#"["test.typed.notice"]"#));
    assert!(!message.contains("head") && !message.contains("tail"));
    outer
        .assert_pushed_times::<Notice>(2)
        .assert_chained::<(Notice, Notice)>()
        .assert_not_pushed_where::<Notice>(|job| job.message == "real")
        .assert_pushed_where::<Notice>(|job| {
            job.message == "head"
                && job.delay() == 3.seconds()
                && job.chain().names() == [Notice::NAME]
                && job.chain().get::<Notice>(0).unwrap().message == "tail"
        });
    let recorded = app.app().make::<Recorded>().await.unwrap();
    assert_eq!(recorded.0.lock().unwrap().len(), 1);
    drop(outer);
    app.app()
        .scope(async {
            Notice {
                message: "restored".into(),
            }
            .dispatch_sync()
            .await
            .unwrap();
        })
        .await;
    assert_eq!(recorded.0.lock().unwrap().len(), 2);
}

#[derive(queue::Queueable)]
struct RecordPerson {
    person: Person,
    fail: bool,
}

#[derive(queue::Queueable)]
struct TypedPersonEvent {
    person: Person,
    enabled: bool,
}

struct TypedPersonListener;

impl openrust::event::QueuedListener for TypedPersonListener {
    type Event = TypedPersonEvent;
    const NAME: &'static str = "test.typed.person-listener";
    fn options() -> JobOptions {
        JobOptions::new().queue("people").tries(2)
    }
    fn should_queue(event: &Self::Event) -> bool {
        event.enabled
    }
    async fn handle(
        event: openrust::event::Event<Self::Event>,
        attempt: &Attempt,
    ) -> openrust::Result<()> {
        assert_eq!(attempt.queue(), "people");
        ChainRecord(event.person.name.clone()).handle().await
    }
}

struct TypedEventProvider;

impl openrust::support::ServiceProvider for TypedEventProvider {
    fn boot<'a>(
        &'a mut self,
        _: &'a openrust::Application,
    ) -> openrust::http::HttpFuture<'a, openrust::support::ProviderResult> {
        Box::pin(async move {
            openrust::support::facades::Event::dispatcher()?
                .listen_queued::<TypedPersonListener>()?;
            Ok(())
        })
    }
}

struct TypedSyncEvent(&'static str);

#[derive(openrust::event::Event)]
struct DiscoveredEvent(&'static str);

#[openrust::event::listener]
async fn discovered_listener(
    event: openrust::event::Event<DiscoveredEvent>,
    records: Inject<MiddlewareEvents>,
) {
    records
        .0
        .lock()
        .unwrap()
        .push(format!("discovered:{}", event.0));
}

#[derive(openrust::event::Event)]
#[event(at_dispatch)]
struct ImmediateEvent;

#[derive(openrust::event::Event)]
struct FakeEvent(u64);

#[tokio::test]
async fn typed_event_fake_records_http_and_artisan_in_its_application() {
    use openrust::event;

    fn application() -> TestApp {
        TestApp::create(|builder| {
            builder
                .with_services(|services| {
                    services.instance(MiddlewareEvents::default());
                })
                .with_events(|events, _| {
                    events.listen(
                        |event: event::Event<FakeEvent>, records: Inject<MiddlewareEvents>| async move {
                            records.0.lock().unwrap().push(event.0.to_string());
                        },
                    );
                })
                .with_route_files(Routing::default().web(|| {
                    Route::get("/fake-event", || async {
                        FakeEvent(1).dispatch().await?;
                        FakeEvent(2).dispatch_background()?;
                        Ok::<_, openrust::Error>("ok")
                    })?;
                    Ok(())
                }))
                .with_artisan_commands(|artisan| {
                    artisan.command_with(
                        "fixture:event-fake",
                        openrust::console::AsyncCommandCallback::new(|_, _, _| {
                            Box::pin(async {
                                FakeEvent(3).dispatch().await.map_err(|error| {
                                    openrust::console::ConsoleError::new(error.to_string())
                                })?;
                                Ok(0)
                            })
                        }),
                    )?;
                    Ok(())
                })
        })
        .unwrap()
    }

    let mut first = application();
    let mut second = application();
    first.boot().await.unwrap();
    second.boot().await.unwrap();
    let outer = first.app().scope(async { event::fake() }).await;
    let inner = first.app().scope(async { event::fake() }).await;
    drop(outer);
    first.get("/fake-event").await.unwrap().assert_ok();
    first
        .artisan(["fixture:event-fake"])
        .await
        .assert_successful();
    second
        .artisan(["fixture:event-fake"])
        .await
        .assert_successful();
    inner
        .assert_dispatched_times::<FakeEvent>(3)
        .assert_dispatched_where::<FakeEvent>(|event| {
            inner.dispatched::<FakeEvent>().len() == 3 && event.0 == 2
        });
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        inner.assert_dispatched::<ImmediateEvent>();
    }))
    .unwrap_err();
    let message = failure.downcast_ref::<String>().unwrap();
    assert!(message.contains("ImmediateEvent") && message.contains("FakeEvent"));
    let first_records = first.app().make::<MiddlewareEvents>().await.unwrap();
    let second_records = second.app().make::<MiddlewareEvents>().await.unwrap();
    assert!(first_records.0.lock().unwrap().is_empty());
    assert_eq!(*second_records.0.lock().unwrap(), ["3"]);
    drop(inner);
    first
        .artisan(["fixture:event-fake"])
        .await
        .assert_successful();
    assert_eq!(*first_records.0.lock().unwrap(), ["3"]);
}

#[tokio::test]
async fn typed_event_fake_records_transaction_and_background_dispatch() {
    use openrust::event;
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_services(|services| {
                services.instance(MiddlewareEvents::default());
            })
            .with_events(|events, _| {
                events.listen(
                    |event: event::Event<FakeEvent>, records: Inject<MiddlewareEvents>| async move {
                        records.0.lock().unwrap().push(event.0.to_string());
                    },
                );
            })
    })
    .unwrap();
    app.boot().await.unwrap();
    let records = app.app().make::<MiddlewareEvents>().await.unwrap();
    app.app()
        .scope(async {
            let events = event::fake();
            let mut tx = Db::begin_transaction().await.unwrap();
            tx.scope_boxed(|_| {
                Box::pin(async {
                    FakeEvent(1).dispatch().await.unwrap();
                    ImmediateEvent.dispatch().await.unwrap();
                    FakeEvent(2).dispatch_background().unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
            events
                .assert_not_dispatched::<FakeEvent>()
                .assert_dispatched::<ImmediateEvent>();
            tx.roll_back(None).await.unwrap();
            events.assert_not_dispatched::<FakeEvent>();
            let mut tx = Db::begin_transaction().await.unwrap();
            tx.scope_boxed(|_| {
                Box::pin(async {
                    FakeEvent(3).dispatch().await.unwrap();
                    FakeEvent(4).dispatch_background().unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
            events.assert_not_dispatched::<FakeEvent>();
            tx.commit().await.unwrap();
            FakeEvent(5).dispatch_background().unwrap();
            events
                .assert_dispatched_times::<FakeEvent>(3)
                .assert_dispatched_where::<FakeEvent>(|event| event.0 == 4)
                .assert_not_dispatched_where::<FakeEvent>(|event| event.0 == 2);
            assert_eq!(
                events
                    .dispatched::<FakeEvent>()
                    .iter()
                    .map(|event| event.0)
                    .collect::<Vec<_>>(),
                [3, 4, 5]
            );
            let nested = event::fake().only::<ImmediateEvent>().except::<FakeEvent>();
            FakeEvent(6).dispatch().await.unwrap();
            nested.assert_nothing_dispatched();
            assert_eq!(*records.0.lock().unwrap(), ["6"]);
            drop(nested);
            FakeEvent(7).dispatch().await.unwrap();
            events.assert_dispatched_times::<FakeEvent>(4);
            let snapshot = events.dispatched::<FakeEvent>();
            drop(events);
            FakeEvent(8).dispatch().await.unwrap();
            assert_eq!(snapshot.last().unwrap().0, 7);
            assert_eq!(*records.0.lock().unwrap(), ["6", "8"]);
            let final_fake = event::fake();
            app.app().begin_shutdown();
            assert!(FakeEvent(9).dispatch_background().is_err());
            final_fake.assert_nothing_dispatched();
        })
        .await;
}

#[derive(openrust::event::Event)]
struct BackgroundEvent(&'static str);

#[tokio::test]
async fn typed_background_event_waits_for_commit_and_finishes_at_shutdown() {
    use openrust::event;
    use std::sync::Arc;
    use tokio::sync::Notify;
    let gate = Arc::new(Notify::new());
    let entered = Arc::new(Notify::new());
    let finished = Arc::new(Notify::new());
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_services(|services| {
                services.instance(MiddlewareEvents::default());
            })
            .with_events({
                let gate = gate.clone();
                let entered = entered.clone();
                let finished = finished.clone();
                move |events, _| {
                    events.listen_at_dispatch(
                        move |event: event::Event<BackgroundEvent>,
                              records: Inject<MiddlewareEvents>| {
                            let gate = gate.clone();
                            let entered = entered.clone();
                            let finished = finished.clone();
                            async move {
                                records.0.lock().unwrap().push(event.0.into());
                                if event.0 == "commit" {
                                    entered.notify_one();
                                    gate.notified().await;
                                    finished.notify_one();
                                }
                            }
                        },
                    );
                }
            })
    })
    .unwrap();
    app.boot().await.unwrap();
    let records = app.app().make::<MiddlewareEvents>().await.unwrap();
    app.app()
        .scope(async {
            let mut transaction = Db::begin_transaction().await.unwrap();
            transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        BackgroundEvent("rollback").dispatch_background().unwrap();
                        Ok(())
                    })
                })
                .await
                .unwrap();
            transaction.roll_back(None).await.unwrap();
            let mut transaction = Db::begin_transaction().await.unwrap();
            transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        BackgroundEvent("commit").dispatch_background().unwrap();
                        Ok(())
                    })
                })
                .await
                .unwrap();
            assert!(records.0.lock().unwrap().is_empty());
            app.app().begin_shutdown();
            transaction.commit().await.unwrap();
            assert!(event::dispatch_background(BackgroundEvent("rejected")).is_err());
        })
        .await;
    tokio::time::timeout(std::time::Duration::from_secs(5), entered.notified())
        .await
        .unwrap();
    assert_eq!(*records.0.lock().unwrap(), ["commit"]);
    gate.notify_one();
    app.app().finish_background().await;
    tokio::time::timeout(std::time::Duration::from_secs(5), finished.notified())
        .await
        .unwrap();
}

#[tokio::test]
async fn typed_background_event_shutdown_cancels_and_drops_payload() {
    use openrust::event;
    use std::sync::Arc;
    use tokio::sync::Notify;

    struct Payload(Arc<Notify>);
    impl Drop for Payload {
        fn drop(&mut self) {
            self.0.notify_one();
        }
    }
    let entered = Arc::new(Notify::new());
    let dropped = Arc::new(Notify::new());
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    ("server".into(), json!({"shutdown_timeout":0})),
                ]
                .into())
            })
            .with_events({
                let entered = entered.clone();
                move |events, _| {
                    events.listen(move |_: event::Event<Payload>| {
                        let entered = entered.clone();
                        async move {
                            entered.notify_one();
                            std::future::pending::<()>().await;
                        }
                    });
                }
            })
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            event::dispatch_background(Payload(dropped.clone())).unwrap();
        })
        .await;
    tokio::time::timeout(std::time::Duration::from_secs(5), entered.notified())
        .await
        .unwrap();
    app.app().finish_background().await;
    tokio::time::timeout(std::time::Duration::from_secs(5), dropped.notified())
        .await
        .unwrap();
}

#[cfg(unix)]
#[derive(openrust::event::Event)]
struct ProcessBackgroundEvent;

#[derive(Debug)]
struct BackgroundFailure;

impl std::fmt::Display for BackgroundFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("background listener failure")
    }
}

impl std::error::Error for BackgroundFailure {}

#[tokio::test]
async fn typed_background_event_reports_listener_errors_and_panics() {
    use openrust::{contracts::debug::Exception, errors::Panic, event};

    let mut app = TestApp::create(|builder| {
        builder.with_events(|events, _| {
            events.listen(|event: event::Event<bool>| async move {
                if *event {
                    panic!("background listener panic");
                }
                Err::<(), openrust::Error>(BackgroundFailure.into())
            });
        })
    })
    .unwrap();
    let fake = app.fake_exceptions(&[]).await.unwrap();
    app.app()
        .scope(async {
            event::dispatch_background(false).unwrap();
            event::dispatch_background(true).unwrap();
        })
        .await;
    app.app().finish_background().await;
    fake.assert_reported_count(2);
    let reports = fake.reported();
    assert!(reports.iter().any(|report| {
        Exception::Error(report)
            .downcast_ref::<BackgroundFailure>()
            .is_some()
    }));
    let panic = reports
        .iter()
        .find_map(|report| Exception::Error(report).downcast_ref::<Panic>())
        .expect("应保留监听器 panic");
    assert!(panic.to_string().contains("background listener panic"));
    assert!(panic.location().is_some());
}

#[cfg(unix)]
async fn wait_background_marker(root: &std::path::Path, name: &str) {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while !root.join(name).exists() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("未收到后台事件标记 {name}"));
}

#[cfg(unix)]
#[tokio::test]
async fn typed_background_event_real_http_and_artisan_wait_on_shutdown() {
    use tokio::io::{AsyncBufReadExt, BufReader};
    for mode in ["http", "artisan", "cutoff", "prerender"] {
        let root = tempfile::tempdir().unwrap();
        let marker = root.path().join("storage/framework/down");
        if mode == "prerender" {
            std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
            std::fs::write(
                &marker,
                json!({"template":"<h1>Booting</h1>", "status":503}).to_string(),
            )
            .unwrap();
        }
        let mut child = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "typed_background_process_fixture",
                "--nocapture",
            ])
            .env("TYPED_BACKGROUND_ROOT", root.path())
            .env("TYPED_BACKGROUND_MODE", mode)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut pending_request = None;
        if mode != "artisan" {
            let url = tokio::time::timeout(std::time::Duration::from_secs(10), async {
                loop {
                    let line = lines
                        .next_line()
                        .await
                        .unwrap()
                        .expect("HTTP 子进程在监听前退出");
                    if let Some((_, url)) = line.split_once("Server running on ") {
                        break url.to_owned();
                    }
                }
            })
            .await
            .unwrap();
            if mode == "prerender" {
                let response = reqwest::get(format!("{url}/")).await.unwrap();
                assert_eq!(response.status(), 503);
                assert!(response.text().await.unwrap().contains("Booting"));
                std::fs::remove_file(&marker).unwrap();
            }
            if matches!(mode, "cutoff" | "prerender") {
                pending_request = Some(tokio::spawn(reqwest::get(format!(
                    "{url}/background-cutoff"
                ))));
                wait_background_marker(root.path(), "request-entered").await;
            } else {
                let response = reqwest::get(format!("{url}/background-event"))
                    .await
                    .unwrap();
                assert_eq!(response.status(), 200);
            }
        }
        wait_background_marker(root.path(), "entered").await;
        let stopping = tokio::time::Instant::now();
        if mode != "artisan" {
            let status = std::process::Command::new("kill")
                .args(["-TERM", &child.id().unwrap().to_string()])
                .status()
                .unwrap();
            assert!(status.success());
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert!(
            child.try_wait().unwrap().is_none(),
            "{mode} 应等待在途后台事件"
        );
        if matches!(mode, "cutoff" | "prerender") {
            let response =
                tokio::time::timeout(std::time::Duration::from_secs(4), pending_request.unwrap())
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap();
            assert_eq!(response.status(), 503);
            let status = tokio::time::timeout(std::time::Duration::from_secs(4), child.wait())
                .await
                .unwrap()
                .unwrap();
            assert!(status.success());
            assert!(stopping.elapsed() < std::time::Duration::from_secs(4));
            assert!(root.path().join("background-dropped").exists());
            assert!(root.path().join("request-dropped").exists());
            assert!(!root.path().join("finished").exists());
            continue;
        }
        std::fs::write(root.path().join("release"), b"release").unwrap();
        let status = tokio::time::timeout(std::time::Duration::from_secs(10), child.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(status.success(), "{mode}: {status}");
        assert_eq!(
            std::fs::read_to_string(root.path().join("finished")).unwrap(),
            mode
        );
    }
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "由后台事件实际进程消费者启动"]
async fn typed_background_process_fixture() {
    use openrust::{
        event::Event,
        log::context::Context,
        support::facades::{App, Artisan},
    };
    let root = std::path::PathBuf::from(std::env::var_os("TYPED_BACKGROUND_ROOT").unwrap());
    let mode = std::env::var("TYPED_BACKGROUND_MODE").unwrap();
    struct SlowBoot;
    impl openrust::support::ServiceProvider for SlowBoot {
        fn boot<'a>(
            &'a mut self,
            _: &'a openrust::Application,
        ) -> openrust::http::HttpFuture<'a, openrust::support::ProviderResult> {
            Box::pin(async {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                Ok(())
            })
        }
    }
    struct OnDrop(std::path::PathBuf);
    impl Drop for OnDrop {
        fn drop(&mut self) {
            std::fs::write(&self.0, b"dropped").unwrap();
        }
    }
    let mut builder = openrust::Application::configure_at(root.clone());
    if mode == "prerender" {
        builder = builder.with_providers(vec![Box::new(SlowBoot)]);
    }
    let app = builder
        .with_config(|_, _| {
            Ok([
                (
                    "app".into(),
                    json!({"locale":"en", "host":"127.0.0.1", "port":0}),
                ),
                ("server".into(), json!({"shutdown_timeout": if matches!(std::env::var("TYPED_BACKGROUND_MODE").unwrap().as_str(), "cutoff" | "prerender") { 1 } else { 5 }})),
            ]
            .into())
        })
        .with_events(|events, _| {
            events.listen(|_: Event<ProcessBackgroundEvent>| async {
                let root = App::base_path("").unwrap();
                let _drop_marker = OnDrop(root.join("background-dropped"));
                let mode = Context::get("event-mode").unwrap().unwrap();
                std::fs::write(root.join("entered"), b"entered").unwrap();
                wait_background_marker(&root, "release").await;
                std::fs::write(root.join("finished"), mode.as_str().unwrap()).unwrap();
            });
        })
        .with_route_files(
            Routing::default()
                .web(|| {
                    Route::get("/background-event", || async {
                        Context::add("event-mode", json!("http"))?;
                        ProcessBackgroundEvent.dispatch_background()?;
                        Ok::<_, openrust::Error>(openrust::http::Response::json(
                            openrust::http::StatusCode::OK,
                            json!(true),
                        )?)
                    })?;
                    Route::get("/background-cutoff", || async {
                        let root = App::base_path("").unwrap();
                        let _drop_marker = OnDrop(root.join("request-dropped"));
                        Context::add("event-mode", json!("cutoff"))?;
                        ProcessBackgroundEvent.dispatch_background()?;
                        std::fs::write(root.join("request-entered"), b"entered").unwrap();
                        std::future::pending::<()>().await;
                        Ok::<_, openrust::Error>(openrust::http::Response::json(openrust::http::StatusCode::OK, json!(true))?)
                    })?;
                    Ok(())
                })
                .commands(|| {
                    Artisan::command("event:background", |_| {
                        Context::add("event-mode", json!("artisan")).unwrap();
                        ProcessBackgroundEvent.dispatch_background().unwrap();
                    })?;
                    Ok(())
                }),
        )
        .create();
    if mode != "artisan" {
        app.start().await.unwrap();
    } else {
        assert_eq!(
            app.handle_command(&["event:background".into()])
                .await
                .unwrap(),
            0
        );
    }
}

#[openrust::event::listener]
async fn discovered_immediate_listener(
    _: openrust::event::Event<ImmediateEvent>,
    records: Inject<MiddlewareEvents>,
) {
    records.0.lock().unwrap().push("marked:immediate".into());
}

#[derive(queue::Queueable, openrust::event::Event)]
struct QueuedMacroEvent {
    name: String,
    enabled: bool,
}

#[openrust::event::listener(queued, queue = "people", tries = 2)]
async fn record_queued_macro(
    event: openrust::event::Event<QueuedMacroEvent>,
    attempt: &Attempt,
) -> openrust::Result<()> {
    assert_eq!(attempt.queue(), "people");
    ChainRecord(format!("function:{}", event.name))
        .handle()
        .await
}

struct QueuedMacroListener;

#[openrust::event::listener(
    queued,
    connection = "database",
    queue = "people",
    tries = 2,
    name = "test.queued-macro-listener"
)]
impl QueuedMacroListener {
    fn should_queue(event: &QueuedMacroEvent) -> bool {
        event.enabled
    }

    async fn handle(
        event: openrust::event::Event<QueuedMacroEvent>,
        attempt: &Attempt,
    ) -> openrust::Result<()> {
        assert_eq!(attempt.connection(), "database");
        ChainRecord(format!("impl:{}", event.name)).handle().await
    }
}

#[tokio::test]
async fn typed_event_queued_macro_discovers_and_runs_in_independent_worker() {
    use openrust::{database::migrations::MigrationEntry, event};
    assert!(
        event::__inventory::iter::<event::__Registration>
            .into_iter()
            .any(|entry| (entry.name)() == concat!(module_path!(), "::record_queued_macro"))
    );
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            event::Dispatcher::current()
                .unwrap()
                .discover(env!("CARGO_CRATE_NAME"));
            let fake = queue::fake();
            QueuedMacroEvent {
                name: "disabled".into(),
                enabled: false,
            }
            .dispatch()
            .await
            .unwrap();
            fake.assert_pushed_times::<event::Queued<record_queued_macro>>(1)
                .assert_pushed_times::<event::Queued<QueuedMacroListener>>(0);
            drop(fake);
            QueuedMacroEvent {
                name: "accepted".into(),
                enabled: true,
            }
            .dispatch()
            .await
            .unwrap();
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 2);
        })
        .await;
    for _ in 0..2 {
        let output = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", app.root())
            .kill_on_drop(true)
            .output()
            .await
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                2
            );
            for name in ["function:accepted", "impl:accepted"] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
        })
        .await;
}

#[derive(queue::Queueable, openrust::event::Event)]
#[event(at_dispatch)]
struct ImmediateQueuedEvent {
    name: String,
}

struct ImmediateQueuedListener;

#[openrust::event::listener(queued, queue = "people")]
impl ImmediateQueuedListener {
    fn should_queue(event: &ImmediateQueuedEvent) -> bool {
        assert!(Db::has_active_transaction().unwrap());
        let root = openrust::support::facades::App::base_path("").unwrap();
        std::fs::File::create_new(root.join(&event.name)).unwrap();
        true
    }

    async fn handle(event: openrust::event::Event<ImmediateQueuedEvent>) -> openrust::Result<()> {
        ChainRecord(event.name.clone()).handle().await
    }
}

#[tokio::test]
async fn typed_event_at_dispatch_checks_the_listener_before_queue_commit() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut config = database_config(root, env)?;
                config.get_mut("queue").unwrap()["connections"]["database"]["after_commit"] =
                    json!(true);
                Ok(config)
            })
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            openrust::event::Dispatcher::current()
                .unwrap()
                .discover(env!("CARGO_CRATE_NAME"));
            for name in ["rolled-back", "committed"] {
                let mut transaction = Db::begin_transaction().await.unwrap();
                transaction
                    .scope_boxed(|_| {
                        Box::pin(async move {
                            ImmediateQueuedEvent { name: name.into() }
                                .dispatch()
                                .await
                                .unwrap();
                            assert_eq!(Db::table("jobs")?.count().await?, 0);
                            Ok(())
                        })
                    })
                    .await
                    .unwrap();
                // 判断已发生，连接的提交回调还不能被 Worker 看见。
                assert!(app.root().join(name).is_file());
                if name == "rolled-back" {
                    transaction.roll_back(None).await.unwrap();
                    assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
                } else {
                    transaction.commit().await.unwrap();
                    assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 1);
                }
            }
        })
        .await;
    run_typed_worker_once(app.root(), None).await;
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            let records = Db::table("typed_job_records").unwrap();
            assert_eq!(records.count().await.unwrap(), 1);
            assert_eq!(
                records
                    .r#where("name", "=", "committed")
                    .count()
                    .await
                    .unwrap(),
                1
            );
        })
        .await;
}

#[derive(serde::Deserialize)]
struct ListenerSettings {
    locale: String,
}

impl openrust::config::ConfigSection for ListenerSettings {
    const KEY: &'static str = "app";
}

#[derive(queue::Queueable, openrust::event::Event)]
struct HookEvent {
    key: String,
    name: String,
}

struct HookMiddleware(String);

impl queue::Middleware for HookMiddleware {
    async fn handle(self, _: &Attempt, next: queue::Next) -> openrust::Result<()> {
        ChainRecord(format!("before:{}", self.0)).handle().await?;
        let result = next.run().await;
        ChainRecord(format!("after:{}", self.0)).handle().await?;
        result
    }
}

struct HookListener;

#[openrust::event::listener(queued, queue = "people", connection = "database", tries = 1, delay = 2.seconds(), debounce_for = 2.seconds(), max_wait = 5.seconds(), timeout = 20.seconds(), backoff = [1.seconds()], max_errors = 1)]
impl HookListener {
    fn debounce_id(event: &HookEvent) -> &str {
        &event.key
    }

    fn middleware(event: &HookEvent) -> impl queue::IntoMiddleware {
        (
            HookMiddleware(event.name.clone()),
            (event.name == "skip").then_some(SkipWork),
        )
    }

    async fn handle(
        event: openrust::event::Event<HookEvent>,
        manager: Inject<openrust::database::DatabaseManager>,
        section: openrust::config::Section<ListenerSettings>,
        attempt: &Attempt,
    ) -> openrust::Result<()> {
        assert_eq!(attempt.queue(), "people");
        assert_eq!(section.locale, "en");
        manager.connection(None)?;
        if event.name == "fail" {
            return Err(openrust::fail("listener fixture failure"));
        }
        ChainRecord(format!("handle:{}", event.name)).handle().await
    }

    async fn failed(
        event: openrust::event::Event<HookEvent>,
        error: &openrust::Error,
        attempt: &Attempt,
        section: openrust::config::Section<ListenerSettings>,
    ) -> openrust::Result<()> {
        assert_eq!(attempt.number(), 1);
        assert!(error.to_string().contains("listener fixture failure"));
        ChainRecord(format!("failed:{}:{}", section.locale, event.name))
            .handle()
            .await
    }
}

#[tokio::test]
async fn typed_event_queued_macro_hooks_use_actual_worker() {
    use openrust::{database::migrations::MigrationEntry, event, time::ToSpan};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            event::Dispatcher::current()
                .unwrap()
                .discover(env!("CARGO_CRATE_NAME"));
            let fake = queue::fake();
            HookEvent {
                key: "fake".into(),
                name: "fake".into(),
            }
            .dispatch()
            .await
            .unwrap();
            fake.assert_pushed_where::<event::Queued<HookListener>>(|job| {
                job.connection() == "database"
                    && job.queue() == "people"
                    && job.delay() == 2.seconds()
            });
            drop(fake);
            for (key, name) in [
                ("same", "old"),
                ("same", "latest"),
                ("skip", "skip"),
                ("fail", "fail"),
            ] {
                HookEvent {
                    key: key.into(),
                    name: name.into(),
                }
                .dispatch()
                .await
                .unwrap();
            }
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 4);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                0
            );
        })
        .await;
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    for _ in 0..4 {
        let output = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "typed_worker_fixture",
                    "--ignored",
                    "--nocapture",
                ])
                .env("TYPED_WORKER_ROOT", app.root())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 1);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                8
            );
            for name in [
                "before:latest",
                "handle:latest",
                "after:latest",
                "before:skip",
                "after:skip",
                "before:fail",
                "after:fail",
                "failed:en:fail",
            ] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1,
                    "{name}"
                );
            }
        })
        .await;
}

#[tokio::test]
async fn typed_event_macro_discovers_crate_once_and_derives_dispatch() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_services(|services| {
                services.instance(MiddlewareEvents::default());
            })
    })
    .unwrap();
    app.boot().await.unwrap();
    let records = app.app().make::<MiddlewareEvents>().await.unwrap();
    app.app()
        .scope(async {
            openrust::event::Dispatcher::current()
                .unwrap()
                .discover(env!("CARGO_CRATE_NAME"))
                .discover(env!("CARGO_CRATE_NAME"));
            DiscoveredEvent("first").dispatch().await.unwrap();
            let mut tx = Db::begin_transaction().await.unwrap();
            tx.scope_boxed(|_| {
                Box::pin(async {
                    DiscoveredEvent("rollback").dispatch().await.unwrap();
                    ImmediateEvent.dispatch().await.unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
            assert_eq!(
                *records.0.lock().unwrap(),
                ["discovered:first", "marked:immediate"]
            );
            tx.roll_back(None).await.unwrap();
            assert_eq!(
                *records.0.lock().unwrap(),
                ["discovered:first", "marked:immediate"]
            );
        })
        .await;
}

async fn typed_sync_listener(
    event: openrust::event::Event<TypedSyncEvent>,
    recorded: Inject<MiddlewareEvents>,
) {
    recorded
        .0
        .lock()
        .unwrap()
        .push(format!("deferred:{}", event.0));
}

async fn typed_immediate_listener(
    event: openrust::event::Event<TypedSyncEvent>,
    recorded: Inject<MiddlewareEvents>,
) -> openrust::Result<()> {
    recorded
        .0
        .lock()
        .unwrap()
        .push(format!("immediate:{}", event.0));
    Ok(())
}

#[tokio::test]
async fn typed_sync_event_listeners_respect_transaction_timing() {
    use openrust::event;
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_services(|services| {
                services.instance(MiddlewareEvents::default());
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/typed-event", || async {
                    event::dispatch(TypedSyncEvent("http")).await?;
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        json!(true),
                    )?)
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            event::Dispatcher::current()
                .unwrap()
                .listen(typed_sync_listener)
                .listen_at_dispatch(typed_immediate_listener);
        })
        .await;
    app.get("/typed-event").await.unwrap().assert_ok();
    let recorded = app.app().make::<MiddlewareEvents>().await.unwrap();
    assert_eq!(
        *recorded.0.lock().unwrap(),
        ["deferred:http", "immediate:http"]
    );
    app.app()
        .scope(async {
            let mut tx = Db::begin_transaction().await.unwrap();
            tx.scope_boxed(|_| {
                Box::pin(async {
                    event::dispatch(TypedSyncEvent("rollback")).await.unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
            assert_eq!(
                *recorded.0.lock().unwrap(),
                ["deferred:http", "immediate:http", "immediate:rollback"]
            );
            tx.roll_back(None).await.unwrap();
            let mut tx = Db::begin_transaction().await.unwrap();
            tx.scope_boxed(|_| {
                Box::pin(async {
                    event::dispatch(TypedSyncEvent("commit")).await.unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
            assert_eq!(
                recorded.0.lock().unwrap().last().unwrap(),
                "immediate:commit"
            );
            tx.commit().await.unwrap();
            assert_eq!(
                recorded.0.lock().unwrap().last().unwrap(),
                "deferred:commit"
            );
        })
        .await;
}

#[tokio::test]
async fn typed_event_listener_uses_queueable_models_and_actual_worker() {
    use openrust::{database::migrations::MigrationEntry, event, testing::RunsJobs};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
            .with_providers(vec![Box::new(TypedEventProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            let db = Db::connection(None).unwrap();
            db.unprepared(
                "CREATE TABLE typed_job_people (id BIGINT PRIMARY KEY, name VARCHAR(100) NOT NULL)",
            )
            .await
            .unwrap();
            db.unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            db.unprepared("INSERT INTO typed_job_people (id,name) VALUES (1,'snapshot')")
                .await
                .unwrap();
            let fake = queue::fake();
            event::dispatch(TypedPersonEvent {
                person: Person::find_or_fail(1).await.unwrap(),
                enabled: true,
            })
            .await
            .unwrap();
            event::dispatch(TypedPersonEvent {
                person: Person::find_or_fail(1).await.unwrap(),
                enabled: false,
            })
            .await
            .unwrap();
            fake.assert_pushed_times::<event::Queued<TypedPersonListener>>(1)
                .assert_pushed_where::<event::Queued<TypedPersonListener>>(|job| {
                    job.person.name == "snapshot"
                });
            drop(fake);
            let mut transaction = Db::begin_transaction().await.unwrap();
            transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        event::dispatch(TypedPersonEvent {
                            person: Person::find_or_fail(1).await?,
                            enabled: true,
                        })
                        .await
                        .unwrap();
                        Ok(())
                    })
                })
                .await
                .unwrap();
            transaction.roll_back(None).await.unwrap();
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            let mut transaction = Db::begin_transaction().await.unwrap();
            transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        event::dispatch(TypedPersonEvent {
                            person: Person::find_or_fail(1).await?,
                            enabled: true,
                        })
                        .await
                        .unwrap();
                        assert_eq!(Db::table("jobs")?.count().await?, 0);
                        Ok(())
                    })
                })
                .await
                .unwrap();
            transaction.commit().await.unwrap();
            db.unprepared("UPDATE typed_job_people SET name='current' WHERE id=1")
                .await
                .unwrap();
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 1);
        })
        .await;
    let output = tokio::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "typed_worker_fixture",
            "--ignored",
            "--nocapture",
        ])
        .env("TYPED_WORKER_ROOT", app.root())
        .env("TYPED_EVENT_PROVIDER", "1")
        .kill_on_drop(true)
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let person = app
        .app()
        .scope(async { Person::find_or_fail(1).await.unwrap() })
        .await;
    app.app()
        .job(event::Queued::<TypedPersonListener>::new(
            TypedPersonEvent {
                person,
                enabled: true,
            },
        ))
        .await
        .assert_succeeded();
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .r#where("name", "=", "current")
                    .count()
                    .await
                    .unwrap(),
                2
            );
            let db = Db::connection(None).unwrap();
            db.unprepared("DROP TABLE typed_job_records").await.unwrap();
            db.unprepared("DROP TABLE typed_job_people").await.unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_queue_fake_isolated_between_artisan_applications() {
    fn application() -> TestApp {
        TestApp::create(|builder| {
            builder
                .with_config(|_, _| {
                    Ok([
                        ("app".into(), json!({"locale":"en"})),
                        ("queue".into(), json!({"default":"sync"})),
                    ]
                    .into())
                })
                .with_services(|services| {
                    services.instance(Recorded::default());
                })
                .with_artisan_commands(|artisan| {
                    artisan.command_with(
                        "fixture:queue-fake",
                        openrust::console::AsyncCommandCallback::new(|_, _, _| {
                            Box::pin(async move {
                                Notice {
                                    message: "artisan".into(),
                                }
                                .dispatch_sync()
                                .await
                                .map_err(|error| {
                                    openrust::console::ConsoleError::new(error.to_string())
                                })?;
                                Ok(0)
                            })
                        }),
                    )?;
                    Ok(())
                })
        })
        .unwrap()
    }
    let mut first = application();
    let mut second = application();
    first.boot().await.unwrap();
    second.boot().await.unwrap();
    let first_fake = first.app().scope(async { queue::fake() }).await;
    first
        .artisan(["fixture:queue-fake"])
        .await
        .assert_successful();
    second
        .artisan(["fixture:queue-fake"])
        .await
        .assert_successful();
    first_fake
        .assert_pushed_times::<Notice>(1)
        .assert_pushed_where::<Notice>(|job| job.message == "artisan");
    let first_records = first.app().make::<Recorded>().await.unwrap();
    let second_records = second.app().make::<Recorded>().await.unwrap();
    assert!(first_records.0.lock().unwrap().is_empty());
    assert_eq!(second_records.0.lock().unwrap().len(), 1);
    let second_fake = second.app().scope(async { queue::fake() }).await;
    second
        .artisan(["fixture:queue-fake"])
        .await
        .assert_successful();
    first_fake.assert_pushed_times::<Notice>(1);
    second_fake.assert_pushed_times::<Notice>(1);
    drop(first_fake);
    first
        .artisan(["fixture:queue-fake"])
        .await
        .assert_successful();
    second
        .artisan(["fixture:queue-fake"])
        .await
        .assert_successful();
    second_fake.assert_pushed_times::<Notice>(2);
    assert_eq!(first_records.0.lock().unwrap().len(), 1);
    assert_eq!(second_records.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn typed_queue_fake_records_batches_and_callback_snapshots() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app().scope(async {
        let connection = Db::connection(None).unwrap();
        connection.unprepared("CREATE TABLE typed_job_people (id BIGINT PRIMARY KEY, name VARCHAR(100) NOT NULL)").await.unwrap();
        connection.unprepared("INSERT INTO typed_job_people (id,name) VALUES (1,'callback snapshot')").await.unwrap();
        let fake = queue::fake().only::<RecordPerson>();
        let id = queue::batch((ChainRecord("single".into()), queue::chain((ChainRecord("head".into()), ChainRecord("tail".into())))))
            .name("import").on_connection("database").on_queue("people").allow_failures()
            .then(BatchRecord("done".into())).catch(BatchRecord("failed".into())).finally(BatchRecord("finished".into())).await.unwrap();
        fake.assert_batch_count(1).assert_batched(|batch| {
            batch.id() == id && batch.name() == Some("import") && batch.connection() == Some("database") && batch.queue() == Some("people") && batch.allows_failures()
            && batch.jobs().names() == [ChainRecord::NAME, ChainRecord::NAME] && batch.jobs().get::<ChainRecord>(0).unwrap().0 == "single"
            && batch.chain(1).get::<ChainRecord>(0).unwrap().0 == "tail"
            && batch.then().get::<BatchRecord>(0).unwrap().0 == "done" && batch.catch().get::<BatchRecord>(0).unwrap().0 == "failed"
            && batch.finally().get::<BatchRecord>(0).unwrap().0 == "finished"
        });
        let snapshot = queue::find_batch(id).await.unwrap().unwrap();
        assert_eq!(snapshot.id(), id);
        assert_eq!(snapshot.name(), Some("import"));
        assert_eq!((snapshot.total_jobs(), snapshot.pending_jobs()), (3, 3));
        assert_eq!(snapshot.progress(), 0);
        assert!(snapshot.allows_failures());
        queue::cancel_batch(id).await.unwrap();
        assert!(!snapshot.is_cancelled());
        let cancelled = queue::find_batch(id).await.unwrap().unwrap();
        assert!(cancelled.cancelled_at().is_some());
        assert_eq!(cancelled.pending_jobs(), 3);
        let inner = queue::fake();
        assert!(queue::find_batch(id).await.unwrap().unwrap().is_cancelled());
        queue::chain(ChainRecord("root".into())).then(queue::batch(ChainRecord("nested".into())).name("nested"))
            .catch(ChainFailureRecord {label: "captured".into(), person: Person::find_or_fail(1).await.unwrap()}).await.unwrap();
        connection.unprepared("DELETE FROM typed_job_people WHERE id=1").await.unwrap();
        inner.assert_nothing_batched().assert_pushed_where::<ChainRecord>(|job| {
            job.chain().names() == ["batch"] && job.chain().batch(0).unwrap().name() == Some("nested")
            && job.chain().get::<ChainRecord>(0).is_none()
            && job.chain_catch().names() == [<ChainFailureRecord as queue::Callback>::NAME]
            && job.chain_catch().get::<ChainFailureRecord>(0).unwrap().person.name == "callback snapshot"
        });
        let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            inner.assert_pushed_without_chain::<ChainRecord>();
        })).unwrap_err();
        let message = failure.downcast_ref::<String>().unwrap();
        assert!(message.contains(r#"["batch"]"#));
        assert!(!message.contains("bus.chained-batch"));
        let queued = queue::chain(queue::batch(ChainRecord("first".into())).name("first-batch")).then(ChainRecord("later".into())).await.unwrap();
        assert!(matches!(queued, queue::ChainDispatched::Batch(_)));
        inner.assert_batch_count(1).assert_batched(|batch| batch.name() == Some("first-batch"));
        queue::chain(ChainRecord("routed".into()))
            .then(queue::batch(ChainRecord("priority".into())).on_queue("priority"))
            .then(queue::batch(queue::chain(queue::batch(ChainRecord("head".into())))
                .then(queue::batch(ChainRecord("tail".into())).on_connection("database"))))
            .on_connection("alternate").on_queue("routed").await.unwrap();
        inner.assert_pushed_where::<ChainRecord>(|job| {
            if job.0 != "routed" {
                return false;
            }
            let priority = job.chain().batch(0).unwrap();
            let inherited = job.chain().batch(1).unwrap();
            let nested_head = inherited.jobs().batch(0).unwrap();
            let nested_tail = inherited.chain(0).batch(0).unwrap();
            (priority.connection(), priority.queue()) == (Some("alternate"), Some("priority"))
                && (inherited.connection(), inherited.queue()) == (Some("alternate"), Some("routed"))
                && (nested_head.connection(), nested_head.queue()) == (Some("alternate"), Some("routed"))
                && (nested_tail.connection(), nested_tail.queue()) == (Some("database"), Some("routed"))
        });
        queue::chain(queue::batch(ChainRecord("head".into())).name("routed-head"))
            .on_connection("alternate").on_queue("routed").await.unwrap();
        inner.assert_batch_count(2).assert_batched(|batch| {
            batch.name() == Some("routed-head")
                && (batch.connection(), batch.queue()) == (Some("alternate"), Some("routed"))
        });
        fake.assert_nothing_pushed().assert_batch_count(1);
        assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
        assert_eq!(Db::table("job_batches").unwrap().count().await.unwrap(), 0);
        drop(inner);
        drop(fake);
        assert!(queue::find_batch(id).await.unwrap().is_none());
        connection.unprepared("DROP TABLE typed_job_people").await.unwrap();
    }).await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_dispatch_only_publishes_surviving_savepoints_to_an_independent_worker() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            let connection = Db::connection(None).unwrap();
            connection
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            let mut tx = Db::begin_transaction().await.unwrap();
            tx.scope(async |_| {
                let error = ChainRecord("invalid".into())
                    .dispatch()
                    .on_connection("missing")
                    .await
                    .unwrap_err();
                assert!(error.to_string().contains("missing"), "{error}");
                let error = queue::bulk(ChainRecord("invalid".into()))
                    .on_connection("missing")
                    .await
                    .unwrap_err();
                assert!(error.to_string().contains("missing"), "{error}");
                ChainRecord("outer".into()).dispatch().await.unwrap();
                Ok(())
            })
            .await
            .unwrap();
            tx.begin_transaction().await.unwrap();
            tx.scope(async |_| {
                ChainRecord("immediate".into())
                    .dispatch_sync()
                    .await
                    .unwrap();
                assert_eq!(Db::table("typed_job_records")?.count().await?, 1);
                ChainRecord("discard".into()).dispatch().await.unwrap();
                queue::dispatch_borrowed(
                    &ChainRecord("discard scheduled".into()),
                    None,
                    None,
                    std::panic::Location::caller(),
                )
                .await
                .unwrap();
                queue::bulk(ChainRecord("discard bulk".into()))
                    .await
                    .unwrap();
                queue::batch(ChainRecord("discard batch".into()))
                    .await
                    .unwrap();
                queue::chain(queue::batch(ChainRecord("discard head".into())))
                    .then(ChainRecord("discard tail".into()))
                    .await
                    .unwrap();
                Ok(())
            })
            .await
            .unwrap();
            tx.roll_back(Some(1)).await.unwrap();
            tx.begin_transaction().await.unwrap();
            tx.scope(async |_| {
                assert_eq!(Db::table("typed_job_records")?.count().await?, 0);
                let ids = queue::bulk([ChainRecord("first".into()), ChainRecord("second".into())])
                    .await
                    .unwrap();
                assert_eq!(ids.len(), 2);
                assert_ne!(ids[0], ids[1]);
                Ok(())
            })
            .await
            .unwrap();
            tx.commit().await.unwrap();
            tx.scope(async |_| {
                assert_eq!(Db::table("jobs")?.count().await?, 0);
                assert_eq!(Db::table("job_batches")?.count().await?, 0);
                Ok(())
            })
            .await
            .unwrap();
            tx.commit().await.unwrap();
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 3);
            assert_eq!(Db::table("job_batches").unwrap().count().await.unwrap(), 0);
        })
        .await;
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(45),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", app.root())
            .env("TYPED_WORKER_MAX_JOBS", "3")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
            let records = Db::table("typed_job_records")
                .unwrap()
                .order_by("name")
                .pluck_values("name")
                .await
                .unwrap();
            assert_eq!(records, ["first".into(), "outer".into(), "second".into()]);
            let error = openrust::db::transaction(async |_| {
                ChainRecord("rolled back".into()).dispatch_sync().await?;
                ChainRecord("unpublished".into()).dispatch().await?;
                ChainRecord("unknown".into()).dispatch().on_connection("missing").await?;
                Ok(())
            })
            .await
            .unwrap_err();
            assert!(matches!(error.downcast_ref::<queue::QueueError>(), Some(queue::QueueError::UnknownConnection { name }) if name == "missing"), "{error:?}");
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("typed_job_records").unwrap().count().await.unwrap(), 3);
            let error = openrust::db::transaction_with_attempts(3, async |_| {
                ChainRecord("committed".into()).dispatch_sync().await?;
                FailingChainRecord.dispatch().on_connection("sync").await?;
                Ok(())
            }).await.unwrap_err();
            assert!(
                matches!(error.downcast_ref::<openrust::db::DatabaseError>(), Some(openrust::db::DatabaseError::AfterCommit { .. })),
                "{error:?}"
            );
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                4
            );
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_queue_fake_preserves_models_and_transaction_boundary() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app().scope(async {
        let connection = Db::connection(None).unwrap();
        connection.unprepared("CREATE TABLE typed_job_people (id BIGINT PRIMARY KEY, name VARCHAR(100) NOT NULL)").await.unwrap();
        connection.unprepared("INSERT INTO typed_job_people (id,name) VALUES (1,'snapshot')").await.unwrap();
        let fake = queue::fake();
        let mut transaction = Db::begin_transaction().await.unwrap();
        transaction.scope_boxed(|_| Box::pin(async {
            RecordPerson { person: Person::find_or_fail(1).await?, fail: false }.dispatch().await.unwrap();
            Ok(())
        })).await.unwrap();
        fake.assert_nothing_pushed();
        transaction.roll_back(None).await.unwrap();
        fake.assert_nothing_pushed();
        let mut transaction = Db::begin_transaction().await.unwrap();
        transaction.scope_boxed(|_| Box::pin(async {
            RecordPerson { person: Person::find_or_fail(1).await?, fail: false }.dispatch().await.unwrap();
            Ok(())
        })).await.unwrap();
        fake.assert_nothing_pushed();
        transaction.commit().await.unwrap();
        connection.unprepared("DELETE FROM typed_job_people WHERE id=1").await.unwrap();
        fake.assert_pushed_times::<RecordPerson>(1).assert_pushed_where::<RecordPerson>(|job| job.person.name == "snapshot");
        assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
        connection.unprepared("DROP TABLE typed_job_people").await.unwrap();
    }).await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[queue::job(name = "test.typed.record-person", queue = "people", tries = 1)]
impl RecordPerson {
    async fn handle(self) -> openrust::Result<()> {
        if self.fail {
            return Err(openrust::fail("fixture failure"));
        }
        Db::connection(None)?
            .statement(
                "INSERT INTO typed_job_records (name) VALUES (?)",
                &[self.person.name.into()],
            )
            .await?;
        Ok(())
    }

    async fn failed(self, _error: &openrust::Error) -> openrust::Result<()> {
        Db::connection(None)?
            .statement(
                "INSERT INTO typed_job_records (name) VALUES (?)",
                &[format!("failed:{}", self.person.name).into()],
            )
            .await?;
        Ok(())
    }
}

#[derive(queue::Queueable)]
struct RecordPeopleFromConnections {
    person: Option<Person>,
    people: Vec<Person>,
}

#[tokio::test]
async fn malformed_model_keys_identify_the_field_before_querying() {
    use serde_json::json;

    for (field, payload) in [
        ("people", json!({"person": null, "people": false})),
        ("people", json!({"person": null, "people": [[256]]})),
        (
            "person",
            json!({"person": {"connection":"tenant","key":[-1]}, "people": []}),
        ),
    ] {
        let error = <RecordPeopleFromConnections as queue::Queueable>::__restore(payload)
            .await
            .err()
            .expect("损坏的模型字段必须在查询前失败");
        assert!(error.to_string().contains(field), "{error}");
    }
}

#[queue::job(name = "test.typed.record-people-connections", queue = "people")]
impl RecordPeopleFromConnections {
    async fn handle(self) -> openrust::Result<()> {
        let mut names: Vec<_> = self.people.into_iter().map(|person| person.name).collect();
        if let Some(person) = self.person {
            names.push(person.name);
        }
        ChainRecord(names.join(",")).handle().await
    }
}

#[derive(queue::Queueable)]
struct RequiredPerson {
    person: Person,
}

#[queue::job(
    name = "test.typed.required-person",
    queue = "people",
    fail_when_missing_models
)]
impl RequiredPerson {
    async fn handle(self) {
        panic!("missing model must not run")
    }
    async fn failed(self) {
        panic!("missing model must not call failed hook")
    }
}

fn database_config(
    root: &std::path::Path,
    _: &openrust::config::Environment,
) -> Result<std::collections::BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    let connection = if let Ok(url) = std::env::var("TEST_TYPED_JOB_URL") {
        json!({"url":url})
    } else {
        let path = root.join("typed-job.sqlite");
        if !path.exists() {
            std::fs::write(&path, []).unwrap();
        }
        json!({"driver":"sqlite","database":path})
    };
    let mut settings = [
        ("app".into(), json!({"locale":"en"})),
        ("database".into(), json!({"default":"test","connections":{"test":connection}})),
        ("queue".into(), json!({"default":"database","connections":{"database":{"driver":"database","retry_after":30},"alternate":{"driver":"database","retry_after":30}},"failed":{"driver":"database-uuids","database":"test","table":"failed_jobs"}})),
        ("cache".into(), json!({"default":"file","stores":{"file":{"driver":"file","path":"control-cache"}}})),
    ].into_iter().collect::<std::collections::BTreeMap<String, serde_json::Value>>();
    if let Ok(port) = std::env::var("TEST_TYPED_REDIS_PORT") {
        settings.get_mut("database").unwrap()["redis"] = json!({
            "options":{"prefix":format!("typed-job:{}:",root.file_name().unwrap().to_string_lossy())},
            "default":{"url":format!("redis://127.0.0.1:{port}/")}
        });
        settings.get_mut("queue").unwrap()["connections"]["redis"] =
            json!({"driver":"redis","retry_after":2});
    }
    Ok(settings)
}

fn tenant_database_config(
    root: &std::path::Path,
    env: &openrust::config::Environment,
) -> Result<std::collections::BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    let mut settings = database_config(root, env)?;
    let tenant = match std::env::var("TEST_TYPED_JOB_TENANT_URL") {
        Ok(url) => json!({"url":url}),
        Err(_) => {
            let path = root.join("tenant.sqlite");
            if !path.exists() {
                std::fs::write(&path, []).unwrap();
            }
            json!({"driver":"sqlite","database":path})
        }
    };
    settings.get_mut("database").unwrap()["connections"]["tenant"] = tenant;
    Ok(settings)
}

mod queue_migration {
    openrust::queue::tables!();
}

#[derive(queue::Queueable)]
struct UniqueRecord(u32);

#[queue::job(queue = "people", unique_for = 1.hours())]
impl UniqueRecord {
    fn unique_id(&self) -> u32 {
        self.0
    }
    async fn handle(self) -> openrust::Result<()> {
        Db::connection(None)?
            .statement(
                "INSERT INTO unique_records (id) VALUES (?)",
                &[self.0.into()],
            )
            .await?;
        Ok(())
    }
}

#[derive(queue::Queueable)]
struct CancellableUnique(bool);

static UNIQUE_STARTED: tokio::sync::Notify = tokio::sync::Notify::const_new();

#[queue::job(unique)]
impl CancellableUnique {
    async fn handle(self) -> openrust::Result<()> {
        if self.0 {
            UNIQUE_STARTED.notify_one();
            std::future::pending::<()>().await;
        }
        Db::connection(None)?
            .statement("INSERT INTO cancelled_records (id) VALUES (1)", &[])
            .await?;
        Ok(())
    }
}

#[tokio::test]
async fn typed_unique_jobs_release_after_inline_cancellation() {
    verify_inline_cancellation::<false>().await;
    verify_inline_cancellation::<true>().await;
}

async fn verify_inline_cancellation<const MEMORY: bool>() {
    let mut app = TestApp::create(|builder| {
        builder.with_config(|root, env| {
            let mut settings = database_config(root, env)?;
            if MEMORY {
                settings.insert(
                    "cache".into(),
                    json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
                );
            }
            Ok(settings)
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE cancelled_records (id INTEGER)")
                .await
                .unwrap();
            let dispatch = |wait| CancellableUnique(wait).dispatch().on_connection("sync");
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::select! {
                result = async { dispatch(true).await } => panic!("任务提前返回 {result:?}"),
                () = async {
                    UNIQUE_STARTED.notified().await;
                    dispatch(false).await.unwrap();
                    assert_eq!(Db::table("cancelled_records").unwrap().count().await.unwrap(), 0);
                } => {}
            }
            loop {
                dispatch(false).await.unwrap();
                if Db::table("cancelled_records").unwrap().count().await.unwrap() == 1 { break; }
                tokio::task::yield_now().await;
            }
        }).await.unwrap();
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE cancelled_records")
                .await
                .unwrap();
        })
        .await;
}

#[derive(queue::Queueable)]
struct UniqueSweep;

#[queue::job(unique)]
impl UniqueSweep {
    async fn handle(self) -> openrust::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn typed_unique_jobs_use_scoped_fakes_and_release_in_an_independent_worker() {
    use openrust::{database::migrations::MigrationEntry, time::ToSpan};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            let fake = queue::fake();
            for key in [1, 1, 2] {
                UniqueRecord(key).dispatch().await.unwrap();
            }
            fake.assert_pushed_times::<UniqueRecord>(2);
            UniqueSweep.dispatch().await.unwrap();
            app.app().travel(1.hours());
            UniqueSweep.dispatch().await.unwrap();
            fake.assert_pushed_times::<UniqueSweep>(1);
            UniqueRecord(1).dispatch().await.unwrap();
            fake.assert_pushed_times::<UniqueRecord>(3);
            drop(fake);
            app.app().travel_back();
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE unique_records (id INTEGER)")
                .await
                .unwrap();
            queue::chain((UniqueRecord(1), UniqueRecord(1)))
                .await
                .unwrap();
            UniqueRecord(1).dispatch().await.unwrap();
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 1);
        })
        .await;
    for step in 1..=2 {
        let output = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", app.root())
            .kill_on_drop(true)
            .output()
            .await
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        app.app()
            .scope(async {
                assert_eq!(
                    Db::table("unique_records").unwrap().count().await.unwrap(),
                    step
                );
                assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 2 - step);
                UniqueRecord(1).dispatch().await.unwrap();
                assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 1);
            })
            .await;
    }
}

#[derive(queue::Queueable)]
struct DebouncedRecord {
    key: String,
    message: String,
}

#[queue::job(name = "test.typed.debounce", queue = "people", debounce_for = 2.seconds(), max_wait = 5.seconds())]
impl DebouncedRecord {
    fn debounce_id(&self) -> &str {
        &self.key
    }
    async fn handle(self) -> openrust::Result<()> {
        Db::connection(None)?
            .statement(
                "INSERT INTO typed_job_records (name) VALUES (?)",
                &[self.message.into()],
            )
            .await?;
        Ok(())
    }
}

#[derive(queue::Queueable)]
struct ChainRecord(String);

#[queue::job(name = "test.typed.chain-record", queue = "people")]
impl ChainRecord {
    async fn handle(self) -> openrust::Result<()> {
        Db::connection(None)?
            .statement(
                "INSERT INTO typed_job_records (name) VALUES (?)",
                &[self.0.into()],
            )
            .await?;
        Ok(())
    }
}

#[derive(queue::Queueable)]
struct FailingChainRecord;

#[derive(queue::Queueable)]
struct RetryBatchRecord;

#[queue::job(name = "test.typed.retry-batch-record", queue = "people", tries = 1)]
impl RetryBatchRecord {
    async fn handle(self) -> openrust::Result<()> {
        if Db::table("typed_job_records")?
            .r#where("name", "=", "repaired")
            .count()
            .await?
            == 0
        {
            return Err(openrust::fail("chain failure fixture"));
        }
        ChainRecord("retry-head".into()).handle().await
    }
}

#[queue::job(name = "test.typed.failing-chain-record", queue = "people", tries = 1)]
impl FailingChainRecord {
    async fn handle(self) -> openrust::Result<()> {
        Err(openrust::fail("chain failure fixture"))
    }
}

#[derive(queue::Queueable)]
struct ChainFailureRecord {
    label: String,
    person: Person,
}

#[queue::callback(name = "test.typed.chain-failure-record")]
impl ChainFailureRecord {
    async fn catch(self, error: &openrust::Error) -> openrust::Result<()> {
        assert!(error.to_string().contains("chain failure fixture"));
        ChainRecord(format!("{}:{}", self.label, self.person.name))
            .handle()
            .await
    }
}

#[queue::callback]
async fn record_chain_failure(error: &openrust::Error, label: String) -> openrust::Result<()> {
    assert!(error.to_string().contains("chain failure fixture"));
    ChainRecord(label).handle().await
}

#[queue::callback]
async fn record_exact_chain_failure(
    error: &openrust::Error,
    label: String,
) -> openrust::Result<()> {
    assert_eq!(error.to_string(), "chain failure fixture");
    ChainRecord(label).handle().await
}

#[derive(queue::Queueable)]
struct BatchRecord(String);

#[derive(queue::Queueable)]
struct DynamicBatchRecord {
    cancel: bool,
}

#[queue::job(name = "test.typed.dynamic-batch-record", queue = "people", tries = 3)]
impl DynamicBatchRecord {
    async fn handle(self, attempt: &Attempt) -> openrust::Result<()> {
        assert!(attempt.batch_id().is_some());
        if self.cancel {
            attempt.cancel_batch();
            attempt.release(std::time::Duration::ZERO);
        } else if attempt.number() == 1 {
            attempt.add_to_batch(ChainRecord("discarded-addition".into()));
            attempt.release(std::time::Duration::ZERO);
        } else {
            attempt.add_to_batch((
                ChainRecord("added-one".into()),
                queue::chain((
                    ChainRecord("added-two".into()),
                    ChainRecord("added-three".into()),
                )),
            ));
            attempt.delete();
        }
        Ok(())
    }
}

#[tokio::test]
async fn typed_attempt_adds_batch_members_only_on_success_and_cancels_on_release() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let id = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::batch(DynamicBatchRecord { cancel: false })
                .then(BatchRecord("dynamic".into()))
                .finally(BatchRecord("dynamic".into()))
                .await
                .unwrap()
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            let batch = queue::find_batch(id).await.unwrap().unwrap();
            assert_eq!(batch.total_jobs(), 1);
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            let batch = queue::find_batch(id).await.unwrap().unwrap();
            assert_eq!((batch.total_jobs(), batch.pending_jobs()), (4, 3));
        })
        .await;
    for _ in 0..3 {
        app.artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    let cancelled = app
        .app()
        .scope(async {
            assert!(queue::find_batch(id).await.unwrap().unwrap().is_finished());
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                5
            );
            queue::batch((
                DynamicBatchRecord { cancel: true },
                ChainRecord("must-not-run".into()),
            ))
            .then(BatchRecord("cancel".into()))
            .finally(BatchRecord("cancel".into()))
            .await
            .unwrap()
        })
        .await;
    for _ in 0..3 {
        app.artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    app.app()
        .scope(async {
            let batch = queue::find_batch(cancelled).await.unwrap().unwrap();
            assert!(batch.is_finished() && batch.is_cancelled());
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                6
            );
            for name in [
                "added-one",
                "added-two",
                "added-three",
                "dynamic:then",
                "dynamic:finally",
                "cancel:finally",
            ] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[queue::callback]
impl BatchRecord {
    async fn then(self, batch: &queue::Batch) -> openrust::Result<()> {
        assert_eq!(batch.pending_jobs(), 0);
        ChainRecord(format!("{}:then", self.0)).handle().await
    }

    async fn catch(self, error: &openrust::Error, batch: &queue::Batch) -> openrust::Result<()> {
        assert!(error.to_string().contains("chain failure fixture"));
        assert!(batch.has_failures());
        ChainRecord(format!("{}:catch", self.0)).handle().await
    }

    async fn finally(self, batch: &queue::Batch) -> openrust::Result<()> {
        assert!(batch.is_finished());
        if self.0 == "direct" {
            assert_eq!(batch.total_jobs(), u64::MAX);
            assert_eq!(batch.failed_jobs(), u64::MAX / 2);
            assert_eq!(batch.pending_jobs(), batch.failed_jobs());
            assert_eq!(batch.progress(), 50);
            assert!(batch.is_cancelled());
        }
        ChainRecord(format!("{}:finally", self.0)).handle().await?;
        if self.0 == "child-terminal"
            && std::env::var_os("TYPED_WORKER_EXIT_AFTER_CHILD_FINALLY").is_some()
        {
            std::process::exit(77);
        }
        Ok(())
    }
}

#[tokio::test]
async fn typed_batch_dispatches_callbacks_and_waits_for_commit() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let (success, failed) = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            let mut transaction = Db::begin_transaction().await.unwrap();
            transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        let id = queue::batch(ChainRecord("rolled-back".into()))
                            .await
                            .unwrap();
                        assert!(queue::find_batch(id).await.unwrap().is_none());
                        Ok(())
                    })
                })
                .await
                .unwrap();
            transaction.roll_back(None).await.unwrap();
            assert_eq!(Db::table("job_batches").unwrap().count().await.unwrap(), 0);
            let mut transaction = Db::begin_transaction().await.unwrap();
            let success = transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        let id = queue::batch([ChainRecord("a".into()), ChainRecord("b".into())])
                            .name("successful")
                            .then(BatchRecord("success".into()))
                            .finally(BatchRecord("success".into()))
                            .await
                            .unwrap();
                        assert!(queue::find_batch(id).await.unwrap().is_none());
                        Ok(id)
                    })
                })
                .await
                .unwrap();
            transaction.commit().await.unwrap();
            let snapshot = queue::find_batch(success).await.unwrap().unwrap();
            assert_eq!(snapshot.id(), success);
            assert_eq!(snapshot.name(), Some("successful"));
            assert_eq!(snapshot.total_jobs(), 2);
            let failed = queue::batch(FailingChainRecord)
                .then(BatchRecord("failed".into()))
                .catch(BatchRecord("failed".into()))
                .finally(BatchRecord("failed".into()))
                .await
                .unwrap();
            let empty = queue::batch(Vec::<ChainRecord>::new())
                .on_queue("people")
                .then(BatchRecord("empty".into()))
                .finally(BatchRecord("empty".into()))
                .await
                .unwrap();
            assert!(
                queue::find_batch(empty)
                    .await
                    .unwrap()
                    .unwrap()
                    .is_finished()
            );
            (success, failed)
        })
        .await;
    for _ in 0..3 {
        app.artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    app.app()
        .scope(async {
            assert!(
                queue::find_batch(success)
                    .await
                    .unwrap()
                    .unwrap()
                    .is_finished()
            );
            let failed = queue::find_batch(failed).await.unwrap().unwrap();
            assert!(failed.is_finished() && failed.is_cancelled());
            assert_eq!(failed.failed_jobs(), 1);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                8
            );
            for name in [
                "a",
                "b",
                "success:then",
                "success:finally",
                "failed:catch",
                "failed:finally",
                "empty:then",
                "empty:finally",
            ] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1,
                    "{name}"
                );
            }
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_batch_runs_chains_and_standalone_jobs() {
    use openrust::{database::migrations::MigrationEntry, time::ToSpan};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let id = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            assert!(
                queue::batch(queue::chain(ChainRecord("invalid".into())).delay(1.seconds()))
                    .await
                    .is_err()
            );
            assert!(
                queue::batch(queue::chain(Vec::<ChainRecord>::new()))
                    .await
                    .is_err()
            );
            let id = queue::batch((
                queue::chain((
                    OrderedRecord {
                        name: "first".into(),
                        before: 0,
                    },
                    OrderedRecord {
                        name: "second".into(),
                        before: 1,
                    },
                ))
                .on_queue("sequence"),
                ChainRecord("independent".into()),
            ))
            .then(BatchRecord("combined".into()))
            .finally(BatchRecord("combined".into()))
            .await
            .unwrap();
            assert_eq!(
                queue::find_batch(id).await.unwrap().unwrap().total_jobs(),
                3
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 2);
            id
        })
        .await;
    for pending in [2, 1] {
        app.artisan([
            "queue:work",
            "database",
            "--queue=sequence",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
        app.app()
            .scope(async {
                assert_eq!(
                    queue::find_batch(id).await.unwrap().unwrap().pending_jobs(),
                    pending
                );
            })
            .await;
    }
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            let batch = queue::find_batch(id).await.unwrap().unwrap();
            assert!(batch.is_finished());
            assert_eq!(batch.pending_jobs(), 0);
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            for name in [
                "first",
                "second",
                "independent",
                "combined:then",
                "combined:finally",
            ] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_chain_waits_for_chained_batches() {
    use openrust::{database::migrations::MigrationEntry, time::ToSpan};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let first_batch = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            assert!(
                queue::chain(queue::batch(ChainRecord("invalid".into())))
                    .delay(1.seconds())
                    .await
                    .is_err()
            );
            let queue::ChainDispatched::Batch(id) = queue::chain(
                queue::batch([ChainRecord("first-a".into()), ChainRecord("first-b".into())])
                    .finally(BatchRecord("first".into())),
            )
            .then(OrderedRecord {
                name: "middle".into(),
                before: 3,
            })
            .then(
                queue::batch(ChainRecord("middle-batch".into()))
                    .finally(BatchRecord("middle".into())),
            )
            .then(queue::batch(Vec::<ChainRecord>::new()).finally(BatchRecord("empty".into())))
            .then(OrderedRecord {
                name: "last".into(),
                before: 7,
            })
            .await
            .unwrap() else {
                panic!("expected batch")
            };
            assert_eq!(
                queue::find_batch(id).await.unwrap().unwrap().total_jobs(),
                2
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 2);
            id
        })
        .await;
    for _ in 0..5 {
        app.artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    app.app()
        .scope(async {
            assert!(
                queue::find_batch(first_batch)
                    .await
                    .unwrap()
                    .unwrap()
                    .is_finished()
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("job_batches").unwrap().count().await.unwrap(), 3);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                8
            );
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_chained_batches_inherit_routing_without_leaking_overrides() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let transport = if std::env::var_os("TEST_TYPED_REDIS_PORT").is_some() {
        "redis"
    } else {
        "alternate"
    };
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::chain(queue::batch(OrderedRecord {
                name: "head".into(),
                before: 0,
            }))
            .then(
                queue::batch(OrderedRecord {
                    name: "override".into(),
                    before: 1,
                })
                .on_connection("database")
                .on_queue("priority"),
            )
            .then(queue::batch(OrderedRecord {
                name: "inherited".into(),
                before: 2,
            }))
            .then(OrderedRecord {
                name: "tail".into(),
                before: 3,
            })
            .on_connection(transport)
            .on_queue("routed")
            .await
            .unwrap();
        })
        .await;
    for (connection, queue) in [
        (transport, "--queue=routed"),
        ("database", "--queue=priority"),
        (transport, "--queue=routed"),
        (transport, "--queue=routed"),
    ] {
        app.artisan([
            "queue:work",
            connection,
            queue,
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    app.app()
        .scope(async {
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                4
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_chain_handles_failed_and_cancelled_batches() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::chain(
                queue::batch((FailingChainRecord, ChainRecord("skip-member".into())))
                    .catch(BatchRecord("failed".into()))
                    .finally(BatchRecord("failed".into())),
            )
            .then(ChainRecord("skip-chain".into()))
            .catch(record_exact_chain_failure("outer-catch".into()))
            .await
            .unwrap();
            queue::chain(
                queue::batch(FailingChainRecord)
                    .allow_failures()
                    .catch(BatchRecord("allowed".into()))
                    .finally(BatchRecord("allowed".into())),
            )
            .then(ChainRecord("allowed-next".into()))
            .catch(record_exact_chain_failure("unexpected-catch".into()))
            .await
            .unwrap();
            let queue::ChainDispatched::Batch(cancelled) = queue::chain(
                queue::batch(ChainRecord("manual-member".into()))
                    .finally(BatchRecord("manual".into())),
            )
            .then(ChainRecord("manual-next".into()))
            .catch(record_exact_chain_failure("manual-catch".into()))
            .await
            .unwrap() else {
                panic!("expected batch")
            };
            queue::cancel_batch(cancelled).await.unwrap();
        })
        .await;
    for _ in 0..5 {
        app.artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                7
            );
            for name in [
                "failed:catch",
                "failed:finally",
                "outer-catch",
                "allowed:catch",
                "allowed:finally",
                "allowed-next",
                "manual:finally",
            ] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1,
                    "{name}"
                );
            }
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_nested_batch_counts_as_one_parent_step() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let parent = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::batch(
                queue::chain(ChainRecord("parent-head".into()))
                    .then(
                        queue::batch([
                            ChainRecord("child-a".into()),
                            ChainRecord("child-b".into()),
                        ])
                        .name("child")
                        .finally(BatchRecord("child".into())),
                    )
                    .then(ChainRecord("parent-tail".into())),
            )
            .name("parent")
            .finally(BatchRecord("parent".into()))
            .await
            .unwrap()
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            let batch = queue::find_batch(parent).await.unwrap().unwrap();
            assert_eq!((batch.total_jobs(), batch.pending_jobs()), (3, 2));
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 2);
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            assert_eq!(
                queue::find_batch(parent)
                    .await
                    .unwrap()
                    .unwrap()
                    .pending_jobs(),
                2
            );
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            assert_eq!(
                queue::find_batch(parent)
                    .await
                    .unwrap()
                    .unwrap()
                    .pending_jobs(),
                1
            );
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            assert!(
                queue::find_batch(parent)
                    .await
                    .unwrap()
                    .unwrap()
                    .is_finished()
            );
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                6
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_nested_batch_failure_settles_parent_after_children_stop() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let parent = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::batch(
                queue::chain(ChainRecord("head".into()))
                    .then(
                        queue::batch((FailingChainRecord, ChainRecord("child-skipped".into())))
                            .finally(BatchRecord("child".into())),
                    )
                    .then(ChainRecord("tail-skipped".into()))
                    .catch(record_exact_chain_failure("chain-catch".into())),
            )
            .allow_failures()
            .catch(BatchRecord("parent".into()))
            .finally(BatchRecord("parent".into()))
            .await
            .unwrap()
        })
        .await;
    for expected in [2, 2, 1] {
        app.artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
        app.app()
            .scope(async {
                let batch = queue::find_batch(parent).await.unwrap().unwrap();
                assert_eq!(batch.pending_jobs(), expected);
            })
            .await;
    }
    app.app()
        .scope(async {
            let batch = queue::find_batch(parent).await.unwrap().unwrap();
            assert!(batch.is_finished() && !batch.is_cancelled());
            assert_eq!(batch.failed_jobs(), 1);
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            for name in [
                "head",
                "chain-catch",
                "child:finally",
                "parent:catch",
                "parent:finally",
            ] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1,
                    "{name}"
                );
            }
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                5
            );
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_nested_batch_manual_cancellation_settles_parent() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let parent = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::batch(
                queue::chain(ChainRecord("head".into()))
                    .then(
                        queue::batch([
                            ChainRecord("child-one".into()),
                            ChainRecord("child-two".into()),
                        ])
                        .name("child")
                        .finally(BatchRecord("child".into())),
                    )
                    .then(ChainRecord("tail-skipped".into())),
            )
            .finally(BatchRecord("parent".into()))
            .await
            .unwrap()
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            let child = queue::QueueFacade::manager()
                .unwrap()
                .batch_repository()
                .unwrap()
                .get(10, None)
                .await
                .unwrap()
                .into_iter()
                .find(|batch| batch.name() == Some("child"))
                .unwrap();
            queue::cancel_batch(child.id()).await.unwrap();
            let snapshot = queue::find_batch(child.id()).await.unwrap().unwrap();
            assert!(snapshot.is_cancelled() && !snapshot.is_finished());
        })
        .await;
    for expected in [2, 1] {
        app.artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
        app.app()
            .scope(async {
                let batch = queue::find_batch(parent).await.unwrap().unwrap();
                assert_eq!(batch.pending_jobs(), expected);
            })
            .await;
    }
    app.app()
        .scope(async {
            let batch = queue::find_batch(parent).await.unwrap().unwrap();
            assert!(batch.is_finished() && batch.is_cancelled());
            assert_eq!(batch.failed_jobs(), 1);
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                3
            );
            for name in ["head", "child:finally", "parent:finally"] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_batch_settles_concurrent_independent_workers() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let batch = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::batch((0..8).map(|index| ChainRecord(format!("member-{index}"))))
                .then(BatchRecord("concurrent".into()))
                .finally(BatchRecord("concurrent".into()))
                .await
                .unwrap()
        })
        .await;
    for _ in 0..2 {
        let workers = (0..4).map(|_| async {
            tokio::time::timeout(
                std::time::Duration::from_secs(30),
                tokio::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "typed_worker_fixture",
                        "--ignored",
                        "--nocapture",
                    ])
                    .env("TYPED_WORKER_ROOT", app.root())
                    .kill_on_drop(true)
                    .output(),
            )
            .await
            .unwrap()
            .unwrap()
        });
        for output in futures_util::future::join_all(workers).await {
            assert!(
                output.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
    app.app()
        .scope(async {
            let snapshot = queue::find_batch(batch).await.unwrap().unwrap();
            assert!(snapshot.is_finished());
            assert_eq!(
                (
                    snapshot.total_jobs(),
                    snapshot.pending_jobs(),
                    snapshot.failed_jobs()
                ),
                (8, 0, 0)
            );
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .r#where("status", "=", "succeeded")
                    .count()
                    .await
                    .unwrap(),
                8
            );
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                10
            );
            for name in (0..8)
                .map(|index| format!("member-{index}"))
                .chain(["concurrent:then".into(), "concurrent:finally".into()])
            {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[derive(queue::Queueable)]
struct BatchChainEditor;

#[queue::job(name = "test.typed.batch-chain-editor", queue = "people")]
impl BatchChainEditor {
    async fn handle(self, attempt: &Attempt) -> openrust::Result<()> {
        ChainRecord("head".into()).handle().await?;
        attempt.prepend_to_chain(RegisteredBatchMember("inserted".into()));
        attempt.append_to_chain(RegisteredBatchMember("appended".into()));
        Ok(())
    }
}

#[derive(queue::Queueable)]
struct RegisteredBatchMember(String);

#[queue::job(name = "test.typed.registered-batch-member", queue = "people")]
impl RegisteredBatchMember {
    async fn handle(self, attempt: &Attempt) -> openrust::Result<()> {
        let batch = attempt.batch_id().unwrap();
        assert_eq!(queue::find_batch(batch).await?.unwrap().total_jobs(), 4);
        assert_eq!(
            Db::table("job_batch_jobs")?
                .r#where("batch_id", "=", batch.to_string())
                .r#where("job_id", "=", attempt.id().to_string())
                .r#where("status", "=", "pending")
                .count()
                .await?,
            1
        );
        ChainRecord(self.0).handle().await
    }
}

#[tokio::test]
async fn typed_batch_acknowledges_settled_member_redelivery() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let batch = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::batch([ChainRecord("first".into()), ChainRecord("second".into())])
                .then(BatchRecord("redelivery".into()))
                .finally(BatchRecord("redelivery".into()))
                .await
                .unwrap()
        })
        .await;
    let interrupted = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", app.root())
            .env("TYPED_WORKER_EXIT_AFTER_BATCH_START", "1")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        interrupted.status.code(),
        Some(77),
        "{}\n{}",
        String::from_utf8_lossy(&interrupted.stdout),
        String::from_utf8_lossy(&interrupted.stderr)
    );
    app.app().scope(async {
        let snapshot = queue::find_batch(batch).await.unwrap().unwrap();
        assert_eq!((snapshot.total_jobs(), snapshot.pending_jobs()), (2, 1));
        assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 2);
        let connection = Db::connection(None).unwrap();
        // 保留原预约，并模拟运输层重复交付已成功成员的同一载荷。
        connection.unprepared("INSERT INTO jobs (queue, payload, attempts, reserved_at, available_at, created_at) SELECT queue, payload, 0, NULL, available_at, created_at FROM jobs WHERE reserved_at IS NOT NULL").await.unwrap();
        assert_eq!(Db::table("jobs").unwrap().where_not_null("reserved_at").update([("reserved_at".into(), 0.into())].into_iter().collect::<openrust::database::query::Record>()).await.unwrap(), 1);
    }).await;
    for _ in 0..3 {
        app.artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    app.app()
        .scope(async {
            let snapshot = queue::find_batch(batch).await.unwrap().unwrap();
            assert!(snapshot.is_finished());
            assert_eq!(
                (
                    snapshot.total_jobs(),
                    snapshot.pending_jobs(),
                    snapshot.failed_jobs()
                ),
                (2, 0, 0)
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
            for name in ["first", "second", "redelivery:then", "redelivery:finally"] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_nested_batch_resumes_terminal_continuation_after_worker_exit() {
    verify_nested_terminal_recovery(NestedTerminalOutcome::Succeeded).await;
}

#[tokio::test]
async fn typed_nested_batch_resumes_failed_continuation_after_worker_exit() {
    verify_nested_terminal_recovery(NestedTerminalOutcome::Failed).await;
}

#[derive(queue::Queueable)]
struct BudgetedChainHead;

#[queue::job(queue = "people", tries = 1, retry_for = 5.minutes(), max_errors = 2)]
impl BudgetedChainHead {
    async fn handle(self, attempt: &Attempt) -> openrust::Result<()> {
        ChainRecord(format!("attempt:{}", attempt.number()))
            .handle()
            .await?;
        if attempt.number() == 2 {
            attempt.release(std::time::Duration::ZERO);
            return Ok(());
        }
        Err(openrust::fail("chain failure fixture"))
    }

    async fn failed(self, error: &openrust::Error, attempt: &Attempt) -> openrust::Result<()> {
        assert_eq!(error.to_string(), "chain failure fixture");
        assert_eq!(attempt.number(), 3);
        ChainRecord(format!("failed:{}", attempt.id()))
            .handle()
            .await
    }
}

#[tokio::test]
async fn exception_budget_settles_a_batch_chain_once_across_independent_workers() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let id = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::batch(
                queue::chain((BudgetedChainHead, ChainRecord("unexpected-tail".into())))
                    .catch(record_exact_chain_failure("chain:catch".into())),
            )
            .allow_failures()
            .then(BatchRecord("unexpected".into()))
            .catch(BatchRecord("batch".into()))
            .finally(BatchRecord("batch".into()))
            .await
            .unwrap()
        })
        .await;
    // 首次异常、主动释放、第二次异常分别由三个进程消费，期限优先于 tries。
    for number in 1..=3 {
        run_typed_worker_once(app.root(), Some(1)).await;
        app.app()
            .scope(async {
                let batch = queue::find_batch(id).await.unwrap().unwrap();
                assert_eq!(batch.total_jobs(), 2);
                assert!(!batch.is_cancelled());
                let records = || Db::table("typed_job_records").unwrap();
                assert_eq!(
                    records()
                        .r#where("name", "=", format!("attempt:{number}"))
                        .count()
                        .await
                        .unwrap(),
                    1
                );
                if number < 3 {
                    assert!(!batch.is_finished());
                    assert_eq!((batch.pending_jobs(), batch.failed_jobs()), (2, 0));
                    assert_eq!(records().count().await.unwrap(), number);
                    assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 1);
                    assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
                    return;
                }
                assert!(batch.is_finished());
                assert_eq!((batch.pending_jobs(), batch.failed_jobs()), (1, 1));
                assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
                assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 1);
                let db = Db::connection(None).unwrap();
                let failure = db
                    .scalar(
                        "SELECT uuid FROM failed_jobs WHERE exception LIKE '%chain failure fixture%'",
                        &[],
                    )
                    .await
                    .unwrap();
                let openrust::database::Value::Text(uuid) = failure else {
                    panic!("失败记录缺少原始错误或任务标识");
                };
                for status in ["failed", "skipped"] {
                    assert_eq!(
                        Db::table("job_batch_jobs")
                            .unwrap()
                            .r#where("status", "=", status)
                            .count()
                            .await
                            .unwrap(),
                        1
                    );
                }
                assert_eq!(records().count().await.unwrap(), 7);
                for name in [
                    "chain:catch",
                    "batch:catch",
                    "batch:finally",
                    &format!("failed:{uuid}"),
                ] {
                    assert_eq!(
                        records().r#where("name", "=", name).count().await.unwrap(),
                        1,
                        "{name}"
                    );
                }
                db.unprepared("DROP TABLE typed_job_records").await.unwrap();
            })
            .await;
    }
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[derive(queue::Queueable)]
struct SlowBatchMember;

#[queue::job(name = "test.typed.slow-batch-member", queue = "people", tries = 1, timeout = 150.milliseconds())]
impl SlowBatchMember {
    async fn handle(self) -> openrust::Result<()> {
        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        ChainRecord("unexpected-completion".into()).handle().await
    }
}

#[derive(queue::Queueable)]
struct SlowChainHead;

#[queue::job(name = "test.typed.slow-chain-head", queue = "people", tries = 2)]
impl SlowChainHead {
    async fn handle(self, attempt: &Attempt) -> openrust::Result<()> {
        ChainRecord(format!("attempt:{}", attempt.number()))
            .handle()
            .await?;
        std::future::pending().await
    }

    async fn failed(self, error: &openrust::Error) -> openrust::Result<()> {
        record_worker_timeout(error, "job").await
    }
}

async fn record_worker_timeout(error: &openrust::Error, phase: &str) -> openrust::Result<()> {
    let timeout = error
        .downcast_ref::<queue::JobTimedOut>()
        .expect("终态回调应收到类型化超时原因");
    assert_eq!(timeout.after(), std::time::Duration::from_secs(1));
    ChainRecord(format!("timeout:{phase}")).handle().await
}

#[queue::callback]
async fn record_chain_timeout(error: &openrust::Error) -> openrust::Result<()> {
    record_worker_timeout(error, "chain").await
}

#[tokio::test]
async fn typed_worker_timeout_only_reaches_failure_hooks_after_the_last_attempt() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::chain(SlowChainHead)
                .then(ChainRecord("must-not-run".into()))
                .catch(record_chain_timeout())
                .await
                .unwrap();
        })
        .await;
    for finished in [false, true] {
        app.artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--timeout=1",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
        app.app()
            .scope(async {
                assert_eq!(
                    Db::table("jobs").unwrap().count().await.unwrap(),
                    u64::from(!finished)
                );
                assert_eq!(
                    Db::table("failed_jobs").unwrap().count().await.unwrap(),
                    u64::from(finished)
                );
                let mut expected = vec!["attempt:1"];
                if finished {
                    expected.extend(["attempt:2", "timeout:job", "timeout:chain"]);
                }
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .count()
                        .await
                        .unwrap(),
                    expected.len() as u64
                );
                for name in expected {
                    assert_eq!(
                        Db::table("typed_job_records")
                            .unwrap()
                            .r#where("name", "=", name)
                            .count()
                            .await
                            .unwrap(),
                        1,
                        "{name}"
                    );
                }
            })
            .await;
    }
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[derive(queue::Queueable)]
struct BatchTimeoutRecord(String);

#[queue::callback]
impl BatchTimeoutRecord {
    async fn catch(self, error: &openrust::Error, batch: &queue::Batch) -> openrust::Result<()> {
        assert!(batch.has_failures());
        let timeout = error
            .downcast_ref::<queue::JobTimedOut>()
            .expect("批次应保留类型化超时原因");
        assert_eq!(timeout.after(), std::time::Duration::from_millis(150));
        ChainRecord(format!("{}:timeout", self.0)).handle().await
    }
}

#[tokio::test]
async fn typed_nested_batch_preserves_timeout_after_worker_exit() {
    verify_nested_terminal_recovery(NestedTerminalOutcome::TimedOut).await;
}

#[tokio::test]
async fn typed_nested_batch_resumes_cancelled_continuation_after_worker_exit() {
    verify_nested_terminal_recovery(NestedTerminalOutcome::Cancelled).await;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NestedTerminalOutcome {
    Succeeded,
    Failed,
    TimedOut,
    Cancelled,
}

async fn verify_nested_terminal_recovery(outcome: NestedTerminalOutcome) {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let parent =
        app.app()
            .scope(async {
                Db::connection(None)
                    .unwrap()
                    .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                    .await
                    .unwrap();
                let child = match outcome {
                    NestedTerminalOutcome::Failed => {
                        queue::batch(FailingChainRecord).catch(BatchRecord("child-terminal".into()))
                    }
                    NestedTerminalOutcome::TimedOut => queue::batch(SlowBatchMember)
                        .catch(BatchTimeoutRecord("child-terminal".into())),
                    _ => queue::batch(ChainRecord("child-job".into())),
                }
                .name("child-terminal")
                .then(BatchRecord("child-terminal".into()))
                .finally(BatchRecord("child-checkpointed".into()))
                .finally(BatchRecord("child-terminal".into()));
                let parent = queue::batch(
                    queue::chain(ChainRecord("parent-head".into()))
                        .then(child)
                        .then(ChainRecord("parent-tail".into())),
                )
                .name("parent-terminal")
                .then(BatchRecord("parent-terminal".into()))
                .finally(BatchRecord("parent-terminal".into()));
                let parent = match outcome {
                    NestedTerminalOutcome::Failed => parent
                        .allow_failures()
                        .catch(BatchRecord("parent-terminal".into())),
                    NestedTerminalOutcome::TimedOut => parent
                        .allow_failures()
                        .catch(BatchTimeoutRecord("parent-terminal".into())),
                    _ => parent,
                };
                parent.await.unwrap()
            })
            .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    if outcome == NestedTerminalOutcome::Cancelled {
        app.app()
            .scope(async {
                let child = queue::QueueFacade::manager()
                    .unwrap()
                    .batch_repository()
                    .unwrap()
                    .get(10, None)
                    .await
                    .unwrap()
                    .into_iter()
                    .find(|batch| batch.name() == Some("child-terminal"))
                    .unwrap();
                queue::cancel_batch(child.id()).await.unwrap();
            })
            .await;
    }
    let interrupted = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", app.root())
            .env("TYPED_WORKER_EXIT_AFTER_CHILD_FINALLY", "1")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        interrupted.status.code(),
        Some(77),
        "{}\n{}",
        String::from_utf8_lossy(&interrupted.stdout),
        String::from_utf8_lossy(&interrupted.stderr)
    );
    app.app()
        .scope(async {
            assert_eq!(
                queue::find_batch(parent)
                    .await
                    .unwrap()
                    .unwrap()
                    .pending_jobs(),
                2
            );
            assert_eq!(
                Db::table("job_batches")
                    .unwrap()
                    .where_not_null("finished_at")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .where_not_null("batch_continuation")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 1);
            if outcome == NestedTerminalOutcome::TimedOut {
                // 等待真实租约到期，恢复时从存储读取子批次超时信息。
                assert_eq!(
                    Db::table("jobs")
                        .unwrap()
                        .where_not_null("reserved_at")
                        .count()
                        .await
                        .unwrap(),
                    1
                );
                tokio::time::sleep(std::time::Duration::from_secs(31)).await;
                return;
            }
            assert_eq!(
                Db::table("jobs")
                    .unwrap()
                    .where_not_null("reserved_at")
                    .update(
                        [("reserved_at".into(), 0.into())]
                            .into_iter()
                            .collect::<openrust::database::query::Record>()
                    )
                    .await
                    .unwrap(),
                1
            );
        })
        .await;
    let expected_workers = if outcome == NestedTerminalOutcome::Succeeded {
        2
    } else {
        1
    };
    for _ in 0..expected_workers {
        app.artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    app.app()
        .scope(async {
            let snapshot = queue::find_batch(parent).await.unwrap().unwrap();
            assert!(snapshot.is_finished());
            let failures = u64::from(outcome != NestedTerminalOutcome::Succeeded);
            assert_eq!(
                (
                    snapshot.total_jobs(),
                    snapshot.pending_jobs(),
                    snapshot.failed_jobs()
                ),
                (3, failures, failures)
            );
            assert_eq!(
                snapshot.is_cancelled(),
                outcome == NestedTerminalOutcome::Cancelled
            );
            assert_eq!(
                Db::table("job_batches")
                    .unwrap()
                    .where_not_null("finished_at")
                    .count()
                    .await
                    .unwrap(),
                2
            );
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .where_not_null("batch_continuation")
                    .count()
                    .await
                    .unwrap(),
                0
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Db::table("failed_jobs").unwrap().count().await.unwrap(),
                u64::from(matches!(
                    outcome,
                    NestedTerminalOutcome::Failed | NestedTerminalOutcome::TimedOut
                ))
            );
            let mut expected = vec![
                "parent-head",
                "child-checkpointed:finally",
                "parent-terminal:finally",
            ];
            match outcome {
                NestedTerminalOutcome::Succeeded => expected.extend([
                    "child-job",
                    "child-terminal:then",
                    "parent-tail",
                    "parent-terminal:then",
                ]),
                NestedTerminalOutcome::Failed => {
                    expected.extend(["child-terminal:catch", "parent-terminal:catch"])
                }
                NestedTerminalOutcome::TimedOut => {
                    expected.extend(["child-terminal:timeout", "parent-terminal:timeout"])
                }
                NestedTerminalOutcome::Cancelled => {}
            }
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                expected.len() as u64 + 2
            );
            // 进程在回调返回前退出，回调必须重试，已检查点的前序回调不重复执行。
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .r#where("name", "=", "child-terminal:finally")
                    .count()
                    .await
                    .unwrap(),
                2
            );
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .where_not_null("batch_callbacks")
                    .count()
                    .await
                    .unwrap(),
                0
            );
            for name in expected {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_nested_batch_recovers_after_cross_transport_dispatch() {
    use openrust::{database::migrations::MigrationEntry, support::facades::Queue};
    let port = std::env::var("TEST_TYPED_REDIS_PORT").ok();
    assert!(port.is_some() || std::env::var_os("REQUIRE_TYPED_QUEUE_REDIS").is_none());
    let Some(_) = port else { return };
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let parent = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::batch(
                queue::chain(ChainRecord("parent-head".into()))
                    .then(
                        queue::batch([
                            ChainRecord("child-a".into()),
                            ChainRecord("child-b".into()),
                        ])
                        .on_connection("redis")
                        .on_queue("people")
                        .name("child")
                        .then(BatchRecord("child".into()))
                        .finally(BatchRecord("child".into())),
                    )
                    .then(ChainRecord("parent-tail".into())),
            )
            .name("parent")
            .on_connection("database")
            .on_queue("people")
            .then(BatchRecord("parent".into()))
            .finally(BatchRecord("parent".into()))
            .await
            .unwrap()
        })
        .await;
    let interrupted = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", app.root())
            .env("TYPED_WORKER_EXIT_AFTER_BATCH_DISPATCH", "1")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        interrupted.status.code(),
        Some(77),
        "{}\n{}",
        String::from_utf8_lossy(&interrupted.stdout),
        String::from_utf8_lossy(&interrupted.stderr)
    );
    app.app()
        .scope(async {
            let snapshot = queue::find_batch(parent).await.unwrap().unwrap();
            assert_eq!((snapshot.total_jobs(), snapshot.pending_jobs()), (3, 2));
            assert_eq!(Db::table("job_batches").unwrap().count().await.unwrap(), 2);
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .where_not_null("chain_publication")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            let redis = Queue::manager().unwrap().connection(Some("redis")).unwrap();
            assert_eq!(redis.size(Some("people")).await.unwrap(), 2);
            assert_eq!(
                Db::table("jobs")
                    .unwrap()
                    .where_not_null("reserved_at")
                    .update(
                        [("reserved_at".into(), 0.into())]
                            .into_iter()
                            .collect::<openrust::database::query::Record>()
                    )
                    .await
                    .unwrap(),
                1
            );
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("job_batches").unwrap().count().await.unwrap(), 2);
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .where_not_null("chain_publication")
                    .count()
                    .await
                    .unwrap(),
                0
            );
            let redis = Queue::manager().unwrap().connection(Some("redis")).unwrap();
            assert_eq!(redis.size(Some("people")).await.unwrap(), 2);
        })
        .await;
    for _ in 0..2 {
        app.artisan([
            "queue:work",
            "redis",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    app.app()
        .scope(async {
            assert_eq!(
                queue::find_batch(parent)
                    .await
                    .unwrap()
                    .unwrap()
                    .pending_jobs(),
                1
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 1);
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            let snapshot = queue::find_batch(parent).await.unwrap().unwrap();
            assert!(snapshot.is_finished());
            assert_eq!(
                (
                    snapshot.total_jobs(),
                    snapshot.pending_jobs(),
                    snapshot.failed_jobs()
                ),
                (3, 0, 0)
            );
            assert_eq!(
                Db::table("job_batches")
                    .unwrap()
                    .where_not_null("finished_at")
                    .count()
                    .await
                    .unwrap(),
                2
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Queue::manager()
                    .unwrap()
                    .connection(Some("redis"))
                    .unwrap()
                    .size(Some("people"))
                    .await
                    .unwrap(),
                0
            );
            for name in [
                "parent-head",
                "parent-tail",
                "child-a",
                "child-b",
                "child:then",
                "child:finally",
                "parent:then",
                "parent:finally",
            ] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_batch_resumes_redis_chain_after_worker_exit() {
    use openrust::{database::migrations::MigrationEntry, support::facades::Queue};
    let port = std::env::var("TEST_TYPED_REDIS_PORT").ok();
    assert!(port.is_some() || std::env::var_os("REQUIRE_TYPED_QUEUE_REDIS").is_none());
    let Some(_) = port else { return };
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let (batch, duplicate) = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            let batch = queue::batch(
                queue::chain(BatchChainEditor).then(RegisteredBatchMember("original".into())),
            )
            .on_connection("redis")
            .on_queue("people")
            .then(BatchRecord("redis-chain".into()))
            .finally(BatchRecord("redis-chain".into()))
            .await
            .unwrap();
            let redis = Queue::manager().unwrap().connection(Some("redis")).unwrap();
            let mut head = redis.pop(Some("people")).await.unwrap().unwrap();
            let duplicate = head.payload().clone();
            head.delete().await.unwrap();
            redis.push(&duplicate, Some("people")).await.unwrap();
            (batch, duplicate)
        })
        .await;
    let interrupted = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", app.root())
            .env("TYPED_WORKER_CONNECTION", "redis")
            .env("TYPED_WORKER_EXIT_AFTER_BATCH_START", "1")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        interrupted.status.code(),
        Some(77),
        "{}\n{}",
        String::from_utf8_lossy(&interrupted.stdout),
        String::from_utf8_lossy(&interrupted.stderr)
    );
    app.app()
        .scope(async {
            let snapshot = queue::find_batch(batch).await.unwrap().unwrap();
            assert_eq!((snapshot.total_jobs(), snapshot.pending_jobs()), (4, 3));
            let redis = Queue::manager().unwrap().connection(Some("redis")).unwrap();
            let metrics = redis.metrics(Some("people")).await.unwrap();
            assert_eq!((metrics.pending, metrics.reserved), (Some(0), Some(1)));
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .where_not_null("chain_publication")
                    .count()
                    .await
                    .unwrap(),
                1
            );
        })
        .await;
    // 通过 Redis 的真实租约到期路径重新预约前序任务。
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    app.artisan([
        "queue:work",
        "redis",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            let redis = Queue::manager().unwrap().connection(Some("redis")).unwrap();
            assert_eq!(redis.size(Some("people")).await.unwrap(), 1);
            redis.push(&duplicate, Some("people")).await.unwrap();
        })
        .await;
    for _ in 0..4 {
        app.artisan([
            "queue:work",
            "redis",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    app.app()
        .scope(async {
            let snapshot = queue::find_batch(batch).await.unwrap().unwrap();
            assert!(snapshot.is_finished());
            assert_eq!(
                (
                    snapshot.total_jobs(),
                    snapshot.pending_jobs(),
                    snapshot.failed_jobs()
                ),
                (4, 0, 0)
            );
            let redis = Queue::manager().unwrap().connection(Some("redis")).unwrap();
            assert_eq!(redis.size(Some("people")).await.unwrap(), 0);
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .where_not_null("chain_publication")
                    .count()
                    .await
                    .unwrap(),
                0
            );
            for name in [
                "head",
                "inserted",
                "original",
                "appended",
                "redis-chain:then",
                "redis-chain:finally",
            ] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_batch_registers_edited_chain_before_workers_consume() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let batch = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::batch(
                queue::chain(BatchChainEditor).then(RegisteredBatchMember("original".into())),
            )
            .then(BatchRecord("chain-edited".into()))
            .finally(BatchRecord("chain-edited".into()))
            .await
            .unwrap()
        })
        .await;
    let interrupted = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", app.root())
            .env("TYPED_WORKER_EXIT_AFTER_BATCH_START", "1")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        interrupted.status.code(),
        Some(77),
        "{}\n{}",
        String::from_utf8_lossy(&interrupted.stdout),
        String::from_utf8_lossy(&interrupted.stderr)
    );
    app.app()
        .scope(async {
            let snapshot = queue::find_batch(batch).await.unwrap().unwrap();
            assert_eq!((snapshot.total_jobs(), snapshot.pending_jobs()), (4, 3));
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                1
            );
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .where_not_null("chain_publication")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            // 模拟已经过期的预留租约，下一 Worker 通过真实数据库驱动重新领取。
            assert_eq!(
                Db::table("jobs")
                    .unwrap()
                    .update(
                        [("reserved_at".into(), 0.into())]
                            .into_iter()
                            .collect::<openrust::database::query::Record>()
                    )
                    .await
                    .unwrap(),
                1
            );
        })
        .await;
    for _ in 0..5 {
        let workers = (0..2).map(|_| async {
            tokio::time::timeout(
                std::time::Duration::from_secs(30),
                tokio::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "typed_worker_fixture",
                        "--ignored",
                        "--nocapture",
                    ])
                    .env("TYPED_WORKER_ROOT", app.root())
                    .kill_on_drop(true)
                    .output(),
            )
            .await
            .unwrap()
            .unwrap()
        });
        for output in futures_util::future::join_all(workers).await {
            assert!(
                output.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
    app.app()
        .scope(async {
            let snapshot = queue::find_batch(batch).await.unwrap().unwrap();
            assert!(snapshot.is_finished());
            assert_eq!(
                (
                    snapshot.total_jobs(),
                    snapshot.pending_jobs(),
                    snapshot.failed_jobs()
                ),
                (4, 0, 0)
            );
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .r#where("status", "=", "succeeded")
                    .where_null("chain_publication")
                    .count()
                    .await
                    .unwrap(),
                4
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            for name in [
                "head",
                "inserted",
                "original",
                "appended",
                "chain-edited:then",
                "chain-edited:finally",
            ] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_batch_tracks_skipped_and_failed_members() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let (cancelled, allowed) = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            let cancelled = queue::batch((
                queue::chain((
                    ChainRecord("skip-head".into()),
                    ChainRecord("skip-rest".into()),
                )),
                ChainRecord("skip-alone".into()),
            ))
            .then(BatchRecord("cancelled".into()))
            .finally(BatchRecord("cancelled".into()))
            .await
            .unwrap();
            queue::cancel_batch(cancelled).await.unwrap();
            let snapshot = queue::find_batch(cancelled).await.unwrap().unwrap();
            assert!(snapshot.is_cancelled() && !snapshot.is_finished());
            let allowed = queue::batch((
                queue::chain((FailingChainRecord, ChainRecord("skip-after-failure".into()))),
                ChainRecord("allowed".into()),
            ))
            .allow_failures()
            .then(BatchRecord("allowed".into()))
            .catch(BatchRecord("allowed".into()))
            .finally(BatchRecord("allowed".into()))
            .await
            .unwrap();
            assert_eq!(
                Db::table("job_batch_jobs").unwrap().count().await.unwrap(),
                6
            );
            (cancelled, allowed)
        })
        .await;
    let text = app
        .artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await;
    text.assert_successful();
    assert!(
        text.stdout
            .lines()
            .any(|line| line.contains(ChainRecord::NAME) && line.ends_with("DELETED")),
        "{}",
        text.stdout
    );
    let mut deleted = 0;
    for _ in 0..3 {
        let output = app
            .artisan([
                "queue:work",
                "database",
                "--queue=people",
                "--once",
                "--sleep=0",
                "--force",
                "--json",
            ])
            .await;
        output.assert_successful();
        for line in output.stdout.lines() {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            if row["status"] == "deleted" {
                assert_eq!(row["job"], ChainRecord::NAME);
                deleted += 1;
            }
        }
    }
    assert_eq!(deleted, 1);
    app.app()
        .scope(async {
            let cancelled = queue::find_batch(cancelled).await.unwrap().unwrap();
            assert!(cancelled.is_finished() && cancelled.is_cancelled());
            assert_eq!(cancelled.pending_jobs(), 0);
            let allowed = queue::find_batch(allowed).await.unwrap().unwrap();
            assert!(allowed.is_finished() && !allowed.is_cancelled());
            assert_eq!((allowed.pending_jobs(), allowed.failed_jobs()), (1, 1));
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .r#where("status", "=", "skipped")
                    .count()
                    .await
                    .unwrap(),
                4
            );
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .r#where("status", "=", "failed")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .r#where("status", "=", "succeeded")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                4
            );
            for name in [
                "cancelled:finally",
                "allowed",
                "allowed:catch",
                "allowed:finally",
            ] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_batch_retry_revives_members_and_prune_removes_them() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let id = app
        .app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::batch(queue::chain((
                RetryBatchRecord,
                ChainRecord("retry-rest".into()),
            )))
            .allow_failures()
            .then(BatchRecord("retry".into()))
            .catch(BatchRecord("retry".into()))
            .finally(BatchRecord("retry".into()))
            .await
            .unwrap()
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            let batch = queue::find_batch(id).await.unwrap().unwrap();
            assert!(batch.is_finished());
            assert_eq!((batch.pending_jobs(), batch.failed_jobs()), (1, 1));
            ChainRecord("repaired".into()).handle().await.unwrap();
        })
        .await;
    app.artisan(["queue:retry-batch", &id.to_string()])
        .await
        .assert_successful();
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            let batch = queue::find_batch(id).await.unwrap().unwrap();
            assert!(!batch.is_finished());
            assert_eq!((batch.pending_jobs(), batch.failed_jobs()), (1, 0));
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            let batch = queue::find_batch(id).await.unwrap().unwrap();
            assert!(batch.is_finished());
            assert_eq!((batch.pending_jobs(), batch.failed_jobs()), (0, 0));
            assert_eq!(
                Db::table("job_batch_jobs")
                    .unwrap()
                    .r#where("status", "=", "succeeded")
                    .count()
                    .await
                    .unwrap(),
                2
            );
            for (name, count) in [
                ("retry:catch", 1),
                ("retry:then", 1),
                ("retry:finally", 2),
                ("retry-rest", 1),
            ] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    count
                );
            }
            Db::connection(None)
                .unwrap()
                .statement(
                    "UPDATE job_batches SET finished_at = ? WHERE id = ?",
                    &[1_i64.into(), id.to_string().into()],
                )
                .await
                .unwrap();
        })
        .await;
    app.artisan(["queue:prune-batches", "--hours=0"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            assert!(queue::find_batch(id).await.unwrap().is_none());
            assert_eq!(
                Db::table("job_batch_jobs").unwrap().count().await.unwrap(),
                0
            );
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_chain_callbacks_restore_input_in_independent_worker() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app().scope(async {
        let connection = Db::connection(None).unwrap();
        connection.unprepared("CREATE TABLE typed_job_people (id BIGINT PRIMARY KEY, name VARCHAR(100) NOT NULL)").await.unwrap();
        connection.unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)").await.unwrap();
        connection.unprepared("INSERT INTO typed_job_people (id,name) VALUES (1,'old'),(2,'missing')").await.unwrap();
        queue::chain(FailingChainRecord).then(ChainRecord("must-not-run".into()))
            .catch(ChainFailureRecord {label:"restored".into(),person:Person::find_or_fail(1).await.unwrap()})
            .catch(ChainFailureRecord {label:"missing".into(),person:Person::find_or_fail(2).await.unwrap()})
            .catch(record_chain_failure("after-missing".into())).await.unwrap();
        connection.unprepared("UPDATE typed_job_people SET name='current' WHERE id=1").await.unwrap();
        connection.unprepared("DELETE FROM typed_job_people WHERE id=2").await.unwrap();
    }).await;
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", app.root())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 1);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                2
            );
            for name in ["restored:current", "after-missing"] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            let connection = Db::connection(None).unwrap();
            connection
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
            connection
                .unprepared("DROP TABLE typed_job_people")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[derive(queue::Queueable)]
struct OrderedRecord {
    name: String,
    before: u64,
}

#[queue::job(name = "test.typed.ordered-record", queue = "people")]
impl OrderedRecord {
    async fn handle(self) -> openrust::Result<()> {
        assert_eq!(
            Db::table("typed_job_records")?.count().await?,
            self.before,
            "{}",
            self.name
        );
        ChainRecord(self.name).handle().await
    }
}

#[derive(queue::Queueable)]
struct UnencodableRecord(std::collections::BTreeMap<(u8, u8), u8>);

#[queue::job(name = "test.typed.unencodable", queue = "people")]
impl UnencodableRecord {
    async fn handle(self) {}
}

#[derive(queue::Queueable)]
struct EditChain {
    mode: String,
}

#[queue::job(name = "test.typed.edit-chain", queue = "people", tries = 2)]
impl EditChain {
    async fn handle(self, attempt: &Attempt) -> openrust::Result<()> {
        match self.mode.as_str() {
            "order" => {
                ChainRecord("head".into()).handle().await?;
                attempt.prepend_to_chain([
                    OrderedRecord {
                        name: "prepend-one".into(),
                        before: 2,
                    },
                    OrderedRecord {
                        name: "prepend-two".into(),
                        before: 3,
                    },
                ]);
                attempt.prepend_to_chain(OrderedRecord {
                    name: "prepend-zero".into(),
                    before: 1,
                });
                attempt.append_to_chain(OrderedRecord {
                    name: "tail".into(),
                    before: 5,
                });
                attempt.fail(openrust::fail("后续删除应覆盖此次失败"));
                attempt.delete();
            }
            "retry" if attempt.number() == 1 => {
                attempt.append_to_chain(ChainRecord("discarded-edit".into()));
                attempt.release(std::time::Duration::ZERO);
            }
            "fail-after-edit" => {
                attempt.append_to_chain(ChainRecord("failed-edit".into()));
                attempt.add_to_batch(ChainRecord("failed-addition".into()));
                return Err(openrust::fail("edited attempt failed"));
            }
            "retry" => attempt.append_to_chain(OrderedRecord {
                name: "retried-edit".into(),
                before: 6,
            }),
            "encode" => attempt.append_to_chain(UnencodableRecord(
                std::collections::BTreeMap::from([((1, 2), 3)]),
            )),
            _ => unreachable!(),
        }
        Ok(())
    }
}

#[tokio::test]
async fn runs_jobs_uses_fresh_context_and_restores_caller() {
    use openrust::{log::context::Context, testing::RunsJobs};
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    let application = app.app();
    application
        .scope(async {
            Context::add("caller", json!("outside")).unwrap();
            application.job(ContextProbe).await.assert_succeeded();
            application
                .job(ContextProbe)
                .attempt(2)
                .await
                .assert_succeeded();
            application.callback(ContextProbe).finally().await.unwrap();
            assert_eq!(Context::get("caller").unwrap(), Some(json!("outside")));
            assert!(Context::get("attempt").unwrap().is_none());
        })
        .await;
}

#[derive(queue::Queueable)]
struct ContextProbe;

#[queue::job(name = "test.typed.context-probe")]
impl ContextProbe {
    async fn handle(self) {
        use openrust::log::context::Context;
        assert!(Context::get("caller").unwrap().is_none());
        assert!(Context::get("attempt").unwrap().is_none());
        Context::add("attempt", json!(true)).unwrap();
    }
}

#[derive(queue::Queueable)]
struct NativeContextProbe {
    value: String,
}

#[openrust::once]
async fn native_context_memo() -> String {
    openrust::context::get::<String>("value").unwrap()
}

#[queue::job(name = "test.typed.native-context-probe", queue = "people")]
impl NativeContextProbe {
    async fn handle(self) -> openrust::Result<()> {
        use openrust::context::{self, Context};
        let scope = Context::current().expect("任务上下文");
        assert!(!scope.is_request());
        assert_eq!(context::get::<String>("value"), Some(self.value.clone()));
        assert_eq!(
            context::get_hidden::<String>("token"),
            Some(self.value.clone())
        );
        assert!(!context::all().contains_key("token"));
        assert!(!context::has("processed"));
        assert_eq!(native_context_memo().await, self.value);
        context::add("value", "changed");
        context::add("processed", true);
        let memo = tokio::spawn(scope.scope(native_context_memo()))
            .await
            .unwrap();
        assert_eq!(memo, self.value);
        Db::connection(None)?
            .statement(
                "INSERT INTO typed_job_records (name) VALUES (?)",
                &[memo.into()],
            )
            .await?;
        Ok(())
    }
}

#[tokio::test]
async fn native_context_values_and_memos_are_isolated_in_an_independent_worker() {
    use openrust::{context, database::migrations::MigrationEntry};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            for value in ["first", "second"] {
                context::add("value", value);
                context::add_hidden("token", value);
                NativeContextProbe {
                    value: value.into(),
                }
                .dispatch()
                .await
                .unwrap();
            }
            assert_eq!(native_context_memo().await, "second");
        })
        .await;
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", app.root())
            .env("TYPED_WORKER_MAX_JOBS", "2")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
            let connection = Db::connection(None).unwrap();
            let records = connection
                .select("SELECT name FROM typed_job_records ORDER BY name", &[])
                .await
                .unwrap();
            assert_eq!(records.len(), 2);
            assert_eq!(records[0].get("name"), Some(&"first".into()));
            assert_eq!(records[1].get("name"), Some(&"second".into()));
            connection
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[queue::callback(name = "test.typed.context-probe-callback")]
impl ContextProbe {
    async fn finally(self, _batch: &queue::Batch) {
        self.handle().await;
    }
}

#[tokio::test]
async fn runs_jobs_restores_current_models_and_observes_missing_policy() {
    use openrust::{database::migrations::MigrationEntry, testing::RunsJobs};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let (person, missing) = app
        .app()
        .scope(async {
            let db = Db::connection(None).unwrap();
            db.unprepared(
                "CREATE TABLE typed_job_people (id BIGINT PRIMARY KEY, name VARCHAR(100) NOT NULL)",
            )
            .await
            .unwrap();
            db.unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            db.unprepared(
                "INSERT INTO typed_job_people (id,name) VALUES (1,'initial'),(2,'missing')",
            )
            .await
            .unwrap();
            let person = Person::find_or_fail(1).await.unwrap();
            let missing = Person::find_or_fail(2).await.unwrap();
            db.unprepared("UPDATE typed_job_people SET name='current' WHERE id=1")
                .await
                .unwrap();
            db.unprepared("DELETE FROM typed_job_people WHERE id=2")
                .await
                .unwrap();
            (person, missing)
        })
        .await;
    let application = app.app();
    application
        .job(RecordPerson {
            person: person.clone(),
            fail: false,
        })
        .await
        .assert_succeeded();
    application
        .job(RecordPerson {
            person: person.clone(),
            fail: true,
        })
        .await
        .assert_failed();
    application
        .job(RecordPerson {
            person: missing.clone(),
            fail: false,
        })
        .await
        .assert_deleted();
    let failed = application
        .job(RequiredPerson {
            person: missing.clone(),
        })
        .await;
    let cause = failed
        .assert_failed_with::<queue::MissingModels>()
        .error()
        .unwrap()
        .downcast_ref::<queue::MissingModels>()
        .unwrap();
    assert_eq!(cause.model(), "Person");
    assert_eq!(cause.keys(), &["2"]);
    application
        .callback(ChainFailureRecord {
            label: "callback".into(),
            person,
        })
        .catch(openrust::fail("chain failure fixture"))
        .await
        .unwrap();
    application
        .callback(ChainFailureRecord {
            label: "missing".into(),
            person: missing,
        })
        .catch(openrust::fail("chain failure fixture"))
        .await
        .unwrap();
    application
        .scope(async {
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                2
            );
            for name in ["current", "callback:current"] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            let db = Db::connection(None).unwrap();
            db.unprepared("DROP TABLE typed_job_records").await.unwrap();
            db.unprepared("DROP TABLE typed_job_people").await.unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[derive(queue::Queueable)]
struct TestAttemptFailure {
    panic: bool,
}

#[queue::job]
impl TestAttemptFailure {
    async fn handle(self) -> openrust::Result<()> {
        if self.panic {
            panic!("test attempt panic");
        }
        Err(std::io::Error::other("test attempt error").into())
    }
}

#[tokio::test]
async fn runs_jobs_wraps_middleware_and_retains_failure_types() {
    use openrust::testing::RunsJobs;
    let mut app = TestApp::create(|builder| {
        builder.with_services(|services| {
            services.instance(MiddlewareEvents::default());
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    let application = app.app();
    application
        .job(MiddlewareJob { skip: false })
        .await
        .assert_succeeded();
    application
        .job(MiddlewareJob { skip: true })
        .await
        .assert_succeeded();
    let events = application.make::<MiddlewareEvents>().await.unwrap();
    assert_eq!(
        *events.0.lock().unwrap(),
        [
            "outer:before",
            "inner:before",
            "handle",
            "inner:after",
            "outer:after",
            "outer:before",
            "inner:before",
            "inner:after",
            "outer:after"
        ]
    );
    application
        .job(TestAttemptFailure { panic: false })
        .await
        .assert_failed_with::<std::io::Error>();
    let panic = application.job(TestAttemptFailure { panic: true }).await;
    panic.assert_failed();
    assert!(
        panic
            .error()
            .unwrap()
            .to_string()
            .contains("test attempt panic")
    );
}

#[tokio::test]
async fn runs_jobs_executes_single_attempt_and_callbacks_without_queue() {
    use openrust::{database::migrations::MigrationEntry, testing::RunsJobs};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            let connection = Db::connection(None).unwrap();
            connection
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
        })
        .await;
    let application = app.app();
    application
        .job(ChainRecord("direct".into()))
        .await
        .assert_succeeded();
    application
        .job(EditChain {
            mode: "retry".into(),
        })
        .await
        .assert_released_after(std::time::Duration::ZERO)
        .assert_chained::<ChainRecord>();
    let edited = application
        .job(EditChain {
            mode: "retry".into(),
        })
        .attempt(2)
        .await;
    edited.assert_succeeded().assert_chained::<OrderedRecord>();
    assert_eq!(
        edited.chain().get::<OrderedRecord>(0).unwrap().name,
        "retried-edit"
    );
    let dynamic = application
        .job(DynamicBatchRecord { cancel: false })
        .in_batch()
        .await;
    dynamic.assert_released();
    assert_eq!(dynamic.added_to_batch().names(), [ChainRecord::NAME]);
    let failed_edit = application
        .job(EditChain {
            mode: "fail-after-edit".into(),
        })
        .in_batch()
        .await;
    failed_edit.assert_failed().assert_chained::<ChainRecord>();
    assert_eq!(failed_edit.added_to_batch().names(), [ChainRecord::NAME]);
    let dynamic = application
        .job(DynamicBatchRecord { cancel: false })
        .in_batch()
        .attempt(2)
        .await;
    dynamic.assert_deleted();
    assert_eq!(
        dynamic.added_to_batch().names(),
        [ChainRecord::NAME, ChainRecord::NAME]
    );
    application
        .job(DynamicBatchRecord { cancel: true })
        .in_batch()
        .await
        .assert_released()
        .assert_batch_cancelled();
    let failed = application.job(FailingChainRecord).await;
    failed.assert_failed();
    assert!(
        failed
            .error()
            .unwrap()
            .to_string()
            .contains("chain failure fixture")
    );
    application
        .callback(BatchRecord("direct".into()))
        .then()
        .await
        .unwrap();
    application
        .callback(BatchRecord("direct".into()))
        .catch(openrust::fail("chain failure fixture"))
        .await
        .unwrap();
    application
        .callback(BatchRecord("direct".into()))
        .total_jobs(u64::MAX)
        .failed_jobs(u64::MAX / 2)
        .cancelled()
        .finally()
        .await
        .unwrap();
    application
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("job_batches").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                4
            );
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_chain_edits_join_only_successful_attempts() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            queue::chain(EditChain {
                mode: "order".into(),
            })
            .then(OrderedRecord {
                name: "original".into(),
                before: 4,
            })
            .await
            .unwrap();
        })
        .await;
    for step in 0..6 {
        let run = app
            .artisan([
                "queue:work",
                "database",
                "--queue=people",
                "--once",
                "--sleep=0",
                "--force",
                "--json",
            ])
            .await;
        run.assert_successful();
        let expected = if step == 0 { "deleted" } else { "success" };
        assert!(
            run.stdout
                .lines()
                .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
                .any(|entry| entry["status"] == expected && entry["attempts"] == 1),
            "{}",
            run.stdout
        );
    }
    app.app()
        .scope(async {
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                6
            );
            EditChain {
                mode: "retry".into(),
            }
            .dispatch()
            .await
            .unwrap();
        })
        .await;
    for _ in 0..3 {
        app.artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    app.app()
        .scope(async {
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                7
            );
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .r#where("name", "=", "retried-edit")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            queue::chain(EditChain {
                mode: "encode".into(),
            })
            .then(ChainRecord("must-not-run".into()))
            .await
            .unwrap();
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 1);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                7
            );
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[derive(queue::Queueable)]
struct ProtectedRecord(String);

fn protected_database_config(
    root: &std::path::Path,
    env: &openrust::config::Environment,
) -> Result<std::collections::BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    let mut config = database_config(root, env)?;
    config.insert(
        "app".into(),
        json!({"locale":"en","key":"a".repeat(32),"cipher":"AES-256-CBC"}),
    );
    Ok(config)
}

#[queue::job(name = "test.typed.protected-record", queue = "people")]
impl ProtectedRecord {
    async fn handle(self) -> openrust::Result<()> {
        use openrust::{encryption::Crypt, log::context::Context};
        assert_eq!(Context::get("stage")?, Some(json!("dispatch")));
        assert_eq!(Context::get_hidden("private")?, None);
        let value = String::from_utf8(Crypt::decrypt_string(&self.0)?)?;
        ChainRecord(value).handle().await
    }
}

#[tokio::test]
async fn bulk_keeps_unique_and_debounced_jobs_between_encrypted_deliveries() -> openrust::Result<()>
{
    use openrust::{
        database::migrations::MigrationEntry, encryption::Crypt, log::context::Context,
    };
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(protected_database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            let connection = Db::connection(None)?;
            connection
                .unprepared("CREATE TABLE unique_records (id INTEGER)")
                .await?;
            connection
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await?;
            Context::dehydrating(|context| context.forget_hidden("private"))?;
            Context::add_hidden("private", json!("private-marker"))?;
            Context::add("stage", json!("dispatch"))?;
            let ids = openrust::db::transaction(async |_| {
                let ids = queue::bulk((
                    ProtectedRecord(Crypt::encrypt_string("protected-first")?),
                    DebouncedRecord {
                        key: "bulk".into(),
                        message: "superseded".into(),
                    },
                    UniqueRecord(9),
                    UniqueRecord(9),
                    DebouncedRecord {
                        key: "bulk".into(),
                        message: "latest".into(),
                    },
                    ProtectedRecord(Crypt::encrypt_string("protected-last")?),
                ))
                .await?;
                assert_eq!(Db::table("jobs")?.count().await?, 0);
                Context::add("stage", json!("commit"))?;
                Ok(ids)
            })
            .await?;
            assert_eq!(ids.len(), 6);
            assert_eq!(Context::get("stage")?, Some(json!("commit")));
            assert_eq!(
                Context::get_hidden("private")?,
                Some(json!("private-marker"))
            );
            assert_eq!(Db::table("jobs")?.count().await?, 5);
            for marker in ["%protected-first%", "%protected-last%", "%private-marker%"] {
                assert_eq!(
                    Db::table("jobs")?
                        .r#where("payload", "like", marker)
                        .count()
                        .await?,
                    0
                );
            }
            Ok::<_, openrust::Error>(())
        })
        .await?;
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    // 独立进程只计算 Worker 自身的内存，同时验证密钥及防抖记录可跨进程读取。
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(45),
        tokio::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", app.root())
            .env("TYPED_WORKER_PROTECTED", "1")
            .env("TYPED_WORKER_DRAIN", "1")
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    assert!(output.status.success(), "{output:?}");
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs")?.count().await?, 0);
            assert_eq!(Db::table("failed_jobs")?.count().await?, 0);
            assert_eq!(Db::table("unique_records")?.count().await?, 1);
            assert_eq!(Db::table("typed_job_records")?.count().await?, 3);
            for name in ["protected-first", "latest", "protected-last"] {
                assert_eq!(
                    Db::table("typed_job_records")?
                        .r#where("name", "=", name)
                        .count()
                        .await?,
                    1
                );
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn typed_chain_dispatches_each_debounced_step_at_its_turn() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            let queue::ChainDispatched::Job(first) = queue::chain(DebouncedRecord {
                key: "chain".into(),
                message: "old".into(),
            })
            .then(ChainRecord("must-not-run".into()))
            .await
            .unwrap() else {
                panic!("expected job")
            };
            let queue::ChainDispatched::Job(second) = queue::chain((
                ChainRecord("first-link".into()),
                DebouncedRecord {
                    key: "chain".into(),
                    message: "latest".into(),
                },
            ))
            .then([
                ChainRecord("third-link".into()),
                ChainRecord("fourth-link".into()),
            ])
            .await
            .unwrap() else {
                panic!("expected job")
            };
            assert_ne!(first, second);
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 2);
            assert!(queue::chain(Vec::<ChainRecord>::new()).await.is_err());
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                1
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 2);
        })
        .await;
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    for _ in 0..4 {
        app.artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                4
            );
            for name in ["first-link", "latest", "third-link", "fourth-link"] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", name)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            queue::chain((
                DebouncedRecord {
                    key: "sync".into(),
                    message: "sync-first".into(),
                },
                DebouncedRecord {
                    key: "sync".into(),
                    message: "sync-second".into(),
                },
            ))
            .on_connection("sync")
            .await
            .unwrap();
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                6
            );
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[derive(queue::Queueable)]
struct RetriedRecord {
    message: String,
    retry: bool,
}

#[queue::job(name = "test.typed.debounce-retry", queue = "people", debounce_for = 2.seconds(), tries = 3)]
impl RetriedRecord {
    async fn handle(self, attempt: &Attempt) -> openrust::Result<()> {
        Db::connection(None)?
            .statement(
                "INSERT INTO typed_job_records (name) VALUES (?)",
                &[format!("{}:{}", self.message, attempt.number()).into()],
            )
            .await?;
        if self.retry && attempt.number() == 1 {
            attempt.release(std::time::Duration::ZERO);
        }
        Ok(())
    }
}

#[queue::middleware]
async fn replace_before_handle(next: queue::Next) -> openrust::Result<()> {
    WindowRecord { replace: false }.dispatch().await?;
    next.run().await
}

#[derive(queue::Queueable)]
struct WindowRecord {
    replace: bool,
}

#[queue::job(name = "test.typed.window", queue = "people", debounce_for = 2.seconds(), max_wait = 500.milliseconds())]
impl WindowRecord {
    fn middleware(&self) -> impl queue::IntoMiddleware {
        self.replace.then_some(replace_before_handle)
    }

    async fn handle(self) {}
}

#[tokio::test]
async fn debounce_preserves_a_newer_window_and_honors_subsecond_deadlines() {
    use openrust::{cache::Cache, database::migrations::MigrationEntry, time::Timestamp};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let name = "test.typed.window";
    let since = format!("queue:debounce-wait:{}:{name}:", name.len());
    app.app()
        .travel_to(Timestamp::new(2_000_000_000, 750_000_000).unwrap());
    app.app()
        .scope(async {
            WindowRecord { replace: true }
                .dispatch()
                .delay(std::time::Duration::ZERO)
                .await
                .unwrap();
        })
        .await;
    // 旧任务通过 Worker 检查后，中间件又派发了同键的新任务。
    let output = app
        .artisan([
            "queue:work",
            "database",
            "--queue=people",
            "--once",
            "--force",
            "--json",
        ])
        .await;
    output.assert_successful();
    assert!(
        output.stdout.contains("\"status\":\"success\""),
        "{}",
        output.stdout
    );
    app.app()
        .scope(async {
            assert!(
                Cache::get(&since).await.unwrap().is_some(),
                "旧处理器清除了新任务的窗口"
            );
            app.app()
                .travel_to(Timestamp::new(2_000_000_001, 249_999_999).unwrap());
            WindowRecord { replace: false }.dispatch().await.unwrap();
            assert!(
                Cache::get(&since).await.unwrap().is_some(),
                "截止前仍应等待"
            );
            app.app()
                .travel_to(Timestamp::new(2_000_000_001, 250_000_000).unwrap());
            WindowRecord { replace: false }.dispatch().await.unwrap();
            assert!(
                Cache::get(&since).await.unwrap().is_none(),
                "到期应关闭窗口"
            );
            // 旧版本只写入秒数；回拨不能误判为到期，也不能重新起算窗口。
            Cache::put(
                &since,
                &openrust::cache::Value::from(2_000_000_002_i64),
                std::time::Duration::from_secs(60),
            )
            .await
            .unwrap();
            WindowRecord { replace: false }.dispatch().await.unwrap();
            assert!(Cache::get(&since).await.unwrap().is_some());
            app.app()
                .travel_to(Timestamp::new(2_000_000_002, 500_000_000).unwrap());
            WindowRecord { replace: false }.dispatch().await.unwrap();
            assert!(Cache::get(&since).await.unwrap().is_none());
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[queue::middleware]
async fn hold_debounced(attempt: &Attempt, _next: queue::Next) -> openrust::Result<()> {
    attempt.release(std::time::Duration::from_secs(60));
    Ok(())
}

#[derive(queue::Queueable)]
struct HeldRecord {
    hold: bool,
}

#[queue::job(name = "test.typed.debounce-held", queue = "people", debounce_for = 2.seconds(), max_wait = 5.seconds())]
impl HeldRecord {
    fn middleware(&self) -> impl queue::IntoMiddleware {
        self.hold.then_some(hold_debounced)
    }

    async fn handle(self) -> openrust::Result<()> {
        Db::connection(None)?
            .statement(
                "INSERT INTO typed_job_records (name) VALUES (?)",
                &["held-replacement".into()],
            )
            .await?;
        Ok(())
    }
}

#[tokio::test]
async fn database_debounce_ignores_a_stale_but_valid_default_cache_owner() {
    use openrust::{
        cache::{Cache, CacheTables},
        contracts::cache::Repository as _,
        database::migrations::MigrationEntry,
    };
    static MIGRATIONS: &[MigrationEntry] = &[
        MigrationEntry::new(
            "database/migrations/0001_queue.rs",
            &queue_migration::Definition,
        ),
        MigrationEntry::new("database/migrations/0002_cache.rs", &CacheTables),
    ];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut config = database_config(root, env)?;
                config.get_mut("cache").unwrap()["stores"]["authority"] =
                    json!({"driver":"database","table":"cache"});
                config.get_mut("queue").unwrap()["debounce_store"] = json!("authority");
                config.get_mut("queue").unwrap()["debounce_fail_closed"] = json!(true);
                Ok(config)
            })
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app
        .app()
        .scope(async {
            let name = "test.typed.debounce-retry";
            let key = format!("queue:debounce:{}:{name}:", name.len());
            let db = Db::connection(None).unwrap();
            db.unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            let authority = Cache::store(Some("authority")).unwrap();
            for message in ["old", "new"] {
                RetriedRecord {
                    message: message.into(),
                    retry: false,
                }
                .dispatch()
                .delay(std::time::Duration::ZERO)
                .await
                .unwrap();
                let current = authority.get(&key).await.unwrap().unwrap();
                if message == "old" {
                    Cache::put(&key, &current, std::time::Duration::from_secs(60))
                        .await
                        .unwrap();
                } else {
                    assert_ne!(Cache::get(&key).await.unwrap(), Some(current));
                }
            }
            db
        })
        .await;
    for status in ["debounced", "success"] {
        let result = app
            .artisan([
                "queue:work",
                "database",
                "--queue=people",
                "--once",
                "--force",
                "--json",
            ])
            .await;
        result.assert_successful();
        assert!(result.stdout.contains(status), "{}", result.stdout);
    }
    assert_eq!(db.table("typed_job_records").count().await.unwrap(), 1);
    assert_eq!(
        db.table("typed_job_records")
            .value::<String>("name")
            .await
            .unwrap()
            .as_deref(),
        Some("new:1")
    );
    db.unprepared("DROP TABLE typed_job_records").await.unwrap();
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn strict_debounce_retries_until_the_cache_owner_is_known() {
    use openrust::{cache::Cache, database::migrations::MigrationEntry};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut config = database_config(root, env)?;
                config.get_mut("queue").unwrap()["debounce_fail_closed"] = json!(true);
                Ok(config)
            })
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let name = "test.typed.debounce-retry";
    let key = format!("queue:debounce:{}:{name}:", name.len());
    let db = app
        .app()
        .scope(async { Db::connection(None).unwrap() })
        .await;
    db.unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
        .await
        .unwrap();
    let owner = app
        .app()
        .scope(async {
            RetriedRecord {
                message: "restored".into(),
                retry: false,
            }
            .dispatch()
            .delay(std::time::Duration::ZERO)
            .await
            .unwrap();
            let owner = Cache::get(&key).await.unwrap().unwrap();
            assert!(Cache::forget(&key).await.unwrap());
            owner
        })
        .await;
    let worker = [
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--force",
        "--json",
    ];
    let result = app.artisan(worker).await;
    result.assert_successful();
    assert!(
        result.stdout.contains("released_after_exception"),
        "{}",
        result.stdout
    );
    assert_eq!(db.table("typed_job_records").count().await.unwrap(), 0);
    assert_eq!(db.table("jobs").count().await.unwrap(), 1);
    app.app()
        .scope(async {
            let job = RetriedRecord {
                message: "restored".into(),
                retry: false,
            };
            let id: JobId = owner.as_str().unwrap().parse().unwrap();
            let other: JobId = "00000000-0000-4000-8000-000000000001".parse().unwrap();
            assert!(queue::recover_debounce_owner(&job, id).await.unwrap());
            assert!(!queue::recover_debounce_owner(&job, other).await.unwrap());
            assert_eq!(Cache::get(&key).await.unwrap(), Some(owner.clone()));
            let pending = openrust::cache::Value::from(format!("pending:{id}").as_str());
            Cache::put(&key, &pending, std::time::Duration::from_secs(60))
                .await
                .unwrap();
            assert!(!queue::recover_debounce_owner(&job, other).await.unwrap());
            assert!(
                RetriedRecord {
                    message: "competing".into(),
                    retry: false
                }
                .dispatch()
                .await
                .is_err()
            );
            assert_eq!(Cache::get(&key).await.unwrap(), Some(pending));
            assert!(queue::recover_debounce_owner(&job, id).await.unwrap());
            assert_eq!(Cache::get(&key).await.unwrap(), Some(owner));
        })
        .await;
    app.artisan(worker).await.assert_successful();
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(
        db.table("typed_job_records")
            .r#where("name", "=", "restored:2")
            .count()
            .await
            .unwrap(),
        1
    );
    db.unprepared("DROP TABLE typed_job_records").await.unwrap();
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_job_debounce_skips_superseded_redelivery() {
    use openrust::{database::migrations::MigrationEntry, time::ToSpan};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            RetriedRecord {
                message: "old".into(),
                retry: true,
            }
            .dispatch()
            .delay(0.seconds())
            .await
            .unwrap();
        })
        .await;
    let worker = || async {
        let output = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "typed_worker_fixture",
                    "--ignored",
                    "--nocapture",
                ])
                .env("TYPED_WORKER_ROOT", app.root())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    };
    worker().await;
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 1);
            RetriedRecord {
                message: "latest".into(),
                retry: false,
            }
            .dispatch()
            .delay(0.seconds())
            .await
            .unwrap();
        })
        .await;
    worker().await;
    worker().await;
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                2
            );
            for message in ["old:1", "latest:1"] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", message)
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
            HeldRecord { hold: true }
                .dispatch()
                .delay(0.seconds())
                .await
                .unwrap();
        })
        .await;
    worker().await;
    app.app()
        .scope(async {
            let name = "test.typed.debounce-held";
            let since = format!("queue:debounce-wait:{}:{name}:", name.len());
            assert!(openrust::cache::Cache::get(&since).await.unwrap().is_some());
            app.app().travel(5.seconds());
            HeldRecord { hold: false }.dispatch().await.unwrap();
            assert!(openrust::cache::Cache::get(&since).await.unwrap().is_none());
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .r#where("name", "=", "held-replacement")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 1);
            app.app().travel_back();
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typed_job_debounce_keeps_latest_per_key() {
    use openrust::{cache::Cache, database::migrations::MigrationEntry, time::ToSpan};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)")
                .await
                .unwrap();
            for (key, message) in [("one", "old"), ("one", "latest"), ("two", "separate")] {
                DebouncedRecord {
                    key: key.into(),
                    message: message.into(),
                }
                .dispatch()
                .delay(0.seconds())
                .await
                .unwrap();
            }
            DebouncedRecord {
                key: "rollback".into(),
                message: "committed".into(),
            }
            .dispatch()
            .delay(0.seconds())
            .await
            .unwrap();
            let mut transaction = Db::begin_transaction().await.unwrap();
            transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        DebouncedRecord {
                            key: "rollback".into(),
                            message: "rolled-back".into(),
                        }
                        .dispatch()
                        .delay(0.seconds())
                        .await
                        .unwrap();
                        Ok(())
                    })
                })
                .await
                .unwrap();
            transaction.roll_back(None).await.unwrap();

            DebouncedRecord {
                key: "rejected".into(),
                message: "superseded-before-error".into(),
            }
            .dispatch()
            .delay(0.seconds())
            .await
            .unwrap();
            DebouncedRecord {
                key: "rejected".into(),
                message: "before-error".into(),
            }
            .dispatch()
            .delay(0.seconds())
            .await
            .unwrap();
            assert!(
                DebouncedRecord {
                    key: "rejected".into(),
                    message: "rejected".into()
                }
                .dispatch()
                .on_queue("")
                .await
                .is_err()
            );

            let db = Db::connection(None).unwrap();
            let name = "test.typed.debounce";
            let latest = format!("queue:debounce:{}:{name}:rejected", name.len());
            let since = format!("queue:debounce-wait:{}:{name}:rejected", name.len());
            let previous = Cache::get(&latest).await.unwrap().unwrap();
            let window = Cache::get(&since).await.unwrap().unwrap();
            db.unprepared("ALTER TABLE jobs RENAME TO unavailable_jobs")
                .await
                .unwrap();
            for seconds in [0, 5] {
                app.app().travel(seconds.seconds());
                assert!(
                    DebouncedRecord {
                        key: "rejected".into(),
                        message: "write-error".into()
                    }
                    .dispatch()
                    .await
                    .is_err()
                );
                assert_eq!(Cache::get(&latest).await.unwrap().as_ref(), Some(&previous));
                assert_eq!(Cache::get(&since).await.unwrap().as_ref(), Some(&window));
                app.app().travel_back();
            }
            db.unprepared("ALTER TABLE unavailable_jobs RENAME TO jobs")
                .await
                .unwrap();
            DebouncedRecord {
                key: "wait".into(),
                message: "waiting".into(),
            }
            .dispatch()
            .delay(0.seconds())
            .await
            .unwrap();
            app.app().travel(5.seconds());
            DebouncedRecord {
                key: "wait".into(),
                message: "forced".into(),
            }
            .dispatch()
            .await
            .unwrap();
            app.app().travel_back();
            DebouncedRecord {
                key: "wait".into(),
                message: "new-window".into(),
            }
            .dispatch()
            .delay(0.seconds())
            .await
            .unwrap();

            for message in ["sync-first", "sync-second"] {
                DebouncedRecord {
                    key: "one".into(),
                    message: message.into(),
                }
                .dispatch_sync()
                .await
                .unwrap();
            }

            // 标识按 UUID 值比较。损坏的标识不能证明任务已被替换。
            for key in ["compact", "invalid"] {
                let id = DebouncedRecord {
                    key: key.into(),
                    message: key.into(),
                }
                .dispatch()
                .delay(0.seconds())
                .await
                .unwrap();
                let cache_key = format!("queue:debounce:{}:{name}:{key}", name.len());
                let compact = id.to_string().replace('-', "").to_uppercase();
                let value = if key == "compact" {
                    compact.as_str()
                } else {
                    "invalid-id"
                };
                assert!(
                    Cache::put(
                        &cache_key,
                        &openrust::cache::Value::from(value),
                        std::time::Duration::from_secs(600)
                    )
                    .await
                    .unwrap()
                );
            }

            DebouncedRecord {
                key: "cache-error".into(),
                message: "before-cache-error".into(),
            }
            .dispatch()
            .delay(0.seconds())
            .await
            .unwrap();
            let name = "test.typed.debounce";
            let key = format!("queue:debounce:{}:{name}:cache-error", name.len());
            let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, key.as_bytes());
            let file = digest
                .as_ref()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            let entry = app
                .root()
                .join("control-cache/entries")
                .join(format!("{file}.record"));
            assert!(entry.is_file());
            std::fs::write(entry, b"invalid cache record").unwrap();
            assert!(Cache::get(&key).await.is_err());
            let queued = Db::table("jobs").unwrap().count().await.unwrap();
            assert!(
                DebouncedRecord {
                    key: "cache-error".into(),
                    message: "rejected-cache-error".into(),
                }
                .dispatch()
                .await
                .is_err()
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), queued);
        })
        .await;
    for _ in 0..12 {
        let output = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "typed_worker_fixture",
                    "--ignored",
                    "--nocapture",
                ])
                .env("TYPED_WORKER_ROOT", app.root())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .count()
                    .await
                    .unwrap(),
                11
            );
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .r#where("name", "=", "latest")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            for message in [
                "committed",
                "before-error",
                "forced",
                "new-window",
                "sync-first",
                "sync-second",
                "before-cache-error",
                "compact",
                "invalid",
            ] {
                assert_eq!(
                    Db::table("typed_job_records")
                        .unwrap()
                        .r#where("name", "=", message)
                        .count()
                        .await
                        .unwrap(),
                    1,
                    "{message}"
                );
            }
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .r#where("name", "=", "separate")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

async fn run_typed_worker_once(root: &std::path::Path, tries: Option<u32>) {
    let mut worker = tokio::process::Command::new(std::env::current_exe().unwrap());
    if let Some(tries) = tries {
        worker.env("TYPED_WORKER_TRIES", tries.to_string());
    }
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        worker
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", root)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
#[ignore = "由独立类型化 Worker 消费者启动"]
async fn typed_worker_fixture() {
    let root = std::path::PathBuf::from(std::env::var_os("TYPED_WORKER_ROOT").unwrap());
    let builder = openrust::Application::configure_at(root);
    let mut builder = if std::env::var_os("TYPED_WORKER_TENANT").is_some() {
        builder.with_config(tenant_database_config)
    } else if std::env::var_os("TYPED_WORKER_PROTECTED").is_some() {
        builder.with_config(protected_database_config)
    } else {
        builder.with_config(database_config)
    };
    if std::env::var_os("TYPED_EVENT_PROVIDER").is_some() {
        builder = builder.with_providers(vec![Box::new(TypedEventProvider)]);
    } else if std::env::var_os("TYPED_WORKER_EXIT_AFTER_BATCH_START").is_some() {
        builder = builder.with_providers(vec![Box::new(ExitOnBatchEvent(
            openrust::bus::events::BatchStarted::NAME,
        ))]);
    } else if std::env::var_os("TYPED_WORKER_EXIT_AFTER_BATCH_DISPATCH").is_some() {
        builder = builder.with_providers(vec![Box::new(ExitOnBatchEvent(
            openrust::bus::events::BatchDispatched::NAME,
        ))]);
    }
    let app = builder.create();
    let connection = std::env::var("TYPED_WORKER_CONNECTION").unwrap_or_else(|_| "database".into());
    let mut args = vec![
        "queue:work",
        connection.as_str(),
        "--queue=people",
        "--sleep=0",
        "--force",
    ]
    .into_iter()
    .map(std::ffi::OsString::from)
    .collect::<Vec<_>>();
    if let Ok(jobs) = std::env::var("TYPED_WORKER_MAX_JOBS") {
        args.push(format!("--max-jobs={jobs}").into());
    } else if std::env::var_os("TYPED_WORKER_DRAIN").is_some() {
        args.push("--stop-when-empty".into());
    } else {
        args.push("--once".into());
    }
    if let Ok(tries) = std::env::var("TYPED_WORKER_TRIES") {
        args.push(format!("--tries={tries}").into());
    }
    assert_eq!(app.handle_command(&args).await.unwrap(), 0);
}

struct ExitOnBatchEvent(&'static str);

impl openrust::support::ServiceProvider for ExitOnBatchEvent {
    fn boot<'a>(
        &'a mut self,
        _: &'a openrust::Application,
    ) -> openrust::http::HttpFuture<'a, openrust::support::ProviderResult> {
        Box::pin(async move {
            openrust::support::facades::Event::listen(
                self.0,
                std::sync::Arc::new(ExitOnBatchEvent(self.0)),
                openrust::events::Delivery::Sync,
            )?;
            Ok(())
        })
    }
}

#[tokio::test]
async fn typed_worker_restores_models_from_their_source_connections() {
    use openrust::{database::migrations::MigrationEntry, event, model::Model as _};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(tenant_database_config)
            .with_migrations(MIGRATIONS)
            .with_providers(vec![Box::new(TypedEventProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app().scope(async {
        let default = Db::connection(None).unwrap();
        let tenant = Db::connection(Some("tenant")).unwrap();
        for db in [&default, &tenant] {
            db.unprepared("CREATE TABLE typed_job_people (id BIGINT PRIMARY KEY, name VARCHAR(100) NOT NULL)").await.unwrap();
        }
        default.unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)").await.unwrap();
        default.unprepared("INSERT INTO typed_job_people (id,name) VALUES (1,'base'),(2,'base-only')").await.unwrap();
        tenant.unprepared("INSERT INTO typed_job_people (id,name) VALUES (1,'tenant'),(2,'removed')").await.unwrap();

        let base = Person::find_or_fail(1_i64).await.unwrap();
        let alternate = Db::using_connection("tenant", async { Person::find_or_fail(1_i64).await }).await.unwrap();
        assert_eq!(alternate.name, "tenant");
        let removed = Person::query_on(&tenant).find(2_i64).await.unwrap().unwrap();
        let job = || RecordPeopleFromConnections {
            person: Some(alternate.clone()),
            people: vec![base.clone(), alternate.clone(), removed.clone(), base.clone()],
        };
        let payload = Db::using_connection("tenant", async {
            let mut rows = queue::__queueable::ModelRows::new();
            Ok(queue::Queueable::__store(&job(), &mut rows).unwrap())
        }).await.unwrap();
        assert_eq!(payload["people"], json!([
            1, {"key":1,"connection":"tenant"}, {"key":2,"connection":"tenant"}, 1
        ]));
        let fake = queue::fake().only::<RecordPeopleFromConnections>();
        job().dispatch().await.unwrap();
        fake.assert_pushed_where::<RecordPeopleFromConnections>(|job| {
            job.people[0].name == "base" && job.people[1].name == "tenant"
        });
        drop(fake);

        job().dispatch().await.unwrap();
        event::dispatch(TypedPersonEvent { person: alternate, enabled: true }).await.unwrap();
        RequiredPerson { person: removed }.dispatch().await.unwrap();
        tenant.unprepared("UPDATE typed_job_people SET name='tenant-current' WHERE id=1").await.unwrap();
        tenant.unprepared("DELETE FROM typed_job_people WHERE id=2").await.unwrap();
        assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 3);
    }).await;

    let output = tokio::time::timeout(
        std::time::Duration::from_secs(25),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "typed_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("TYPED_WORKER_ROOT", app.root())
            .env("TYPED_WORKER_TENANT", "1")
            .env("TYPED_WORKER_MAX_JOBS", "3")
            .env("TYPED_EVENT_PROVIDER", "1")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 1);
            let records = Db::table("typed_job_records")
                .unwrap()
                .order_by("name")
                .pluck_values("name")
                .await
                .unwrap();
            assert_eq!(
                records,
                [
                    "base,tenant-current,base,tenant-current".into(),
                    "tenant-current".into()
                ]
            );
            for name in ["test", "tenant"] {
                let db = Db::connection(Some(name)).unwrap();
                db.unprepared("DROP TABLE typed_job_people").await.unwrap();
            }
            Db::connection(None)
                .unwrap()
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

impl openrust::contracts::events::Listener for ExitOnBatchEvent {
    fn handle<'a>(
        &'a self,
        _: &'a dyn openrust::contracts::events::Event,
        _: &'a mut openrust::events::EventContext<'_>,
    ) -> openrust::events::EventFuture<
        'a,
        openrust::events::EventResult<Option<openrust::events::ListenerResponse>>,
    > {
        Box::pin(async { std::process::exit(77) })
    }
}

#[tokio::test]
async fn typed_jobs_restore_models_in_an_independent_worker() {
    use openrust::database::migrations::MigrationEntry;
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(database_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let application = app.app();
    application.scope(async {
        let connection = Db::connection(None).unwrap();
        connection.unprepared("CREATE TABLE typed_job_people (id BIGINT PRIMARY KEY, name VARCHAR(100) NOT NULL)").await.unwrap();
        connection.unprepared("CREATE TABLE typed_job_records (name VARCHAR(100) NOT NULL)").await.unwrap();
        connection.unprepared("INSERT INTO typed_job_people (id,name) VALUES (1,'old'),(2,'missing')").await.unwrap();
        let mut transaction = Db::begin_transaction().await.unwrap();
        transaction.scope_boxed(|_| Box::pin(async {
            let person = Person::find_or_fail(1).await.unwrap();
            RecordPerson {person, fail:false}.dispatch().await.unwrap();
            assert_eq!(Db::table("jobs")?.count().await?, 0);
            Ok(())
        })).await.unwrap();
        transaction.roll_back(None).await.unwrap();
        assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
        let mut transaction = Db::begin_transaction().await.unwrap();
        transaction.scope_boxed(|_| Box::pin(async {
            let person = Person::find_or_fail(1).await.unwrap();
            RecordPerson {person, fail:false}.dispatch().await.unwrap();
            assert_eq!(Db::table("jobs")?.count().await?, 0);
            Ok(())
        })).await.unwrap();
        transaction.commit().await.unwrap();
        let person = Person::find_or_fail(1).await.unwrap();
        RecordPerson {person, fail:true}.dispatch().await.unwrap();
        let missing = Person::find_or_fail(2).await.unwrap();
        RecordPerson {person:missing.clone(), fail:false}.dispatch().await.unwrap();
        RequiredPerson {person:missing}.dispatch().await.unwrap();
        connection.unprepared("UPDATE typed_job_people SET name='fresh' WHERE id=1").await.unwrap();
        connection.unprepared("DELETE FROM typed_job_people WHERE id=2").await.unwrap();
        assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 4);
    }).await;
    for _ in 0..4 {
        run_typed_worker_once(app.root(), None).await;
    }
    let uuid = application
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 2);
            let person = Person::find_or_fail(1).await.unwrap();
            RequiredPerson { person }.dispatch().await.unwrap();
            let encoded = Db::table("jobs")
                .unwrap()
                .value::<String>("payload")
                .await
                .unwrap()
                .unwrap();
            let mut payload: serde_json::Value = serde_json::from_str(&encoded).unwrap();
            assert_eq!(payload["data"]["person"], 1);
            payload["data"]["person"] = json!([-1]);
            Db::connection(None)
                .unwrap()
                .statement("UPDATE jobs SET payload = ?", &[payload.to_string().into()])
                .await
                .unwrap();
            payload["uuid"].as_str().unwrap().to_owned()
        })
        .await;
    run_typed_worker_once(app.root(), Some(3)).await;
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 3);
            let error = Db::table("failed_jobs")
                .unwrap()
                .r#where("uuid", "=", uuid)
                .value::<String>("exception")
                .await
                .unwrap()
                .unwrap();
            assert!(error.contains("person"), "{error}");
            assert_eq!(
                Db::table("failed_jobs")
                    .unwrap()
                    .r#where("exception", "like", "%`Person`%key `2`%")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            let connection = Db::connection(None).unwrap();
            let records = connection
                .select("SELECT name FROM typed_job_records ORDER BY name", &[])
                .await
                .unwrap();
            assert_eq!(records.len(), 2);
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .r#where("name", "=", "fresh")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            assert_eq!(
                Db::table("typed_job_records")
                    .unwrap()
                    .r#where("name", "=", "failed:fresh")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            connection
                .unprepared("DROP TABLE typed_job_records")
                .await
                .unwrap();
            connection
                .unprepared("DROP TABLE typed_job_people")
                .await
                .unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}
