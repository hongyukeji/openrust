//! 只投影当前可见地址，分页前排除草稿、过期内容与历史别名。
use crate::{
    repositories::urls,
    services::urls::{address, canonical},
};
use openrust::http::{HttpError, HttpFuture, Request, Response};
use std::fmt::Write;

const PAGE: u64 = 1000;
const LIMIT: u64 = 50_000;
const NS: &str = "http://www.sitemaps.org/schemas/sitemap/0.9";

pub(crate) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let selected = request.query(Some("page"))?;
        let pages = urls::count().await?.div_ceil(PAGE);
        if pages > LIMIT {
            return Err(openrust::abort(503).into());
        }
        let index = selected.is_none() && pages > 1;
        let (root, node) = if index {
            ("sitemapindex", "sitemap")
        } else {
            ("urlset", "url")
        };
        let mut xml = format!(r#"<?xml version="1.0" encoding="UTF-8"?><{root} xmlns="{NS}">"#);
        let mut append = |url: &str| -> Result<(), HttpError> {
            if url.len() >= 2048 || url.chars().any(char::is_control) {
                return Err(openrust::abort(500).into());
            }
            write!(
                xml,
                "<{node}><loc>{}</loc></{node}>",
                quick_xml::escape::escape(url)
            )
            .expect("写入字符串");
            Ok(())
        };
        if index {
            let base = address("cms.sitemap", &[])?;
            for page in 1..=pages {
                append(&format!("{base}?page={page}"))?;
            }
        } else {
            let page = match selected {
                None => 1,
                Some(input) => input
                    .as_str()
                    .and_then(|v| v.parse::<u64>().ok())
                    .filter(|v| *v > 0)
                    .ok_or_else(|| openrust::abort(422))?,
            };
            if page > pages.max(1) {
                return Err(HttpError::NotFound);
            }
            for item in urls::page((page - 1) * PAGE, PAGE).await? {
                let slug = item.try_get::<Option<String>>("published_slug")?;
                let page = item.try_get::<Option<String>>("page_slug")?;
                append(&canonical(
                    item.try_get("id")?,
                    slug.as_deref(),
                    page.as_deref(),
                )?)?;
            }
        }
        write!(xml, "</{root}>").expect("写入字符串");
        Ok(Response::from(xml)
            .with_header("Content-Type", "application/xml; charset=utf-8")
            .with_header("Cache-Control", "no-store"))
    })
}
