use crate::operations::unavailable;
use openrust::{
    bus::Bus,
    cache::Cache,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    queue::{self, failed::FailedJobProviderInterface},
    routing::Router,
    support::facades::App,
};
use serde_json::json;
use std::{
    collections::BTreeSet,
    sync::{Arc, LazyLock},
    time::Duration,
};

pub(crate) fn routes(router: &mut Router) {
    router
        .get("/dashboard/failures", failures)
        .name("admin.api.failures.index")
        .can("admin.failures.view", &[]);
    router
        .post("/dashboard/failures/retry", retry)
        .name("admin.api.failures.retry")
        .can("admin.failures.view", &[])
        .can("admin.failures.retry", &[])
        .middleware_name("throttle:20,1,admin-failures-retry");
    router
        .post("/dashboard/failures/delete", remove)
        .name("admin.api.failures.delete")
        .can("admin.failures.view", &[])
        .can("admin.failures.delete", &[])
        .middleware_name("throttle:10,1,admin-failures-delete");
    router
        .get("/dashboard/batches", batches)
        .name("admin.api.batches.index")
        .can("admin.batches.view", &[]);
    router
        .post("/dashboard/batches/{batch}/cancel", cancel)
        .name("admin.api.batches.cancel")
        .can("admin.batches.view", &[])
        .can("admin.batches.cancel", &[]);
    router
        .post("/dashboard/batches/{batch}/retry", retry_batch)
        .name("admin.api.batches.retry")
        .can("admin.batches.view", &[])
        .can("admin.batches.retry", &[])
        .middleware_name("throttle:10,1,admin-batches-retry");
}

async fn provider() -> Result<Arc<dyn FailedJobProviderInterface>, HttpError> {
    Ok(App::get::<dyn FailedJobProviderInterface>("queue.failer").await?)
}

fn valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
}

// 异常可能含请求头、连接串或业务参数，不返回载荷与原始堆栈。
pub(crate) fn summary(message: &str) -> String {
    static PRIVATE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)password|passwd|secret|credential|bearer|token|cookie|authorization|api[_-]?key|://|select\s|insert\s|update\s|\S+@\S+|[a-z0-9_=-]{32,}").unwrap()
    });
    let first = message.lines().next().unwrap_or_default();
    if PRIVATE.is_match(first) {
        return "[redacted]".into();
    }
    first.chars().take(300).collect()
}

fn filter_text(request: &Request, key: &str) -> Result<Option<String>, HttpError> {
    request
        .query(Some(key))?
        .map(|v| {
            v.as_str()
                .filter(|s| {
                    !s.trim().is_empty() && s.len() <= 255 && !s.chars().any(char::is_control)
                })
                .map(str::to_owned)
                .ok_or_else(|| openrust::abort(422).into())
        })
        .transpose()
}

fn failures(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let offset = request
            .query(Some("page"))?
            .map(|s| {
                s.as_str()
                    .and_then(|p| p.parse::<u64>().ok())
                    .filter(|p| (1..=100000).contains(p))
                    .ok_or_else(|| openrust::abort(422))
            })
            .transpose()?
            .unwrap_or(1)
            * 50
            - 50;
        let bound = |key| -> Result<Option<jiff::Timestamp>, HttpError> {
            super::time_bound(request, key)?
                .map(|n| {
                    jiff::Timestamp::from_millisecond(n).map_err(|_| openrust::abort(422).into())
                })
                .transpose()
        };
        let filter = queue::failed::FailedJobFilter {
            connection: filter_text(request, "connection")?,
            queue: filter_text(request, "queue")?,
            job: filter_text(request, "job")?,
            from: bound("failed_from")?,
            until: bound("failed_before")?,
        };
        if matches!((filter.from, filter.until),(Some(a),Some(b)) if a>=b) {
            return Err(openrust::abort(422).into());
        }
        let jobs = provider()
            .await?
            .filtered_page(filter, offset, 51)
            .await
            .map_err(unavailable)?;
        let keys: Vec<_> = jobs
            .iter()
            .take(50)
            .map(|j| format!("admin:attempts:{}", j.payload.uuid()))
            .collect();
        let attempts = Cache::many(&keys.iter().map(String::as_str).collect::<Vec<_>>())
            .await
            .unwrap_or_default();
        let items:Vec<_>=jobs.iter().take(50).enumerate().map(|(i,j)|{
            let count=match attempts.get(i){Some(Some(openrust::cache::Value::Json(n)))=>n.as_u64(),_=>None};
            json!({"id":j.id,"job":j.payload.name(),"queue":j.queue,"connection":j.connection,"failed_at":j.failed_at,"exception":summary(&j.exception),"batch":j.payload.batch_id(),"attempts":count,"max_tries":j.payload.options().max_tries})
        }).collect();
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"items":items,"more":jobs.len()>50})),
        )
    })
}

