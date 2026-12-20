use openrust::{database::Row, http::HttpError, support::facades::Db};
use serde_json::{Value, json};

// 已在资源事务中锁定文章。只从作者本人且当前可访问的关联生成快照。
pub(crate) async fn snapshot(article: i64, owner: i64) -> Result<String, HttpError> {
    let category_id = Db::table("blog_articles")?
        .r#where("id", "=", article)
        .r#where("author_id", "=", owner)
        .select(["category_id"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?
        .try_get::<Option<i64>>("category_id")?;
    let category = if let Some(id) = category_id {
        Some(
            Db::table("blog_categories")?
                .r#where("author_id", "=", owner)
                .r#where("id", "=", id)
                .select(["name"])
                .lock_for_update()
                .first_row()
                .await?
                .ok_or_else(|| openrust::abort(409))?
                .try_get::<String>("name")?,
        )
    } else {
        None
    };
    let links = Db::table("blog_article_tag")?
        .r#where("article_id", "=", article)
        .select(["tag_id"])
        .order_by("tag_id")
        .lock_for_update()
        .get_rows()
        .await?;
    let mut tags = Vec::new();
    if !links.is_empty() {
        let ids = links
            .iter()
            .map(|r| r.try_get::<i64>("tag_id").map(Into::into))
            .collect::<Result<Vec<_>, _>>()?;
        let rows = Db::table("blog_tags")?
            .r#where("author_id", "=", owner)
            .where_in("id", ids)
            .select(["name"])
            .order_by("id")
            .lock_for_update()
            .get_rows()
            .await?;
        if rows.len() != links.len() {
            return Err(openrust::abort(409).into());
        }
        for row in rows {
            tags.push(row.try_get::<String>("name")?);
        }
    }
    Ok(json!({"category":category,"tags":tags}).to_string())
}

pub(crate) fn labels(row: &Row) -> Result<(Option<String>, Vec<String>), HttpError> {
    let Some(raw) = row.try_get::<Option<String>>("review_labels")? else {
        return Ok((None, Vec::new()));
    };
    let data: Value = serde_json::from_str(&raw).map_err(|_| openrust::abort(500))?;
    let category =
        serde_json::from_value(data["category"].clone()).map_err(|_| openrust::abort(500))?;
    let tags = serde_json::from_value(data["tags"].clone()).map_err(|_| openrust::abort(500))?;
    Ok((category, tags))
}

pub(crate) async fn review(id: i64) -> Result<(Option<String>, Vec<String>), HttpError> {
    let row = Db::table("blog_article_revisions")?
        .r#where("id", "=", id)
        .select(["review_labels"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    labels(&row)
}
