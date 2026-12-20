use crate::services::inbox;
use openrust::{
    http::{HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::RedirectOptions,
    support::{
        Str,
        facades::{Lang, Redirect, Url},
    },
    view::view,
};

pub(crate) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = super::reactions::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        let mut data = inbox::page(user, super::articles::page(request)?).await?;
        for key in [
            "inbox",
            "article",
            "comment",
            "read",
            "no_activity",
            "next",
            "previous",
        ] {
            data["labels"][key] =
                Lang::get(&format!("blog::public.{key}"), &Default::default(), None)?.into();
        }
        Ok(Response::view(
            StatusCode::OK,
            view("blog::inbox", data),
            HeaderMap::new(),
            request,
        )
        .await?
        .with_header("Cache-Control", "private, no-store"))
    })
}
pub(crate) fn mark(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = super::reactions::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        let id = request
            .route("notification")
            .filter(|s| Str::is_uuid(s, None))
            .ok_or(HttpError::NotFound)?;
        inbox::mark(user, id).await?;
        let url = Url::route("blog.inbox", &[], false)?;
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
