use crate::services::reactions;
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RedirectOptions, RouteParameter},
    support::facades::{Lang, Redirect, Url},
};
use serde_json::Value;

pub(super) async fn reader(request: &mut Request) -> Result<Option<i64>, HttpError> {
    Ok(openrust::auth::user_id(request)
        .await?
        .and_then(|(user, _)| user.as_i64())
        .filter(|id| *id > 0))
}

pub(super) async fn details(id: i64, user: Option<i64>) -> Result<Value, HttpError> {
    let mut data = reactions::details(id, user).await?;
    for key in [
        "like",
        "unlike",
        "bookmark",
        "remove",
        "bookmarks",
        "likes",
        "subscribe",
        "unsubscribe",
        "inbox",
        "preference",
    ] {
        data["labels"][key] =
            Lang::get(&format!("blog::public.{key}"), &Default::default(), None)?.into();
    }
    Ok(data)
}

pub(crate) fn update(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = reader(request).await?.ok_or_else(|| openrust::abort(401))?;
        let id = super::articles::article(request)?;
        let kind = request
            .post("kind")
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        let enabled = request
            .post("enabled")
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        reactions::update(
            id,
            user,
            kind.as_str().ok_or_else(|| openrust::abort(422))?,
            enabled.as_str().ok_or_else(|| openrust::abort(422))?,
        )
        .await?;
        let url = Url::route("blog.show", &[RouteParameter::named("article", id)], false)?;
        Ok(Redirect::to(
            &url,
            RedirectOptions {
                status: StatusCode::SEE_OTHER,
                ..Default::default()
            },
        )?
        .into())
    })
}
