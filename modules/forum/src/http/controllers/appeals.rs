use openrust::{
    http::{HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::RedirectOptions,
    support::facades::{Redirect, Url},
    view::view,
};

pub(crate) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = super::reports::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        let before = match request.query(Some("before"))? {
            None => None,
            Some(v) => Some(
                v.as_str()
                    .and_then(|s| s.parse::<i64>().ok())
                    .filter(|n| *n > 0)
                    .ok_or_else(|| openrust::abort(422))?,
            ),
        };
        let data = crate::services::sanctions::history(user, before).await?;
        Ok(Response::view(
            StatusCode::OK,
            view("forum::appeals", data),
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
        let id = request
            .route("case")
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|n| *n > 0)
            .ok_or(HttpError::NotFound)?;
        let version = request
            .post("version")
            .await?
            .and_then(|v| v.as_str()?.parse::<i64>().ok())
            .filter(|n| *n > 0)
            .ok_or_else(|| openrust::abort(422))?;
        let material = request
            .post("material")
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        crate::services::sanctions::appeal(
            user,
            id,
            version,
            material.as_str().ok_or_else(|| openrust::abort(422))?,
        )
        .await?;
        Ok(Redirect::to(
            &Url::route("forum.appeals", &[], false)?,
            RedirectOptions {
                status: StatusCode::SEE_OTHER,
                ..Default::default()
            },
        )?
        .into())
    })
}
