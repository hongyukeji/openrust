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

pub(crate) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        // 空查询包按框架参数规则返回空数组。仅空包表示不筛选。
        let filters = match request.query(None)? {
            Some(serde_json::Value::Array(items)) if items.is_empty() => serde_json::json!({}),
            Some(value) => value,
            None => serde_json::json!({}),
        };
        let (items, meta) = crate::services::publication::feed(&filters).await?;
        Ok(
            Response::json(StatusCode::OK, ApiResult::success(items).with_meta(meta))?
                .with_header("Cache-Control", "no-store"),
        )
    })
}
