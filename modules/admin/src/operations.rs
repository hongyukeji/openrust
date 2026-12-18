use crate::heartbeat;
use openrust::{
    console::Output,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::Artisan,
};
use serde_json::{Value, json};

pub(super) fn routes(router: &mut Router) {
    router
        .get("/dashboard/queue", queue)
        .name("admin.api.queue.show")
        .can("admin.queue.view", &[]);
    router
        .get("/dashboard/schedule", schedule)
        .name("admin.api.schedule.show")
        .can("admin.schedule.view", &[]);
    router
        .post("/dashboard/queue/pause", pause_queue)
        .name("admin.api.queue.pause")
        .can("admin.queue.view", &[])
        .can("admin.queue.control", &[]);
    router
        .post("/dashboard/queue/resume", resume_queue)
        .name("admin.api.queue.resume")
        .can("admin.queue.view", &[])
        .can("admin.queue.control", &[]);
    router
        .post("/dashboard/schedule/pause", pause_schedule)
        .name("admin.api.schedule.pause")
        .can("admin.schedule.view", &[])
        .can("admin.schedule.control", &[]);
    router
        .post("/dashboard/schedule/resume", resume_schedule)
        .name("admin.api.schedule.resume")
        .can("admin.schedule.view", &[])
        .can("admin.schedule.control", &[]);
}

fn unavailable(_: impl std::fmt::Display) -> HttpError {
    openrust::abort(503).into()
}

fn queue(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { default_queue(None).await })
}
fn pause_queue(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { default_queue(Some(true)).await })
}
fn resume_queue(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { default_queue(Some(false)).await })
}

// 仅允许操作当前应用默认连接的默认队列，不信任客户端传入的连接名。
async fn default_queue(change: Option<bool>) -> Result<Response, HttpError> {
    let manager = openrust::queue::manager().map_err(unavailable)?;
    let name = manager.default_connection();
    let direct = manager
        .connection_is_direct_worker_queue(&name)
        .map_err(unavailable)?;
    let connection = manager.connection(Some(&name)).map_err(unavailable)?;
    let queue = connection.default_queue();
    if let Some(pause) = change {
        if !direct {
            return Err(openrust::abort(409).into());
        }
        if pause {
            manager.pause(&name, queue).await
        } else {
            manager.resume(&name, queue).await
        }
        .map_err(unavailable)?;
        let (_, local) = manager
            .pause_flags(&name, queue)
            .await
            .map_err(unavailable)?;
        if local != pause {
            return Err(openrust::abort(409).into());
        }
        return Ok(Response::no_content());
    }
    let mut data = json!({"connection":name,"queue":queue,"controllable":direct});
    if direct {
        let (global, local) = manager
            .pause_flags(&name, queue)
            .await
            .map_err(unavailable)?;
        data["paused"] = json!(global || local);
        data["global_paused"] = json!(global);
        data["queue_paused"] = json!(local);
        data["heartbeat"] = heartbeat::read(&heartbeat::worker(&name, queue), 60).await;
        if let Some(sizes) = manager.sizes(&name, queue).await.map_err(unavailable)? {
            data["sizes"] = json!({"pending":sizes.pending,"delayed":sizes.delayed,"reserved":sizes.reserved,"approximate":sizes.approximate});
            data["sizes"]["oldest_pending_seconds"] = json!(sizes.oldest_pending.map(|at| {
                openrust::time::Timestamp::now()
                    .as_second()
                    .saturating_sub(at.as_second())
                    .max(0)
            }));
        }
    }
    Response::json(StatusCode::OK, ApiResult::success(data))
}

fn schedule(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let mut output = Output::default();
        if Artisan::call_exact(
            "schedule:list",
            &["--status-json".into(), "--next".into()],
            &mut output,
        )
        .await
        .map_err(unavailable)?
            != 0
        {
            return Err(openrust::abort(503).into());
        }
        let mut data: Value = serde_json::from_str(&output.stdout).map_err(unavailable)?;
        data["heartbeat"] = heartbeat::read(heartbeat::SCHEDULE, 150).await;
        Response::json(StatusCode::OK, ApiResult::success(data))
    })
}
fn pause_schedule(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(control_schedule("schedule:pause"))
}
fn resume_schedule(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(control_schedule("schedule:resume"))
}
async fn control_schedule(command: &'static str) -> Result<Response, HttpError> {
    if Artisan::call_exact(command, &[], &mut Output::default())
        .await
        .map_err(unavailable)?
        != 0
    {
        return Err(openrust::abort(409).into());
    }
    Ok(Response::no_content())
}
