use crate::operations::unavailable;
use openrust::{
    console::{Output, events::ScheduleReport},
    database::{DatabaseResult, Row, query::Values},
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{Artisan, Db},
    time::Timestamp,
};
use serde_json::{Value, json};

const TABLE: &str = "admin_schedule_runs";
const RETENTION_SECONDS: i64 = 30 * 86400;

pub(crate) fn routes(router: &mut Router) {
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

pub(crate) async fn record(run: &ScheduleReport) -> DatabaseResult<()> {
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
        .r#where("ended_at", "<", now - RETENTION_SECONDS)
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
        .r#where(
            "ended_at",
            ">=",
            Timestamp::now().as_second() - RETENTION_SECONDS,
        )
        .order_by_desc("id")
        .limit(limit);
    if let Some(cursor) = before {
        query = query.r#where("id", "<", cursor);
    }
    query.get_rows().await?.iter().map(run_summary).collect()
}

fn run_summary(row: &Row) -> Result<Value, HttpError> {
    Ok(
        json!({"id":row.try_get::<i64>("id")?,"at":row.try_get::<i64>("ended_at")?,"status":row.try_get::<String>("status")?,"source":row.try_get::<String>("source")?,"elapsed_ms":row.try_get::<i64>("elapsed_ms")?,"reason":row.try_get::<String>("reason")?}),
    )
}

// 与历史页共用自增编号顺序。同一秒内的多次执行也只取最后一条。
pub(crate) async fn latest(data: &mut Value) -> Result<(), HttpError> {
    let Some(tasks) = data["tasks"].as_array_mut() else {
        return Ok(());
    };
    let mut latest = std::collections::HashMap::new();
    let cutoff = Timestamp::now().as_second() - RETENTION_SECONDS;
    for chunk in tasks.chunks(200) {
        let ids: Vec<openrust::database::Value> = chunk
            .iter()
            .filter_map(|t| t["id"].as_str().map(Into::into))
            .collect();
        if ids.is_empty() {
            continue;
        }
        let mut recent = Db::table(TABLE)?
            .select_raw("MAX(id)", vec![])
            .where_in("task", ids)
            .r#where("ended_at", ">=", cutoff)
            .group_by(["task"]);
        for row in Db::table(TABLE)?
            .where_in_sub("id", &mut recent)?
            .get_rows()
            .await?
        {
            latest.insert(row.try_get::<String>("task")?, run_summary(&row)?);
        }
    }
    for task in tasks {
        if let Some(id) = task["id"].as_str() {
            task["last"] = latest.get(id).cloned().unwrap_or_default();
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
                    .and_then(|s| s.parse::<i64>().ok().filter(|cursor| *cursor > 0))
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
                .insert(crate::panel::OperationResults(vec![result]));
        }
        match code {
            0 => Ok(Response::no_content()),
            2 => Err(HttpError::NotFound),
            3 => Err(openrust::abort(409).into()),
            _ => Err(openrust::abort(500).into()),
        }
    })
}
