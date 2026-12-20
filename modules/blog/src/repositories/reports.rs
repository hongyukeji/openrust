use openrust::{
    database::{
        DatabaseResult,
        query::{Builder, Values},
    },
    support::facades::Db,
};

pub(crate) fn reports() -> DatabaseResult<Builder<'static>> {
    Db::table("blog_comment_reports")
}

pub(crate) async fn submit(
    article: i64,
    comment: i64,
    reader: i64,
    reason: &str,
) -> DatabaseResult<bool> {
    let db = Db::connection(None)?;
    let sqlite = db.get_driver_name() == "sqlite";
    db.transaction(async |tx| {
        if !super::publications::lock_visible(tx, article, sqlite).await? {
            return Ok(false);
        }
        let Some(row) = super::comments::visible(article)?
            .r#where("id", "=", comment)
            .r#where("author_id", "<>", reader)
            .select(["author_id"])
            .lock_for_update()
            .first_row()
            .await?
        else {
            return Ok(false);
        };
        if reports()?
            .r#where("comment_id", "=", comment)
            .r#where("reporter_id", "=", reader)
            .lock_for_update()
            .select(["id"])
            .first_row()
            .await?
            .is_none()
        {
            reports()?
                .insert(
                    Values::new()
                        .set("comment_id", comment)
                        .set("article_id", article)
                        .set("author_id", row.try_get::<i64>("author_id")?)
                        .set("reporter_id", reader)
                        .set("reason", reason)
                        .set("created_at", openrust::now().timestamp().to_string()),
                )
                .await?;
        }
        Ok(true)
    })
    .await
}

pub(super) async fn remove(article: i64) -> DatabaseResult<()> {
    reports()?
        .r#where("article_id", "=", article)
        .delete()
        .await?;
    Ok(())
}
