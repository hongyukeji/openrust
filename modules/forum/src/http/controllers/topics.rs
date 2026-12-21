use crate::services::directory;
use openrust::{
    http::{HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RedirectOptions, RouteParameter},
    support::facades::{Redirect, Url},
    view::view,
};

pub(super) fn cursor(request: &Request, key: &str) -> Result<i64, HttpError> {
    match request.query(Some(key))? {
        None => Ok(0),
        Some(v) => v
            .as_str()
            .and_then(|s| s.parse().ok())
            .filter(|n| *n >= 0)
            .ok_or_else(|| openrust::abort(422).into()),
    }
}

fn filter(request: &Request) -> Result<crate::repositories::directory::Filter, HttpError> {
    let invalid = || openrust::abort(422);
    let flag = |name: &str| -> Result<bool, HttpError> {
        match request.query(Some(name))? {
            None => Ok(false),
            Some(value) if value == "1" => Ok(true),
            Some(value) if value == "0" => Ok(false),
            _ => Err(invalid().into()),
        }
    };
    let search = request.query_or("search", "")?;
    let search = search
        .as_str()
        .filter(|s| s.chars().count() <= 100 && !s.chars().any(char::is_control))
        .ok_or_else(invalid)?;
    if request.uri().query().is_some_and(|q| q.contains("%00")) {
        return Err(invalid().into());
    }
    Ok(crate::repositories::directory::Filter {
        before: cursor(request, "before")?,
        pinned: flag("pinned")?,
        featured: flag("featured")?,
        search: search.trim().to_owned(),
    })
}

pub(crate) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let member = super::reports::reader(request).await?;
        let board = match request.route("board") {
            Some(v) => v
                .parse::<i64>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or(HttpError::NotFound)?,
            None => 0,
        };
        let page = if request.query(Some("page"))?.is_some() {
            u32::try_from(cursor(request, "page")?)
                .ok()
                .filter(|v| *v > 0)
                .ok_or_else(|| openrust::abort(422))?
        } else {
            1
        };
        let data = directory::browse(board, member, page, filter(request)?).await?;
        Ok(Response::view(
            StatusCode::OK,
            view("forum::index", data),
            HeaderMap::new(),
            request,
        )
        .await?
        .with_header("Cache-Control", "no-store"))
    })
}

pub(crate) fn show(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let reader = super::reports::reader(request).await?;
        let id = super::replies::topic(request)?;
        if let Some((target, floor)) = crate::services::merge::redirect(id, reader).await? {
            let url = Url::route(
                "forum.topic",
                &[RouteParameter::named("topic", target)],
                false,
            )?;
            let response: Response = Redirect::to(
                &format!("{url}?after={}#floor-{floor}", floor - 1),
                RedirectOptions {
                    status: StatusCode::FOUND,
                    ..Default::default()
                },
            )?
            .into();
            return Ok(response.with_header("Cache-Control", "no-store"));
        }
        let mut data = directory::thread(id, reader, cursor(request, "after")?).await?;
        if let Some(user) = reader {
            data["viewer"] = user.into();
            data["chat"] = match Url::route("chat", &[], false) {
                Ok(url) => url.into(),
                Err(openrust::routing::UrlError::MissingRoute) => false.into(),
                Err(error) => return Err(error.into()),
            };
        }
        data["submitted"] = (reader.is_some()
            && request.query(Some("submitted"))?.is_some_and(|v| v == "1"))
        .into();
        data["reported"] =
            (reader.is_some() && request.query(Some("reported"))?.is_some_and(|v| v == "1")).into();
        Ok(Response::view(
            StatusCode::OK,
            view("forum::topic", data),
            HeaderMap::new(),
            request,
        )
        .await?
        .with_header("Cache-Control", "no-store"))
    })
}

pub(crate) fn download(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let member = super::reports::reader(request).await?;
        let param = |name: &str, min: i64| {
            request
                .route(name)
                .and_then(|v| v.parse::<i64>().ok())
                .filter(|v| *v >= min)
                .ok_or(HttpError::NotFound)
        };
        crate::services::attachments::download(
            super::replies::topic(request)?,
            member,
            param("floor", 0)?,
            param("media", 1)?,
        )
        .await
    })
}
