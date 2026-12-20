use crate::{
    repositories::publications,
    services::links::{address, permalink},
};
use openrust::{
    http::{HttpError, HttpFuture, Request, Response},
    time::Timestamp,
};
use std::fmt::Write;

const BATCH: u64 = 1000;
const NS: &str = "http://www.sitemaps.org/schemas/sitemap/0.9";
const DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;

// XML 1.0 不允许部分控制字符，即使写成字符引用也无效。
fn escaped(value: &str) -> String {
    let value:String=value.chars().filter(|c|matches!(c,'\t'|'\r'|'\n'|' '..='\u{d7ff}'|'\u{e000}'..='\u{fffd}'|'\u{10000}'..='\u{10ffff}')).collect();
    quick_xml::escape::partial_escape(&value).into_owned()
}

fn xml(text: String, content_type: &'static str) -> Response {
    super::articles::fresh(Response::from(text).with_header("Content-Type", content_type))
}

pub(crate) fn sitemap(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut text = String::from(DECLARATION);
        if request.query(Some("page"))?.is_none() {
            let pages = publications::count("", None).await?.div_ceil(BATCH);
            if pages > 1 {
                if pages > 50_000 {
                    return Err(openrust::abort(503).into());
                }
                let base = escaped(&address("blog.sitemap", &[])?);
                write!(text, r#"<sitemapindex xmlns="{NS}">"#).expect("写入字符串");
                for page in 1..=pages {
                    write!(text, "<sitemap><loc>{base}?page={page}</loc></sitemap>")
                        .expect("写入字符串");
                }
                text.push_str("</sitemapindex>");
                return Ok(xml(text, "application/xml; charset=utf-8"));
            }
        }
        let page = super::articles::page(request)?;
        let rows = publications::sitemap((page - 1) * BATCH, BATCH).await?;
        if page > 1 && rows.is_empty() {
            return Err(HttpError::NotFound);
        }
        write!(text, r#"<urlset xmlns="{NS}">"#).expect("写入字符串");
        for row in rows {
            let url = escaped(&permalink(row.try_get("article_id")?)?);
            write!(text, "<url><loc>{url}</loc>").expect("写入字符串");
            if let Ok(at) = row.try_get::<String>("reviewed_at")?.parse::<Timestamp>() {
                write!(text, "<lastmod>{at}</lastmod>").expect("写入字符串");
            }
            text.push_str("</url>");
        }
        text.push_str("</urlset>");
        Ok(xml(text, "application/xml; charset=utf-8"))
    })
}

pub(crate) fn feed(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let home = escaped(&address("blog.index", &[])?);
        let mut text = format!(
            r#"{DECLARATION}<rss version="2.0"><channel><title>Blog</title><link>{home}</link><description>Blog</description>"#
        );
        for row in publications::page("", None, 0, 20).await? {
            let url = escaped(&permalink(row.try_get("article_id")?)?);
            let title = escaped(&row.try_get::<String>("title")?);
            write!(
                text,
                "<item><title>{title}</title><link>{url}</link><guid>{url}</guid>"
            )
            .expect("写入字符串");
            if let Some(summary) = row.try_get::<Option<String>>("summary")? {
                // RSS 阅读器按 HTML 解析 description，先保护文本，再进行 XML 转义。
                write!(
                    text,
                    "<description>{}</description>",
                    escaped(&escaped(&summary))
                )
                .expect("写入字符串");
            }
            if let Ok(at) = row.try_get::<String>("reviewed_at")?.parse::<Timestamp>() {
                let date = at.strftime("%a, %d %b %Y %H:%M:%S GMT");
                write!(text, "<pubDate>{date}</pubDate>").expect("写入字符串");
            }
            text.push_str("</item>");
        }
        text.push_str("</channel></rss>");
        Ok(xml(text, "application/rss+xml; charset=utf-8"))
    })
}