fn batches(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let cursor = request.query(Some("before"))?;
        let before = cursor
            .as_ref()
            .map(|v| {
                v.as_str()
                    .filter(|s| valid(s))
                    .ok_or_else(|| openrust::abort(422))
            })
            .transpose()?;
        let manager = queue::QueueFacade::manager().map_err(unavailable)?;
        let repository = manager.batch_repository().map_err(unavailable)?;
        let batches = match (
            filter_text(request, "connection")?,
            filter_text(request, "queue")?,
        ) {
            (None, None) => repository.get(51, before).await,
            (Some(connection), Some(queue)) => {
                if !manager.connection_names().contains(&connection) {
                    return Err(HttpError::NotFound);
                }
                let configured = manager.connection(Some(&connection)).map_err(unavailable)?;
                repository
                    .get_for_queue(
                        51,
                        before,
                        &connection,
                        &queue,
                        manager.default_connection(),
                        configured.default_queue(),
                    )
                    .await
            }
            _ => return Err(openrust::abort(422).into()),
        }
        .map_err(unavailable)?;
        let page = &batches[..batches.len().min(50)];
        let counts = repository
            .succeeded_job_counts(page)
            .await
            .map_err(unavailable)?;
        let mut items = Vec::with_capacity(page.len());
        for b in page {
            let succeeded = counts.get(&b.id);
            items.push(json!({"id":b.id,"name":b.name,"total":b.total_jobs,"pending":b.pending_jobs,"processed":b.processed_jobs(),"succeeded":succeeded,"progress":b.progress(),"failed":b.failed_jobs,"retryable":b.failed_job_ids.len(),"cancelled_at":b.cancelled_at.map(|v|v.as_second()),"finished_at":b.finished_at.map(|v|v.as_second()),"created_at":b.created_at.as_second()}));
        }
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"items":items,"more":batches.len()>50})),
        )
    })
}

fn retry(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(selected(request, false))
}
fn remove(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(selected(request, true))
}
async fn selected(request: &mut Request, delete: bool) -> Result<Response, HttpError> {
    let body = request.json_field(None).await?.unwrap_or_default();
    let ids = body["ids"]
        .as_array()
        .filter(|a| (1..=50).contains(&a.len()))
        .ok_or_else(|| openrust::abort(422))?;
    let mut unique = BTreeSet::new();
    for item in ids {
        if !item
            .as_str()
            .is_some_and(|id| valid(id) && unique.insert(id.to_owned()))
        {
            return Err(openrust::abort(422).into());
        }
    }
    operate(request, unique, delete, None).await
}

async fn operate(
    _request: &mut Request,
    ids: BTreeSet<String>,
    delete: bool,
    batch: Option<&str>,
) -> Result<Response, HttpError> {
    let storage = provider().await?;
    let manager = queue::QueueFacade::manager().map_err(unavailable)?;
    let mut items = Vec::new();
    for id in ids {
        let mut lock = Cache::lock(
            &format!("admin:failed:{id}"),
            Some(Duration::from_secs(300)),
        )
        .map_err(unavailable)?;
        if !lock.get().await.map_err(unavailable)? {
            items.push((id, "busy"));
            continue;
        }
        let result: queue::QueueResult<_> = async {
            if delete {
                let Some(job) = storage.find(&id).await? else {
                    return Ok("missing");
                };
                return Ok(if storage.forget_retry(&job).await? {
                    "deleted"
                } else {
                    "missing"
                });
            }
            let mut queued = false;
            let mut unsupported = false;
            manager
                .retry_selection(
                    storage.as_ref(),
                    &id,
                    batch,
                    |job| {
                        let direct = manager.connection_is_direct_worker_queue(&job.connection)?;
                        unsupported |= !direct;
                        Ok(direct)
                    },
                    |_| queued = true,
                )
                .await?;
            Ok(if queued {
                "queued"
            } else if unsupported {
                "unsupported"
            } else {
                "missing"
            })
        }
        .await;
        let _ = lock.release().await;
        items.push((id, result.unwrap_or("error")));
    }
    #[cfg(feature = "activitylog")]
    _request
        .parts_mut()
        .extensions
        .insert(crate::panel::OperationResults(items.clone()));
    let items: Vec<_> = items
        .into_iter()
        .map(|(id, status)| json!({"id":id,"status":status}))
        .collect();
    Response::json(StatusCode::OK, ApiResult::success(json!({"items":items})))
}

fn batch_id(request: &Request) -> Result<&str, HttpError> {
    request
        .route("batch")
        .filter(|s| valid(s))
        .ok_or(HttpError::NotFound)
}
fn cancel(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = batch_id(request)?;
        let b = queue::QueueFacade::manager()
            .and_then(|m| m.batch_repository())
            .map_err(unavailable)?
            .find(id)
            .await
            .map_err(unavailable)?
            .ok_or(HttpError::NotFound)?;
        if b.finished() || b.cancelled() {
            return Err(openrust::abort(409).into());
        }
        Bus::cancel_batch(id)
            .await
            .map_err(unavailable)?
            .ok_or(HttpError::NotFound)?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::OperationResults(vec![(b.id, "cancelled")]));
        Ok(Response::no_content())
    })
}
fn retry_batch(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = batch_id(request)?;
        let b = queue::QueueFacade::manager()
            .and_then(|m| m.batch_repository())
            .map_err(unavailable)?
            .find(id)
            .await
            .map_err(unavailable)?
            .ok_or(HttpError::NotFound)?;
        if b.failed_job_ids.is_empty() {
            return Err(openrust::abort(409).into());
        }
        operate(
            request,
            b.failed_job_ids.into_iter().collect(),
            false,
            Some(&b.id),
        )
        .await
    })
}
