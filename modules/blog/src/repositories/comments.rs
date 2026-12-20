use openrust::{
    database::{
        DatabaseResult, Row,
        query::{Builder, Values},
    },
    support::facades::Db,
};

pub(crate) fn all() -> DatabaseResult<Builder<'static>> {
    Db::table("blog_comments")
}

pub(super) fn visible(article: i64) -> DatabaseResult<Builder<'static>> {
    let mut published = super::publications::published()?.select(["article_id"]);
    all()?
        .use_write_connection()
        .r#where("article_id", "=", article)
        .r#where("state", "=", "visible")
        .r#where("hidden_parents", "=", 0_i64)
        .where_in_sub("article_id", &mut published)
}

pub(crate) async fn page(article: i64, offset: u64, limit: u64) -> DatabaseResult<(u64, Vec<Row>)> {
    let count = visible(article)?.count().await?;
    let rows = visible(article)?
        .select([
            "id",
            "author_id",
            "parent_id",
            "thread_path",
            "content",
            "created_at",
        ])
        .order_by("thread_path")
        .offset(offset)
        .limit(limit)
        .get_rows()
        .await?;
    Ok((count, rows))
}

pub(crate) struct Comment<'a> {
    pub article: i64,
    pub author: i64,
    pub parent: Option<i64>,
    pub body: &'a str,
    pub key: &'a str,
}

pub(crate) enum Outcome {
    Saved,
    Missing,
    Conflict,
    TooDeep,
}

pub(crate) async fn post(comment: Comment<'_>) -> DatabaseResult<Outcome> {
    let db = Db::connection(None)?;
    let sqlite = db.get_driver_name() == "sqlite";
    db.transaction(async |tx| {
        if !super::publications::lock_visible(tx, comment.article, sqlite).await? {
            return Ok(Outcome::Missing);
        }
        append(comment).await
    })
    .await
}

// Web 表单和后台回复都加入调用方的事务。路径由服务端主键生成，不能由请求指定。
pub(crate) async fn append(comment: Comment<'_>) -> DatabaseResult<Outcome> {
    let Comment {
        article,
        author,
        parent,
        body,
        key,
    } = comment;
    let path = if let Some(id) = parent {
        let Some(row) = visible(article)?
            .r#where("id", "=", id)
            .lock_for_update()
            .first_row()
            .await?
        else {
            return Ok(Outcome::Missing);
        };
        row.try_get::<String>("thread_path")?
    } else {
        String::new()
    };
    if path.len() >= 256 {
        return Ok(Outcome::TooDeep);
    }
    if let Some(row) = all()?
        .r#where("article_id", "=", article)
        .r#where("author_id", "=", author)
        .r#where("request_id", "=", key)
        .lock_for_update()
        .first_row()
        .await?
    {
        return Ok(
            if row.try_get::<Option<i64>>("parent_id")? == parent
                && row.try_get::<String>("content")? == body
            {
                Outcome::Saved
            } else {
                Outcome::Conflict
            },
        );
    }
    let mut fields = Values::new()
        .set("article_id", article)
        .set("author_id", author)
        .set("thread_path", "")
        .set("request_id", key)
        .set("content", body)
        .set("created_at", openrust::now().timestamp().to_string());
    if let Some(id) = parent {
        fields = fields.set("parent_id", id);
    }
    let id = all()?.insert_get_id(fields, "id").await?;
    all()?
        .r#where("id", "=", id)
        .update(Values::new().set("thread_path", format!("{path}{id:016x}")))
        .await?;
    Ok(Outcome::Saved)
}

pub(crate) async fn descendants(article: i64, path: &str, hide: bool) -> DatabaseResult<()> {
    // 各祖先独立计数，恢复父评论不能越过仍被隐藏的中间节点。
    let branch = all()?
        .r#where("article_id", "=", article)
        .r#where("thread_path", "<>", path)
        .r#where("thread_path", "like", format!("{path}%"));
    if hide {
        branch.increment("hidden_parents", 1_i64).await?;
    } else {
        branch.decrement("hidden_parents", 1_i64).await?;
    }
    Ok(())
}

pub(crate) async fn remove(article: i64) -> DatabaseResult<()> {
    super::reports::remove(article).await?;
    all()?.r#where("article_id", "=", article).delete().await?;
    Ok(())
}

pub(crate) async fn position(article: i64, id: i64) -> DatabaseResult<Option<u64>> {
    let Some(row) = visible(article)?
        .r#where("id", "=", id)
        .select(["thread_path"])
        .first_row()
        .await?
    else {
        return Ok(None);
    };
    Ok(Some(
        visible(article)?
            .r#where("thread_path", "<", row.try_get::<String>("thread_path")?)
            .count()
            .await?,
    ))
}
