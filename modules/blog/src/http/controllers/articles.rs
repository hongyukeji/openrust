use crate::services::{links, publications};
use openrust::{
    http::{ApiResult, HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode},
    support::{Arr, facades::Lang},
    view::view,
};
use serde_json::json;

pub(super) fn page(request: &Request) -> Result<u64, HttpError> {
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

fn search(request: &Request) -> Result<String, HttpError> {
    // 输入中间件会裁掉首尾 NUL，避免无效查询被当成清空搜索。
    if request.uri().query().is_some_and(|q| q.contains("%00")) {
        return Err(openrust::abort(422).into());
    }
    request
        .query_or("search", "")?
        .as_str()
        .filter(|s| s.chars().count() <= 100 && !s.chars().any(char::is_control))
        .map(|s| s.trim().to_owned())
        .ok_or_else(|| openrust::abort(422).into())
}

pub(super) fn article(request: &Request) -> Result<i64, HttpError> {
    request
        .route("article")
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|v| *v > 0)
        .ok_or(HttpError::NotFound)
}

pub(super) fn fresh(response: Response) -> Response {
    response.with_header("Cache-Control", "no-store")
}

pub(crate) fn list(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let search = search(request)?;
        let (items, meta) = publications::page(page(request)?, &search, None).await?;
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
    Box::pin(list_page(request, None))
}

pub(crate) fn bookmarks(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = super::reactions::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        list_page(request, Some(user)).await
    })
}

async fn list_page(request: &mut Request, bookmarks: Option<i64>) -> Result<Response, HttpError> {
    let search = search(request)?;
    let (items, meta) = publications::page(page(request)?, &search, bookmarks).await?;
    let heading = if bookmarks.is_some() {
        Lang::get("blog::public.bookmarks", &Default::default(), None)?
    } else {
        String::new()
    };
    let suffix = if search.is_empty() {
        String::new()
    } else {
        format!(
            "&{}",
            Arr::query(&json!({"search":search})).map_err(|_| openrust::abort(422))?
        )
    };
    let label = Lang::get("blog::public.search", &Default::default(), None)?;
    let empty = Lang::get("blog::public.empty", &Default::default(), None)?;
    let data = json!({"heading":heading,"items":items,"previous":meta.page-1,"next": if meta.page<meta.total_pages {meta.page+1} else {0},
            "search":search,"suffix":suffix,"label":label,"empty":empty,"noResults":items.is_empty()});
    Ok(fresh(
        Response::view(
            StatusCode::OK,
            view("blog::index", data),
            HeaderMap::new(),
            request,
        )
        .await?,
    ))
}

pub(crate) fn show(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let slug = request.route("article").ok_or(HttpError::NotFound)?;
        let id = match article(request) {
            Ok(id) if slug == id.to_string() => id,
            _ => {
                let id = links::historical(slug).await?;
                return Ok(fresh(
                    Response::empty(StatusCode::MOVED_PERMANENTLY)
                        .with_header("Location", links::permalink(id)?),
                ));
            }
        };
        let mut item = publications::detail(id).await?;
        links::metadata(id, &item).await?;
        let user = super::reactions::reader(request).await?;
        item["discussion"] = super::comments::discussion(request, id, user).await?;
        item["reactions"] = super::reactions::details(id, user).await?;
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
