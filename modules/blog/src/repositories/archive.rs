use openrust::{
    database::{DatabaseResult, Transaction, query::Values},
    support::facades::Db,
};

pub(crate) async fn resolve(slug: &str) -> DatabaseResult<Option<i64>> {
    let Some(row) = Db::table("blog_articles")?
        .use_write_connection()
        .where_null("deleted_at")
        .r#where("legacy_slug", "=", slug)
        .where_exact_text("legacy_slug", slug)
        .select(["id"])
        .first_row()
        .await?
    else {
        return Ok(None);
    };
    Ok(Some(row.try_get("id")?))
}

pub(crate) async fn original(author: i64, article: i64) -> DatabaseResult<Option<String>> {
    let Some(row) = Db::table("blog_articles")?
        .use_write_connection()
        .r#where("id", "=", article)
        .r#where("author_id", "=", author)
        .where_null("deleted_at")
        .select(["legacy_slug"])
        .first_row()
        .await?
    else {
        return Ok(None);
    };
    row.try_get("legacy_slug")
}

pub(crate) async fn begin() -> DatabaseResult<Transaction> {
    Db::table("blog_articles")?.get_connection()?.begin().await
}

pub(crate) async fn bind(id: i64, author: i64, slug: &str) -> DatabaseResult<u64> {
    Db::table("blog_articles")?
        .r#where("id", "=", id)
        .r#where("author_id", "=", author)
        .where_null("legacy_slug")
        .update(Values::new().set("legacy_slug", slug))
        .await
}
