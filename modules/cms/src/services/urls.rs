use super::{invalid, site};
use crate::repositories::urls;
use openrust::{
    http::HttpError,
    routing::RouteParameter,
    support::facades::{Config, Url},
};
use serde_json::Value;

pub(crate) fn valid(slug: &str) -> bool {
    site::valid(slug)
        && !matches!(
            slug,
            "admin"
                | "api"
                | "storage"
                | "entries"
                | "pages"
                | "sections"
                | "sitemap"
                | "preview"
                | "assets"
        )
}
pub(crate) async fn check(id: Option<i64>, input: &Value) -> Result<(), HttpError> {
    if let Some(slug) = input["url_slug"].as_str() {
        if !valid(slug) {
            return Err(invalid("entries", "url_slug", "url"));
        }
        if urls::taken(id, slug).await? {
            return Err(invalid("entries", "url_slug", "reserved"));
        }
    }
    Ok(())
}

pub(crate) async fn publish(id: i64, snapshot: &Value) -> Result<(), HttpError> {
    let slug = snapshot["url_slug"].as_str();
    if slug.is_some_and(|s| !valid(s)) {
        return Err(openrust::abort(409).into());
    }
    match urls::assign(id, slug).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(openrust::abort(409).into()),
        Err(e) if e.is_unique_violation() => Err(openrust::abort(409).into()),
        Err(e) => Err(e.into()),
    }
}

pub(crate) fn address(name: &str, params: &[RouteParameter<'_>]) -> Result<String, HttpError> {
    let root = Config::string("app.url").map_err(|_| openrust::abort(500))?;
    let path = Url::route(name, params, false).map_err(|_| openrust::abort(500))?;
    Ok(format!("{}{}", root.trim_end_matches('/'), path))
}

pub(crate) fn canonical(
    id: i64,
    slug: Option<&str>,
    page: Option<&str>,
) -> Result<String, HttpError> {
    let (route, param, value) = match (slug, page) {
        (Some(s), _) if valid(s) => ("cms.pretty", "slug", s.to_owned()),
        (None, Some(s)) if site::valid(s) => ("cms.page", "slug", s.to_owned()),
        (None, None) => ("cms.article", "entry", id.to_string()),
        _ => return Err(HttpError::NotFound),
    };
    address(route, &[RouteParameter::named(param, value)])
}
