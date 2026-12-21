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

pub(super) async fn render(
    request: &mut Request,
    name: &'static str,
    mut data: Value,
) -> Result<Response, HttpError> {
    if name == "cms::page" {
        let mut carousel = false;
        if let Some(blocks) = data["page_blocks"].as_array_mut() {
            for item in blocks.iter_mut().filter(|b| b["kind"] == "placement") {
                let multiple = item["banners"]
                    .as_array()
                    .is_some_and(|rows| rows.len() > 1);
                item["multiple"] = Value::Bool(multiple);
                carousel |= multiple;
            }
        }
        data["carousel_script"] = if carousel {
            Value::String(openrust::url::vendor_asset("cms", "carousel.js"))
        } else {
            Value::Null
        };
        if carousel {
            for key in ["prev_slide", "next_slide", "pause", "play"] {
                data[key] = Value::String(Lang::get(
                    &format!("cms::admin.site.{key}"),
                    &Default::default(),
                    None,
                )?);
            }
        }
    }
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
        let (name, mut data) = site::listing(section, page).await?;
        data["sources"] = if section.is_none() {
            Value::Array(super::sources::links().await?)
        } else {
            Value::Array(Vec::new())
        };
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
fn segment(request: &Request, name: &str) -> Result<i64, HttpError> {
    let raw = request.route(name).ok_or(HttpError::NotFound)?;
    let id = number(raw)?;
    if id.to_string() != raw {
        return Err(HttpError::NotFound);
    }
    Ok(id)
}

fn serve(
    request: &mut Request,
    asset: crate::services::assets::Asset,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        asset
            .serve(
                segment(request, "entry")?,
                segment(request, "revision")?,
                segment(request, "file")?,
            )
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

pub(crate) fn banner(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = segment(request, "placement")?;
        let revision = segment(request, "revision")?;
        let file = segment(request, "file")?;
        crate::services::delivery::image(id, revision, file).await
    })
}
