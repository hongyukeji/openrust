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

pub(crate) async fn recent(entry: i64, through: i64) -> DatabaseResult<Vec<Row>> {
    Db::table("cms_entry_revisions")?
        .r#where("entry_id", "=", entry)
        .r#where("revision", "<=", through)
        .select(["revision", "model_revision", "saved_at"])
        .order_by_desc("revision")
        .limit(20)
        .get_rows()
        .await
}
