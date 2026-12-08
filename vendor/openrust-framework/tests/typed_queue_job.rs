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
