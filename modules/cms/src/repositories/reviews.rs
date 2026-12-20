use openrust::{
    database::{
        DatabaseResult, Row,
        query::{Builder, Values},
    },
    support::facades::Db,
};

fn history() -> DatabaseResult<Builder<'static>> {
    Db::table("cms_entry_revisions")
}

pub(crate) fn assigned(actor: i64) -> DatabaseResult<Builder<'static>> {
    Ok(history()?
        .where_not_null("review_state")
        .r#where("editor_id", "<>", actor))
}

// 提交时资源动作已经锁住草稿主行，同一篇内容同时只能有一版等待审核。
pub(crate) async fn pending(entry: i64) -> DatabaseResult<bool> {
    Ok(history()?
        .r#where("entry_id", "=", entry)
        .r#where("review_state", "=", "pending")
        .select(["id"])
        .lock_for_update()
        .first_row()
        .await?
        .is_some())
}
pub(crate) async fn submit(entry: i64, actor: i64) -> DatabaseResult<bool> {
    let Some(row) = super::entries::owned(actor)?
        .r#where("id", "=", entry)
        .select(["revision", "title"])
        .first_row()
        .await?
    else {
        return Ok(false);
    };
    Ok(history()?
        .r#where("entry_id", "=", entry)
        .r#where("revision", "=", row.try_get::<i64>("revision")?)
        .where_null("review_state")
        .update(
            Values::new()
                .set("review_state", "pending")
                .set("review_title", row.try_get::<String>("title")?),
        )
        .await?
        == 1)
}
pub(crate) async fn last(entry: i64, through: i64) -> DatabaseResult<Option<Row>> {
    history()?
        .r#where("entry_id", "=", entry)
        .r#where("revision", "<=", through)
        .where_not_null("review_state")
        .select(["revision", "review_state", "review_reason"])
        .order_by_desc("revision")
        .first_row()
        .await
}
fn published(entry: i64) -> DatabaseResult<Builder<'static>> {
    Ok(history()?
        .r#where("review_state", "=", "published")
        .r#where("entry_id", "=", entry))
}
pub(crate) async fn archive(entry: i64) -> DatabaseResult<bool> {
    Ok(published(entry)?
        .update(Values::new().set("review_state", "archived"))
        .await?
        <= 1)
}
pub(crate) async fn visible(entry: i64) -> DatabaseResult<Option<Row>> {
    published(entry)?
        .select(["revision", "snapshot", "reviewed_at"])
        .first_row()
        .await
}
pub(crate) async fn snapshot(actor: i64, id: i64) -> DatabaseResult<Option<Row>> {
    assigned(actor)?
        .r#where("id", "=", id)
        .select(["snapshot"])
        .first_row()
        .await
}
