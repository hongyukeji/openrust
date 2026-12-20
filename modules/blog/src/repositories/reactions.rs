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
        if !super::publications::lock_visible(tx, article, sqlite).await? {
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
