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
    data["studio"] = Value::Bool(crate::services::themes::studio().await?);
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
        "language_label",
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
        show(request, site::article(id).await?, None).await
    })
}
pub(crate) fn pretty(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let slug = request.route("slug").ok_or(HttpError::NotFound)?.to_owned();
        if request.uri().path().contains('%') {
            return Err(HttpError::NotFound);
        }
        let data = site::pretty(&slug).await?;
        show(request, data, Some(&slug)).await
    })
}
async fn show(
    request: &mut Request,
    mut data: Value,
    requested: Option<&str>,
) -> Result<Response, HttpError> {
    use openrust::head::{self, Head};
    let id = data["entry_id"].as_i64().ok_or(HttpError::NotFound)?;
    let slug = data["url_slug"].as_str();
    let page = data["page_slug"].as_str();
    let url = crate::services::urls::canonical(id, slug, page)?;
    if requested != slug {
        return Ok(Response::empty(StatusCode::MOVED_PERMANENTLY)
            .with_header("Location", url)
            .with_header("Cache-Control", "no-store"));
    }
    let title = data["seo_title"]
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| data["title"].as_str())
        .ok_or(HttpError::NotFound)?;
    let summary = data["seo_description"]
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| data["content"].as_str())
        .unwrap_or_default()
        .chars()
        .take(320)
        .collect::<String>();
    let mut meta = Head::new()
        .exact_title(title.to_owned())
        .description(summary)
        .canonical_url(url);
    if let Some(links) = data["alternatives"].as_array() {
        for item in links {
            if let (Some(language), Some(url)) = (item["locale"].as_str(), item["url"].as_str()) {
                meta = meta.alternate(language, url);
            }
        }
    }
    head::merge(meta);
    if page.is_some() {
        return render(request, "cms::page", data).await;
    }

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
}
pub(crate) fn page(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = site::page(request.route("slug").ok_or(HttpError::NotFound)?).await?;
        show(request, data, None).await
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

pub(crate) fn preview(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if !request.has_valid_relative_signature()? {
            return Err(openrust::abort(403).into());
        }
        let (actor, _) = openrust::auth::user_id(request)
            .await?
            .ok_or_else(openrust::auth::unauthenticated)?;
        let owner = actor.as_i64().ok_or_else(|| openrust::abort(403))?;
        let entry = number(request.route("entry").ok_or(HttpError::NotFound)?)?;
        let revision = number(request.route("revision").ok_or(HttpError::NotFound)?)?;
        let data = site::preview(owner, entry, revision).await?;
        // 使用相同模板，但不参与公开地址跳转或搜索收录。
        openrust::head::merge(
            openrust::head::Head::new().exact_title(
                data["title"]
                    .as_str()
                    .ok_or(HttpError::NotFound)?
                    .to_owned(),
            ),
        );
        Ok(render(request, "cms::page", data)
            .await?
            .with_header("X-Robots-Tag", "noindex, nofollow")
            .with_header("Referrer-Policy", "no-referrer"))
    })
}
