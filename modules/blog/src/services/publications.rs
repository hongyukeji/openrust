use crate::repositories::publications;
use openrust::{
    database::Row,
    http::{HttpError, PageMeta},
};
use serde_json::{Value, json};

fn excerpt(row: &Row) -> Result<Value, HttpError> {
    let (category, tags) = crate::repositories::taxonomy::labels(row)?;
    Ok(
        json!({"category":category,"tags":tags,"id":row.try_get::<i64>("article_id")?,"title":row.try_get::<String>("title")?,"summary":row.try_get::<Option<String>>("summary")?,"published_at":row.try_get::<String>("reviewed_at")?}),
    )
}

pub(crate) async fn page(
    page: u64,
    search: &str,
    bookmarks: Option<i64>,
) -> Result<(Vec<Value>, PageMeta), HttpError> {
    let per_page = 20;
    let total = publications::count(search, bookmarks).await?;
    let items = publications::page(search, bookmarks, (page - 1) * per_page, per_page)
        .await?
        .iter()
        .map(excerpt)
        .collect::<Result<Vec<_>, _>>()?;
    Ok((
        items,
        PageMeta {
            page,
            per_page,
            total,
            total_pages: total.div_ceil(per_page),
        },
    ))
}

pub(crate) async fn detail(id: i64) -> Result<Value, HttpError> {
    let row = publications::detail(id).await?.ok_or(HttpError::NotFound)?;
    let mut item = excerpt(&row)?;
    item["content"] = row.try_get::<String>("content")?.into();
    Ok(item)
}
