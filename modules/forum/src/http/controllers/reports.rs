use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RedirectOptions, RouteParameter},
    support::facades::{Redirect, Url},
};

pub(super) async fn reader(request: &mut Request) -> Result<Option<i64>, HttpError> {
    Ok(openrust::auth::user_id(request)
        .await?
        .and_then(|(id, _)| id.as_i64())
        .filter(|id| *id > 0))
}

pub(crate) fn store(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = reader(request).await?.ok_or_else(|| openrust::abort(401))?;
        let topic = super::replies::topic(request)?;
        let floor = request
            .route("floor")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v >= 0)
            .ok_or(HttpError::NotFound)?;
        let reason = request
            .post("reason")
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        crate::services::reports::submit(
            topic,
            floor,
            user,
            reason.as_str().ok_or_else(|| openrust::abort(422))?,
        )
        .await?;
        let url = Url::route(
            "forum.topic",
            &[RouteParameter::named("topic", topic)],
            false,
        )?;
        Ok(Redirect::to(
            &format!("{url}?reported=1"),
            RedirectOptions {
                status: StatusCode::SEE_OTHER,
                ..Default::default()
            },
        )?
        .into())
    })
}
