use crate::services::inbox;
use openrust::{
    http::{HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RedirectOptions, RouteParameter},
    support::{
        Str,
        facades::{Redirect, Url},
    },
    view::view,
};

fn notice(request: &Request) -> Result<&str, HttpError> {
    request
        .route("notification")
        .filter(|s| Str::is_uuid(s, None))
        .ok_or(HttpError::NotFound)
}
pub(crate) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = super::reports::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        let page = if request.query(Some("page"))?.is_none() {
            1
        } else {
            u32::try_from(super::topics::cursor(request, "page")?)
                .ok()
                .filter(|p| *p > 0)
                .ok_or_else(|| openrust::abort(422))?
        };
        let unread = match request.query(Some("unread"))? {
            None => false,
            Some(value) if value == "1" => true,
            Some(value) if value == "0" => false,
            _ => return Err(openrust::abort(422).into()),
        };
        let data = inbox::page(user, page, unread).await?;
        Ok(Response::view(
            StatusCode::OK,
            view("forum::inbox", data),
            HeaderMap::new(),
            request,
        )
        .await?
        .with_header("Cache-Control", "private, no-store"))
    })
}
pub(crate) fn open(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = super::reports::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        let (topic, floor) = inbox::destination(user, notice(request)?).await?;
        let mut url = Url::route(
            "forum.topic",
            &[RouteParameter::named("topic", topic)],
            false,
        )?;
        if floor > 0 {
            url.push_str(&format!("?after={}#floor-{floor}", floor - 1));
        }
        let response: Response = Redirect::to(
            &url,
            RedirectOptions {
                status: StatusCode::FOUND,
                ..Default::default()
            },
        )?
        .into();
        Ok(response.with_header("Cache-Control", "private, no-store"))
    })
}
pub(crate) fn mark(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = super::reports::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        inbox::mark(user, notice(request)?).await?;
        Ok(Redirect::to(
            &Url::route("forum.inbox", &[], false)?,
            RedirectOptions {
                status: StatusCode::SEE_OTHER,
                ..Default::default()
            },
        )?
        .into())
    })
}
