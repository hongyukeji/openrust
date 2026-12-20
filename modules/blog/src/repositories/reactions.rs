use openrust::{
    database::{
        DatabaseResult,
        query::{Builder, Values},
    },
    support::facades::Db,
};

pub(super) fn bookmarks(user: i64) -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("blog_reactions")?
        .select(["article_id"])
        .r#where("user_id", "=", user)
        .r#where("kind", "=", "bookmark"))
}

pub(crate) async fn summary(article: i64, user: Option<i64>) -> DatabaseResult<(u64, bool, bool)> {
    let mut query =
        Db::table("blog_reactions")?
            .use_write_connection()
            .r#where("article_id", "=", article);
    let likes = query
        .clone_query()
        .r#where("kind", "=", "like")
        .count()
        .await?;
    let (mut liked, mut saved) = (false, false);
    if let Some(user) = user {
        for row in query
            .select(["kind"])
            .r#where("user_id", "=", user)
            .get_rows()
            .await?
        {
            match row.try_get::<String>("kind")?.as_str() {
                "like" => liked = true,
                "bookmark" => saved = true,
                _ => {}
            }
        }
    }
    Ok((likes, liked, saved))
}

pub(crate) async fn set(
    article: i64,
    user: i64,
    kind: &str,
    enabled: bool,
) -> DatabaseResult<bool> {
    let db = Db::connection(None)?;
    let sqlite = db.get_driver_name() == "sqlite";
    db.transaction(async |tx| {
        // 与发布和删除共用业务行锁。SQLite 在首次读取前先取得写事务。
        if sqlite {
            tx.table("blog_reactions")
                .where_raw("1 = 0", vec![])
                .update(Values::new().set("user_id", user))
                .await?;
        }
        if tx
            .table("blog_articles")
            .r#where("id", "=", article)
            .where_null("deleted_at")
            .select(["id"])
            .lock_for_update()
            .first_row()
            .await?
            .is_none()
            || tx
                .table("blog_article_revisions")
                .r#where("article_id", "=", article)
                .r#where("review_state", "=", "published")
                .select(["id"])
                .shared_lock()
                .first_row()
                .await?
                .is_none()
        {
            return Ok(false);
        }
        let current = tx
            .table("blog_reactions")
            .r#where("article_id", "=", article)
            .r#where("user_id", "=", user)
            .r#where("kind", "=", kind);
        if !enabled {
            current.delete().await?;
        } else if current.first_row().await?.is_none() {
            tx.table("blog_reactions")
                .insert(
                    Values::new()
                        .set("article_id", article)
                        .set("kind", kind)
                        .set("user_id", user),
                )
                .await?;
        }
        Ok(true)
    })
    .await
}

pub(crate) async fn remove(article: i64) -> DatabaseResult<()> {
    Db::table("blog_reactions")?
        .r#where("article_id", "=", article)
        .delete()
        .await?;
    Ok(())
}
