use openrust::{
    database::{
        DatabaseResult, Row,
        query::{Builder, Values},
    },
    support::facades::Db,
};

pub(crate) fn owned(owner: i64) -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("cms_entries")?.r#where("owner_id", "=", owner))
}

pub(crate) async fn attributes(entry: i64) -> DatabaseResult<Vec<Row>> {
    Db::table("cms_entry_values")?
        .r#where("entry_id", "=", entry)
        .select(["handle", "field_value"])
        .order_by("position")
        .get_rows()
        .await
}

pub(crate) async fn append(values: Values) -> DatabaseResult<()> {
    Db::table("cms_entry_revisions")?.insert(values).await?;
    Ok(())
}

pub(crate) async fn revision(entry: i64, revision: i64) -> DatabaseResult<Option<Row>> {
    Db::table("cms_entry_revisions")?
        .r#where("entry_id", "=", entry)
        .r#where("revision", "=", revision)
        .select(["snapshot"])
        .first_row()
        .await
}

pub(crate) async fn recent(entry: i64, through: i64) -> DatabaseResult<Vec<Row>> {
    Db::table("cms_entry_revisions")?
        .r#where("entry_id", "=", entry)
        .r#where("revision", "<=", through)
        .select(["revision", "model_revision", "saved_at", "restored_from"])
        .order_by_desc("revision")
        .limit(20)
        .get_rows()
        .await
}

// 同一作者的草稿不能物理删除，最早的草稿可以作为修改关联顺序的稳定锁点。
pub(crate) async fn lock_links(owner: i64) -> DatabaseResult<()> {
    owned(owner)?
        .select(["id"])
        .order_by("id")
        .lock_for_update()
        .first_row()
        .await?;
    Ok(())
}

pub(crate) async fn links(owner: i64) -> DatabaseResult<Vec<Row>> {
    owned(owner)?
        .select(["id", "related_id"])
        .where_not_null("related_id")
        .get_rows()
        .await
}

pub(crate) async fn in_section(owner: i64, id: i64) -> DatabaseResult<bool> {
    owned(owner)?.r#where("section_id", "=", id).exists().await
}

pub(crate) async fn previous(
    owner: i64,
    entry: i64,
    revision: i64,
) -> DatabaseResult<Option<String>> {
    let mut allowed = owned(owner)?
        .r#where("id", "=", entry)
        .r#where("revision", ">", revision)
        .select(["id"]);
    Db::table("cms_entry_revisions")?
        .where_in_sub("entry_id", &mut allowed)?
        .r#where("revision", "=", revision)
        .select(["snapshot"])
        .first_row()
        .await?
        .map(|row| row.try_get::<String>("snapshot"))
        .transpose()
}

// 同一个查询检查归属与当前版本。改稿后旧链接立即失效。
pub(crate) async fn preview(owner: i64, entry: i64, revision: i64) -> DatabaseResult<Option<Row>> {
    let mut ids = owned(owner)?
        .where_not_null("page_slug")
        .r#where("id", "=", entry)
        .r#where("revision", "=", revision)
        .select(["id"]);
    Db::table("cms_entry_revisions")?
        .use_write_pdo()
        .where_in_sub("entry_id", &mut ids)?
        .r#where("editor_id", "=", owner)
        .r#where("revision", "=", revision)
        .select(["entry_id", "editor_id", "revision", "snapshot"])
        .first_row()
        .await
}
