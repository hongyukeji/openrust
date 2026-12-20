use openrust::{
    http::{HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RedirectOptions, RouteParameter},
    support::facades::{Redirect, Url},
    view::view,
};

fn kind(request: &Request) -> Result<&'static str, HttpError> {
    match request.route("kind") {
        Some("follow") => Ok("follow"),
        Some("bookmark") => Ok("bookmark"),
        _ => Err(HttpError::NotFound),
    }
}
pub(crate) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = super::reports::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        let data = crate::services::marks::page(
            user,
            kind(request)?,
            super::topics::cursor(request, "before")?,
        )
        .await?;
        Ok(Response::view(
            StatusCode::OK,
            view("forum::marks", data),
            HeaderMap::new(),
            request,
        )
        .await?
        .with_header("Cache-Control", "private, no-store"))
    })
}
pub(crate) fn store(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = super::reports::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        let topic = super::replies::topic(request)?;
        let kind = kind(request)?;
        let enabled = match request
            .post("enabled")
            .await?
            .as_ref()
            .and_then(|v| v.as_str())
        {
            Some("1") => true,
            Some("0") => false,
            _ => return Err(openrust::abort(422).into()),
        };
        crate::services::marks::change(topic, user, kind, enabled).await?;
        Ok(Redirect::to(
            &Url::route(
                "forum.topic",
                &[RouteParameter::named("topic", topic)],
                false,
            )?,
            RedirectOptions {
                status: StatusCode::SEE_OTHER,
                ..Default::default()
            },
        )?
        .into())
    })
}
