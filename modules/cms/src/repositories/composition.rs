use openrust::{
    database::{DatabaseResult, Row},
    support::facades::Db,
};

pub(crate) async fn rows(entry: i64) -> DatabaseResult<Vec<Row>> {
    Db::table("cms_page_blocks")?
        .use_write_pdo()
        .r#where("entry_id", "=", entry)
        .select(["block_kind", "block_input"])
        .order_by("position")
        .get_rows()
        .await
}

// 仅允许无子区块的已发布内容作为来源。单页之间无法形成嵌套引用。
pub(crate) async fn features(owner: i64, ids: &[i64]) -> DatabaseResult<Vec<Row>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut sources = super::entries::owned(owner)?
        .where_null("page_slug")
        .where_in("id", ids.iter().copied().map(Into::into).collect())
        .select(["id"]);
    super::reviews::current(
        Db::table("cms_entry_revisions")?
            .use_write_pdo()
            .r#where("review_state", "=", "published")
            .where_in_sub("entry_id", &mut sources)?,
    )
    .select(["entry_id", "revision", "snapshot"])
    .get_rows()
    .await
}
