use openrust::{
    http::{HttpError, HttpFuture},
    routing::RouteParameter,
    support::facades::Url,
};
use openrust_admin::{PublicContent, PublicContentSource};

pub(crate) const SOURCE: PublicContentSource = PublicContentSource {
    label: "Forum",
    read: popular,
};

fn popular(limit: u64) -> HttpFuture<'static, Result<Vec<PublicContent>, HttpError>> {
    Box::pin(async move {
        crate::repositories::replies::readable(false)?
            .select(["id", "title", "published_at"])
            .order_by_desc("reply_count")
            .order_by_desc("id")
            .limit(limit.min(20))
            .get_rows()
            .await?
            .iter()
            .map(|row| {
                let id = row.try_get::<i64>("id")?;
                Ok(PublicContent {
                    id,
                    title: row.try_get("title")?,
                    summary: None,
                    url: Url::route("forum.topic", &[RouteParameter::named("topic", id)], false)?,
                    published_at: row.try_get("published_at")?,
                })
            })
            .collect()
    })
}
