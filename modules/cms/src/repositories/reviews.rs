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
        .where_in("review_state", vec!["pending".into(), "scheduled".into()])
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
// 先限定可见区间再排序、分页，栏目、详情与公开 API 共用同一 UTC 边界。
pub(super) fn current(query: Builder<'static>) -> Builder<'static> {
    let now = openrust::now().timestamp().as_second();
    query.where_nested(|window| {
        window
            .where_nested(|plain| plain.where_null("opens_at").where_null("closes_at"))
            .or_where_nested(|active| {
                active
                    .r#where("opens_at", "<=", now)
                    .r#where("closes_at", ">", now)
            })
    })
}

pub(crate) async fn visible(entry: i64) -> DatabaseResult<Option<Row>> {
    current(published(entry)?)
        .select(["editor_id", "revision", "snapshot", "reviewed_at"])
        .first_row()
        .await
}
pub(crate) async fn snapshot(actor: i64, id: i64) -> DatabaseResult<Option<Row>> {
    assigned(actor)?
        .r#where("id", "=", id)
        .select(["snapshot", "editor_id"])
        .first_row()
        .await
}

pub(crate) async fn outcome(id: i64) -> DatabaseResult<Option<Row>> {
    history()?
        .r#where("id", "=", id)
        .select(["editor_id", "entry_id", "revision"])
        .first_row()
        .await
}

fn scheduled(at: &str) -> DatabaseResult<Builder<'static>> {
    Ok(history()?
        .r#where("review_state", "=", "scheduled")
        .r#where("publish_at", "<=", at))
}

pub(crate) async fn due(at: &str, after: i64) -> DatabaseResult<Vec<Row>> {
    scheduled(at)?
        .select(["id", "review_version"])
        .r#where("id", ">", after)
        .order_by("id")
        .limit(100)
        .get_rows()
        .await
}

pub(crate) async fn context(id: i64, version: i64, at: &str) -> DatabaseResult<Option<Row>> {
    scheduled(at)?
        .r#where("id", "=", id)
        .r#where("review_version", "=", version)
        .select(["publication_context"])
        .first_row()
        .await
}
