use crate::services::site;
use openrust::{
    http::{HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Lang,
    view::view,
};
use serde_json::Value;

fn number(text: &str) -> Result<i64, HttpError> {
    text.parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or(HttpError::NotFound)
}

async fn render(
    request: &mut Request,
    name: &'static str,
    mut data: Value,
) -> Result<Response, HttpError> {
    let (header, footer) = crate::services::navigation::menus().await?;
    data["header_menu"] = Value::Array(header);
    data["footer_menu"] = Value::Array(footer);
    for label in [
        "news",
        "empty",
        "previous_page",
        "next_page",
        "header_label",
        "footer_label",
    ] {
        data[label] = Value::String(Lang::get(
            &format!("cms::admin.site.{label}"),
            &Default::default(),
            None,
        )?);
    }
    Ok(
        Response::view(StatusCode::OK, view(name, data), HeaderMap::new(), request)
            .await?
            .with_header("Cache-Control", "no-store"),
    )
}

pub(crate) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let section = request.route("section").map(number).transpose()?;
        let page = match request.query(Some("page"))? {
            None => 1,
            Some(value) => value
                .as_str()
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|n| *n > 0)
                .map(u64::from)
                .ok_or_else(|| openrust::abort(422))?,
        };
        let (name, data) = site::listing(section, page).await?;
        render(request, name, data).await
    })
}
pub(crate) fn article(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = number(request.route("entry").ok_or(HttpError::NotFound)?)?;
        let mut data = site::article(id).await?;
        if !data["job"].is_null() {
            for (name, key) in [
                ("job_location", "location"),
                ("job_opens", "opens_at"),
                ("job_closes", "closes_at"),
            ] {
                data[name] = Value::String(Lang::get(
                    &format!("cms::admin.entries.job.{key}"),
                    &Default::default(),
                    None,
                )?);
            }
        }
        render(request, "cms::article", data).await
    })
}
pub(crate) fn page(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = site::page(request.route("slug").ok_or(HttpError::NotFound)?).await?;
        render(request, "cms::page", data).await
    })
}

pub(crate) fn download(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    serve(request, crate::services::assets::Asset::Download)
}
pub(crate) fn gallery(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    serve(request, crate::services::assets::Asset::Gallery)
}
fn serve(
    request: &mut Request,
    asset: crate::services::assets::Asset,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = |name: &str| -> Result<i64, HttpError> {
            let raw = request.route(name).ok_or(HttpError::NotFound)?;
            let id = number(raw)?;
            if id.to_string() != raw {
                return Err(HttpError::NotFound);
            }
            Ok(id)
        };
        asset
            .serve(id("entry")?, id("revision")?, id("file")?)
            .await
    })
}
