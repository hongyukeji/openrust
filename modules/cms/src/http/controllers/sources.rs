use openrust::{
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::RouteParameter,
    support::facades::{App, Url},
};
use openrust_admin::{PublicContent, PublicContentSources};
use serde_json::{Value, json};

async fn feed(key: &str) -> Result<(&'static str, Vec<PublicContent>), HttpError> {
    let sources = App::make::<PublicContentSources>().await?;
    let source = sources.source(key).ok_or(HttpError::NotFound)?;
    const LIMIT: u64 = 20;
    let mut items = (source.read)(LIMIT).await?;
    items.retain(|item| {
        item.url.starts_with('/')
            && !item.url.starts_with("//")
            && !item.url.contains('\\')
            && !item.url.chars().any(char::is_control)
    });
    items.truncate(LIMIT as usize);
    Ok((source.label, items))
}

pub(crate) async fn links() -> Result<Vec<Value>, HttpError> {
    let sources = App::make::<PublicContentSources>().await?;
    sources
        .names()
        .into_iter()
        .filter_map(|key| sources.source(key).map(|source| (key, source.label)))
        .map(|(key, label)| {
            let url = Url::route("cms.source", &[RouteParameter::named("source", key)], false)?;
            Ok(json!({"label":label,"url":url}))
        })
        .collect()
}

pub(crate) fn api(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let key = request.route("source").ok_or(HttpError::NotFound)?;
        let (_, items) = feed(key).await?;
        Ok(Response::json(StatusCode::OK, ApiResult::success(items))?
            .with_header("Cache-Control", "no-store"))
    })
}

pub(crate) fn web(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let key = request.route("source").ok_or(HttpError::NotFound)?;
        let (title, items) = feed(key).await?;
        super::site::render(
            request,
            "cms::source",
            json!({"source_title":title,"source_items":items}),
        )
        .await
    })
}
