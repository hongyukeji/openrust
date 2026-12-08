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

impl Job for Notice {
    const NAME: &'static str = "test.typed.notice";
    fn options() -> JobOptions {
        JobOptions::new().queue("notices").tries(3)
    }

    async fn handle(self, attempt: &Attempt) -> openrust::Result<()> {
        let recorded: Inject<Recorded> = openrust::workflow::__resolve_dependency().await?;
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

queue::__inventory::submit! { queue::__Registration::new::<Notice>() }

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
    assert_eq!(
        *recorded.0.lock().unwrap(),
        vec![(id, "sync".into(), "notices".into(), 1, "hello".into())]
    );
}
