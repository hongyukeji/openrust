use crate::heartbeat;
use openrust::{
    console::Output,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::Artisan,
};
use serde_json::{Value, json};

pub(crate) fn routes(router: &mut Router) {
    crate::jobs::routes(router);
    crate::history::routes(router);
    router
        .post("/dashboard/queue/restart", restart)
        .name("admin.api.workers.restart")
        .can("admin.queue.view", &[])
        .can("admin.workers.restart", &[])
        .middleware_name("throttle:2,1,admin-workers-restart");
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

pub(crate) fn unavailable(_: impl std::fmt::Display) -> HttpError {
    openrust::abort(503).into()
}

fn restart(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        openrust::queue::QueueFacade::manager()
            .map_err(unavailable)?
            .restart_workers()
            .await
            .map_err(unavailable)?;
        Ok(Response::no_content())
    })
}
fn queue(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(selected_queue(request, None))
}
fn pause_queue(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(selected_queue(request, Some(true)))
}
fn resume_queue(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(selected_queue(request, Some(false)))
}

// 只从宿主登记的队列中选择，不能通过客户端参数创建新连接或访问任意队列。
async fn selected_queue(
    request: &mut Request,
    change: Option<bool>,
) -> Result<Response, HttpError> {
    let manager = openrust::queue::QueueFacade::manager().map_err(unavailable)?;
    let default = manager.default_connection();
    let mut targets = vec![(
        default.to_owned(),
        manager
            .connection(Some(default))
            .map_err(unavailable)?
            .default_queue()
            .to_owned(),
    )];
    if let Some(extra) = openrust::support::facades::Config::get("admin.queues")? {
        for pair in serde_json::from_value::<Vec<(String, String)>>(extra).map_err(unavailable)? {
            if !targets.contains(&pair) {
                targets.push(pair);
            }
        }
    }
    let mut workers = heartbeat::workers().await;
    let configured = manager.connection_names();
    for worker in workers
        .iter()
        .flatten()
        .filter(|w| configured.contains(&w.connection))
    {
        for queue in &worker.queues {
            let pair = (worker.connection.clone(), queue.clone());
            if !targets.contains(&pair) {
                targets.push(pair);
            }
        }
    }
    let args = request.query(None)?.unwrap_or_default();
    let (name, queue) = if args.get("connection").is_none() && args.get("queue").is_none() {
        targets[0].clone()
    } else {
        targets
            .iter()
            .find(|(c, q)| {
                args["connection"].as_str() == Some(c) && args["queue"].as_str() == Some(q)
            })
            .cloned()
            .ok_or(HttpError::NotFound)?
    };
    let queue = queue.as_str();
    let minutes = match args.get("minutes").map(Value::as_str) {
        None | Some(Some("15")) => 15,
        Some(Some("60")) => 60,
        _ => return Err(openrust::abort(422).into()),
    };
    let direct = manager
        .connection_is_direct_worker_queue(&name)
        .map_err(unavailable)?;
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
    let mut data = json!({"connection":name,"queue":queue,"controllable":direct,"targets":targets});
    if direct {
        let (global, local) = manager
            .pause_flags(&name, queue)
            .await
            .map_err(unavailable)?;
        data["paused"] = json!(global || local);
        data["global_paused"] = json!(global);
        data["queue_paused"] = json!(local);
        data["heartbeat"] = heartbeat::read(&heartbeat::worker(&name, queue), 60).await;
        if let Some(rows) = workers.as_mut() {
            rows.retain(|r| r.connection == name && r.queues.iter().any(|q| q == queue));
        }
        data["workers"] = json!(workers);
        data["trend"] = heartbeat::trend(&name, queue, minutes).await;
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
        crate::history::latest(&mut data).await?;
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
