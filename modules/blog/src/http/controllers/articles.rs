use crate::services::publications;
use openrust::{
    http::{ApiResult, HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode},
    view::view,
};
use serde_json::json;

fn page(request: &Request) -> Result<u64, HttpError> {
    match request.query(Some("page"))? {
        None => Ok(1),
        Some(v) => v
            .as_str()
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|v| *v > 0)
            .map(u64::from)
            .ok_or_else(|| openrust::abort(422).into()),
    }
}

fn article(request: &Request) -> Result<i64, HttpError> {
    request
        .route("article")
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|v| *v > 0)
        .ok_or(HttpError::NotFound)
}

fn fresh(response: Response) -> Response {
    response.with_header("Cache-Control", "no-store")
}

pub(crate) fn list(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let (items, meta) = publications::page(page(request)?).await?;
        Ok(fresh(Response::json(
            StatusCode::OK,
            ApiResult::success(items).with_meta(meta),
        )?))
    })
}

pub(crate) fn read(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let item = publications::detail(article(request)?).await?;
        Ok(fresh(Response::json(
            StatusCode::OK,
            ApiResult::success(item),
        )?))
    })
}

pub(crate) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let (items, meta) = publications::page(page(request)?).await?;
        let data = json!({"items":items,"previous":meta.page-1,"next": if meta.page<meta.total_pages {meta.page+1} else {0}});
        Ok(fresh(
            Response::view(
                StatusCode::OK,
                view("blog::index", data),
                HeaderMap::new(),
                request,
            )
            .await?,
        ))
    })
}

pub(crate) fn show(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let item = publications::detail(article(request)?).await?;
        Ok(fresh(
            Response::view(
                StatusCode::OK,
                view("blog::show", item),
                HeaderMap::new(),
                request,
            )
            .await?,
        ))
    })
}
