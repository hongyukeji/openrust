use openrust::{
    http::{HttpError, HttpFuture},
    routing::RouteParameter,
    support::facades::Url,
};
use openrust_admin::{PublicContent, PublicContentSource};

pub(crate) const SOURCE: PublicContentSource = PublicContentSource {
    label: "Blog",
    read: latest,
};

fn latest(limit: u64) -> HttpFuture<'static, Result<Vec<PublicContent>, HttpError>> {
    Box::pin(async move {
        crate::repositories::publications::page("", None, 0, limit.min(20))
            .await?
            .iter()
            .map(|row| {
                let id = row.try_get::<i64>("article_id")?;
                Ok(PublicContent {
                    id,
                    title: row.try_get("title")?,
                    summary: row.try_get("summary")?,
                    url: Url::route("blog.show", &[RouteParameter::named("article", id)], false)?,
                    published_at: Some(row.try_get("reviewed_at")?),
                })
            })
            .collect()
    })
}
