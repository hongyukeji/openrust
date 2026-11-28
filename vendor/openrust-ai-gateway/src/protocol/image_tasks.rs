use super::{
    Facade as _, Gateway, HttpFuture, HttpResult, Protocol, Request, Response, StatusCode, Str,
    authorize,
};

const PROTOCOL: Protocol = Protocol::OpenAi;

pub(super) fn get(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(async move {
        let gateway = Gateway::get_facade_root()?;
        let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
            Ok(key) => key,
            Err(error) => return error,
        };
        let not_found = || {
            PROTOCOL.error(
                StatusCode::NOT_FOUND,
                "image_task_not_found",
                "未找到图片任务",
            )
        };
        let Some(store) = &gateway.usage_store else {
            return not_found();
        };
        let Some(id) = request
            .route("id")
            .filter(|id| id.strip_prefix("imgtask_").is_some_and(Str::is_ulid))
        else {
            return not_found();
        };
        let owner = key.usage_owner().invocation_scope("image-tasks");
        match store.image_task(id, &owner).await {
            Ok(Some(task)) => Response::json(StatusCode::OK, task).map(|response| {
                response.header(
                    http::header::CACHE_CONTROL,
                    "no-store".parse().expect("固定缓存指令"),
                )
            }),
            Ok(None) => not_found(),
            Err(_) => PROTOCOL.error(
                StatusCode::SERVICE_UNAVAILABLE,
                "usage_unavailable",
                "图片任务暂不可读取",
            ),
        }
    })
}
