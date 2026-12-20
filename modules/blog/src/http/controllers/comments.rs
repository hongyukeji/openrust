use crate::services::comments;
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RedirectOptions, RouteParameter},
    support::{
        Str,
        facades::{Lang, Redirect, Url},
    },
};
use serde_json::Value;

pub(super) async fn discussion(
    request: &Request,
    id: i64,
    user: Option<i64>,
) -> Result<Value, HttpError> {
    let page = match request.query(Some("comment"))? {
        Some(value) => {
            let target = value
                .as_str()
                .and_then(|v| v.parse::<i64>().ok())
                .filter(|&id| id > 0)
                .ok_or_else(|| openrust::abort(422))?;
            comments::locate(id, target).await?
        }
        None => super::articles::page(request)?,
    };
    let mut data = comments::page(id, page, user).await?;
    for label in [
        "comments", "reply", "post", "sent", "parent", "message", "next", "previous", "report",
        "reported", "reason",
    ] {
        data["labels"][label] =
            Lang::get(&format!("blog::public.{label}"), &Default::default(), None)?.into();
    }
    data["key"] = Str::random(32).into();
    data["reported"] = request
        .query(Some("reported"))?
        .is_some_and(|v| v == "1")
        .into();
    data["submitted"] = request
        .query(Some("submitted"))?
        .is_some_and(|v| v == "1")
        .into();
    if let Some(items) = data["items"].as_array_mut() {
        for item in items {
            item["key"] = Str::random(32).into();
        }
    }
    Ok(data)
}

pub(crate) fn store(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = super::reactions::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        let id = super::articles::article(request)?;
        let invalid = || openrust::abort(422);
        let content = request.post("content").await?.ok_or_else(invalid)?;
        let key = request.post("request_id").await?.ok_or_else(invalid)?;
        let parent = request
            .post("parent_id")
            .await?
            .map(|v| {
                v.as_str()
                    .and_then(|s| s.parse::<i64>().ok())
                    .filter(|v| *v > 0)
                    .ok_or_else(invalid)
            })
            .transpose()?;
        comments::post(
            id,
            user,
            parent,
            content.as_str().ok_or_else(invalid)?,
            key.as_str().ok_or_else(invalid)?,
        )
        .await?;
        let url = Url::route("blog.show", &[RouteParameter::named("article", id)], false)?;
        Ok(Redirect::to(
            &format!("{url}?submitted=1#comments"),
            RedirectOptions {
                status: StatusCode::SEE_OTHER,
                ..Default::default()
            },
        )?
        .into())
    })
}

pub(crate) fn report(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = super::reactions::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        let id = super::articles::article(request)?;
        let comment = request
            .route("comment")
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|v| *v > 0)
            .ok_or(HttpError::NotFound)?;
        let reason = request
            .post("reason")
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        crate::services::reports::report(
            id,
            comment,
            user,
            reason.as_str().ok_or_else(|| openrust::abort(422))?,
        )
        .await?;
        let url = Url::route("blog.show", &[RouteParameter::named("article", id)], false)?;
        Ok(Redirect::to(
            &format!("{url}?reported=1#comments"),
            RedirectOptions {
                status: StatusCode::SEE_OTHER,
                ..Default::default()
            },
        )?
        .into())
    })
}
