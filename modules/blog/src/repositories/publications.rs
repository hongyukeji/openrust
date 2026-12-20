use openrust::{
    database::{
        DatabaseResult, Row,
        query::{Builder, Record, Values},
    },
    support::facades::Db,
};

// 公开入口只投影公开修订。草稿、审核意见和用户主键不随记录下发。
pub(super) fn published() -> DatabaseResult<Builder<'static>> {
    let mut visible = Db::table("blog_articles")?
        .select(["id"])
        .where_null("deleted_at");
    // 撤稿完成后，列表、总数和详情均不能继续从延迟的副本读取旧版本。
    Db::table("blog_article_revisions")?
        .use_write_connection()
        .r#where("review_state", "=", "published")
        .where_in_sub("article_id", &mut visible)
}
pub(crate) async fn exists(article: i64) -> DatabaseResult<bool> {
    published()?
        .r#where("article_id", "=", article)
        .exists()
        .await
}

fn matching(search: &str, bookmarks: Option<i64>) -> DatabaseResult<Builder<'static>> {
    let mut query = published()?;
    if let Some(user) = bookmarks {
        let mut saved = super::reactions::bookmarks(user)?;
        query = query.where_in_sub("article_id", &mut saved)?;
    }
    if search.is_empty() {
        return Ok(query);
    }
    // 绑定字面子串。三个数据库共用显式转义符，括号保证正文命中也受发布范围限制。
    let pattern = format!(
        "%{}%",
        search
            .replace('!', "!!")
            .replace('%', "!%")
            .replace('_', "!_")
    );
    Ok(query.where_raw(
        "(lower(title) like lower(?) escape '!' or lower(summary) like lower(?) escape '!' or lower(content) like lower(?) escape '!')",
        vec![pattern.clone().into(),pattern.clone().into(),pattern.into()],
    ))
}

pub(crate) async fn page(
    search: &str,
    bookmarks: Option<i64>,
    offset: u64,
    limit: u64,
) -> DatabaseResult<Vec<Row>> {
    matching(search, bookmarks)?
        .select([
            "article_id",
            "title",
            "summary",
            "review_labels",
            "reviewed_at",
        ])
        .order_by_desc("reviewed_at")
        .order_by_desc("id")
        .offset(offset)
        .limit(limit)
        .get_rows()
        .await
}

pub(crate) async fn detail(article: i64) -> DatabaseResult<Option<Row>> {
    published()?
        .r#where("article_id", "=", article)
        .select([
            "article_id",
            "title",
            "summary",
            "review_labels",
            "content",
            "reviewed_at",
        ])
        .first_row()
        .await
}

pub(crate) async fn archive(article: i64) -> DatabaseResult<u64> {
    // 发布动作已经锁定待审修订。同一篇文章在待审期间不能编辑或再次提交。
    Db::table("blog_article_revisions")?
        .r#where("article_id", "=", article)
        .r#where("review_state", "=", "published")
        .increment_with(
            "review_version",
            1_i64,
            Record::from([("review_state".into(), "archived".into())]),
        )
        .await
}

pub(crate) async fn count(search: &str, bookmarks: Option<i64>) -> DatabaseResult<u64> {
    matching(search, bookmarks)?.count().await
}

// 每轮按主键推进，撤权或版本冲突的预约不能阻挡后面的稿件。
pub(crate) async fn due(at: &str, after: i64) -> DatabaseResult<Vec<Row>> {
    Db::table("blog_article_revisions")?
        .select(["id", "review_version", "publication_context"])
        .r#where("review_state", "=", "scheduled")
        .r#where("publish_at", "<=", at)
        .r#where("id", ">", after)
        .order_by("id")
        .limit(100)
        .get_rows()
        .await
}

pub(crate) async fn still_scheduled(id: i64, version: i64) -> DatabaseResult<bool> {
    Db::table("blog_article_revisions")?
        .r#where("id", "=", id)
        .r#where("review_version", "=", version)
        .r#where("review_state", "=", "scheduled")
        .exists()
        .await
}

pub(crate) async fn outcome(id: i64) -> DatabaseResult<Option<Row>> {
    Db::table("blog_article_revisions")?
        .select(["editor_id", "article_id", "revision"])
        .r#where("id", "=", id)
        .first_row()
        .await
}

pub(super) async fn lock_visible(
    tx: &mut openrust::database::Transaction,
    article: i64,
    sqlite: bool,
) -> DatabaseResult<bool> {
    // 与发布和删除共用业务行锁。SQLite 在首次读取前先取得写事务。
    if sqlite {
        tx.table("blog_articles")
            .where_raw("1 = 0", vec![])
            .update(Values::new().set("id", article))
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
    {
        return Ok(false);
    }
    Ok(tx
        .table("blog_article_revisions")
        .r#where("article_id", "=", article)
        .r#where("review_state", "=", "published")
        .select(["id"])
        .shared_lock()
        .first_row()
        .await?
        .is_some())
}

pub(crate) async fn visible_ids(ids: Vec<i64>) -> DatabaseResult<Vec<i64>> {
    published()?
        .where_in("article_id", ids.into_iter().map(Into::into).collect())
        .select(["article_id"])
        .get_rows()
        .await?
        .into_iter()
        .map(|row| row.try_get("article_id"))
        .collect()
}

pub(crate) async fn sitemap(offset: u64, limit: u64) -> DatabaseResult<Vec<Row>> {
    published()?
        .select(["article_id", "reviewed_at"])
        .order_by("article_id")
        .offset(offset)
        .limit(limit)
        .get_rows()
        .await
}
