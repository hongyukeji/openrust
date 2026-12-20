use openrust::{
    database::{
        DatabaseResult, Row,
        query::{Builder, Values},
    },
    pagination::{Cursor, CursorOptions, CursorPaginator},
    support::facades::Db,
};

fn history(id: i64) -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("blog_article_revisions")?.r#where("article_id", "=", id))
}

pub(crate) async fn page(
    id: i64,
    through: i64,
    cursor: Option<&Cursor>,
) -> DatabaseResult<CursorPaginator<Row>> {
    history(id)?
        .select(["revision", "saved_at", "restored_from"])
        .r#where("revision", "<=", through)
        .order_by_desc("revision")
        .cursor_paginate_with(CursorOptions {
            per_page: Some(20),
            cursor,
            cursor_name: "block_cursor",
            ..Default::default()
        })
        .await
}

pub(crate) async fn remove(id: i64) -> DatabaseResult<()> {
    history(id)?.delete().await?;
    Ok(())
}

fn draft(row: &Row) -> DatabaseResult<Values> {
    Ok(Values::new()
        .set("title", row.try_get::<String>("title")?)
        .set("content", row.try_get::<String>("content")?)
        .set("summary", row.try_get::<Option<String>>("summary")?))
}

pub(crate) async fn source(id: i64, revision: i64) -> DatabaseResult<Option<Values>> {
    history(id)?
        .select(["title", "content", "summary"])
        .r#where("revision", "=", revision)
        .first_row()
        .await?
        .as_ref()
        .map(draft)
        .transpose()
}

pub(crate) async fn capture(
    id: i64,
    editor: i64,
    at: String,
    source: Option<i64>,
) -> DatabaseResult<bool> {
    let Some(row) = Db::table("blog_articles")?
        .r#where("id", "=", id)
        .select(["title", "summary", "content", "revision"])
        .first_row()
        .await?
    else {
        return Ok(false);
    };
    let values = draft(&row)?
        .set("article_id", id)
        .set("editor_id", editor)
        .set("revision", row.try_get::<i64>("revision")?)
        .set("restored_from", source)
        .set("saved_at", at);
    Db::table("blog_article_revisions")?.insert(values).await?;
    Ok(true)
}

// 送审状态附着在当次保存的修订上，普通草稿不进入审核中心。
pub(crate) async fn submit(id: i64, revision: i64, labels: String) -> DatabaseResult<bool> {
    Ok(history(id)?
        .r#where("revision", "=", revision)
        .where_null("review_state")
        .update(
            Values::new()
                .set("review_state", "pending")
                .set("review_labels", labels),
        )
        .await?
        == 1)
}

pub(crate) async fn last_review(id: i64) -> DatabaseResult<Option<Row>> {
    history(id)?
        .where_not_null("review_state")
        .select(["revision", "review_state", "review_reason"])
        .order_by_desc("revision")
        .first_row()
        .await
}
