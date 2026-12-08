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

#[derive(Default)]
struct Recorded(Mutex<Vec<(JobId, String, String, u32, String)>>);

#[derive(Default)]
struct MiddlewareEvents(Mutex<Vec<String>>);

struct Trace(&'static str);

impl queue::Middleware for Trace {
    async fn handle(self, _: &Attempt, next: queue::Next) -> openrust::Result<()> {
        let events: Inject<MiddlewareEvents> = queue::__resolve_dependency().await?;
        events.0.lock().unwrap().push(format!("{}:before", self.0));
        let result = next.run().await;
        events.0.lock().unwrap().push(format!("{}:after", self.0));
        result
    }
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
            Trace("outer"),
            queue::MiddlewareGroup::new()
                .with(Trace("inner"))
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
            .with_routing(Routing::default().web(|| {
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
    let id: JobId = app.get("/typed-job").await.unwrap().json().unwrap();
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

#[derive(queue::Queueable)]
struct RecordPerson {
    person: Person,
    fail: bool,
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
    Ok([
        ("app".into(), json!({"locale":"en"})),
        ("database".into(), json!({"default":"test","connections":{"test":connection}})),
        ("queue".into(), json!({"default":"database","connections":{"database":{"driver":"database","retry_after":30}},"failed":{"driver":"database-uuids","database":"test","table":"failed_jobs"}})),
        ("cache".into(), json!({"default":"file","stores":{"file":{"driver":"file","path":"control-cache"}}})),
    ].into())
}

mod queue_migration {
    openrust::queue::tables!();
}

#[tokio::test]
#[ignore = "由独立类型化 Worker 消费者启动"]
async fn typed_worker_fixture() {
    let root = std::path::PathBuf::from(std::env::var_os("TYPED_WORKER_ROOT").unwrap());
    let app = openrust::Application::configure(root)
        .with_config(database_config)
        .create()
        .unwrap();
    let args = [
        "queue:work",
        "database",
        "--queue=people",
        "--once",
        "--sleep=0",
        "--force",
    ]
    .map(std::ffi::OsString::from);
    assert_eq!(app.handle_command(&args).await.unwrap(), 0);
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
        transaction.scope(|_| Box::pin(async {
            let person = Person::find_or_fail(1).await.unwrap();
            RecordPerson {person, fail:false}.dispatch().await.unwrap();
            assert_eq!(Db::table("jobs")?.count().await?, 0);
            Ok(())
        })).await.unwrap();
        transaction.roll_back(None).await.unwrap();
        assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
        let mut transaction = Db::begin_transaction().await.unwrap();
        transaction.scope(|_| Box::pin(async {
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
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 2);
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
