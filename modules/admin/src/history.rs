use crate::operations::unavailable;
use openrust::{
    console::{Output, events::ScheduleReport},
    database::{DatabaseResult, query::Values},
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{Artisan, Db},
    time::Timestamp,
};
use serde_json::{Value, json};

const TABLE: &str = "admin_schedule_runs";

pub(super) fn routes(router: &mut Router) {
    router
        .get("/dashboard/schedule/{task}/history", history)
        .name("admin.api.schedule.history")
        .can("admin.schedule.view", &[]);
    router
        .post("/dashboard/schedule/{task}/run", run)
        .name("admin.api.schedule.run")
        .can("admin.schedule.view", &[])
        .can("admin.schedule.run", &[])
        .middleware_name("throttle:10,1,admin-schedule-run");
}

pub(super) async fn record(run: &ScheduleReport) -> DatabaseResult<()> {
    let now = Timestamp::now().as_second();
    let reason = match (run.status, run.exit_code) {
        ("failed", Some(code)) => format!("exit:{code}"),
        ("failed", None) => run.reason.unwrap_or("execution_error").into(),
        ("skipped", _) => "policy_or_mutex".into(),
        _ => String::new(),
    };
    let values = Values::new()
        .set("task", run.id.clone())
        .set("status", run.status)
        .set(
            "source",
            if run.manual {
                "manual"
            } else if run.background {
                "background"
            } else {
                "scheduler"
            },
        )
        .set("ended_at", now)
        .set("elapsed_ms", run.elapsed.as_millis() as i64)
        .set("reason", reason);
    Db::table(TABLE)?.insert(vec![values]).await?;
    Db::table(TABLE)?
        .r#where("ended_at", "<", now - 30 * 86400)
        .limit(100)
        .delete()
        .await?;
    Ok(())
}

fn task(request: &Request) -> Result<&str, HttpError> {
    request
        .route("task")
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(HttpError::NotFound)
}

async fn rows(id: &str, limit: u64, before: Option<i64>) -> Result<Vec<Value>, HttpError> {
    let mut query = Db::table(TABLE)?
        .r#where("task", "=", id)
        .order_by_desc("id")
        .limit(limit);
    if let Some(cursor) = before {
        query = query.r#where("id", "<", cursor);
    }
    let mut items = Vec::new();
    for row in query.get_rows().await? {
        items.push(json!({"id":row.try_get::<i64>("id")?,"at":row.try_get::<i64>("ended_at")?,"status":row.try_get::<String>("status")?,"source":row.try_get::<String>("source")?,"elapsed_ms":row.try_get::<i64>("elapsed_ms")?,"reason":row.try_get::<String>("reason")?}));
    }
    Ok(items)
}

pub(super) async fn latest(data: &mut Value) -> Result<(), HttpError> {
    if let Some(tasks) = data["tasks"].as_array_mut() {
        for task in tasks {
            if let Some(id) = task["id"].as_str() {
                task["last"] = rows(id, 1, None).await?.pop().unwrap_or_default();
            }
        }
    }
    Ok(())
}

fn history(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let before = request
            .query(Some("before"))?
            .map(|s| {
                s.as_str()
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| openrust::abort(422))
            })
            .transpose()?;
        let items = rows(task(request)?, 50, before).await?;
        Response::json(StatusCode::OK, ApiResult::success(items))
    })
}

fn run(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if request
            .json_field(None)
            .await?
            .is_some_and(|body| body != json!({}))
        {
            return Err(openrust::abort(422).into());
        }
        let id = task(request)?;
        let code = Artisan::call_exact(
            "schedule:run",
            &[format!("--manual-id={id}").into()],
            &mut Output::default(),
        )
        .await
        .map_err(unavailable)?;
        #[cfg(feature = "activitylog")]
        if code != 2 {
            let result = (
                id.to_owned(),
                match code {
                    0 => "succeeded",
                    3 => "skipped",
                    _ => "failed",
                },
            );
            request
                .parts_mut()
                .extensions
                .insert(openrust_admin::panel::OperationResults(vec![result]));
        }
        match code {
            0 => Ok(Response::no_content()),
            2 => Err(HttpError::NotFound),
            3 => Err(openrust::abort(409).into()),
            _ => Err(openrust::abort(500).into()),
        }
    })
}
