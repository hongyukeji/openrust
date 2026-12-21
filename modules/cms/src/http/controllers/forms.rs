use crate::services::forms;
use openrust::{
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Lang,
};
use serde_json::json;

fn id(request: &Request) -> Result<i64, HttpError> {
    let raw = request.route("form").ok_or(HttpError::NotFound)?;
    raw.parse::<i64>()
        .ok()
        .filter(|id| *id > 0 && id.to_string() == raw)
        .ok_or(HttpError::NotFound)
}

pub(crate) fn show(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut data = forms::show(id(request)?).await?;
        for key in ["seats", "until"] {
            data[key] = json!(Lang::get(
                &format!("cms::admin.site.{key}"),
                &Default::default(),
                None
            )?);
        }
        data["send"] = json!(Lang::get(
            "cms::admin.site.send",
            &Default::default(),
            None
        )?);
        super::site::render(request, "cms::form", data).await
    })
}
pub(crate) fn store(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let form = id(request)?;
        let body = request
            .post(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        forms::submit(form, body).await?;
        let message = Lang::get("cms::admin.site.received", &Default::default(), None)?;
        if request.expects_json() {
            return Ok(Response::json(
                StatusCode::CREATED,
                ApiResult::success(json!({"message":message})),
            )?
            .with_header("Cache-Control", "no-store"));
        }
        super::site::render(request, "cms::receipt", json!({"title":message})).await
    })
}
