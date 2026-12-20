use openrust::http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode};

pub(crate) fn show(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = request
            .route("entry")
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|n| *n > 0)
            .ok_or(HttpError::NotFound)?;
        let item = crate::services::publication::detail(id).await?;
        Ok(Response::json(StatusCode::OK, ApiResult::success(item))?
            .with_header("Cache-Control", "no-store"))
    })
}
