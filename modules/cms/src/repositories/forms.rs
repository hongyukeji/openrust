use openrust::{
    database::{
        DatabaseResult, Row,
        query::{Builder, Values},
    },
    support::facades::Db,
};

pub(crate) fn owned(owner: i64) -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("cms_forms")?
        .use_write_pdo()
        .r#where("owner_id", "=", owner))
}

// 自己的收件和同部门有效指派取并集，并将 OR 分组后再叠加记录 ID、动作与版本条件。
pub(crate) fn inbox(actor: i64) -> Result<Builder<'static>, openrust::http::HttpError> {
    let mut owners = openrust_admin::organization::same_department(
        Db::table("users")?,
        "id",
        &serde_json::json!(actor),
    )?
    .select(["id"])
    .where_column("users.id", "=", "cms_submissions.owner_id")
    .r#where("cms_submissions.assignee_id", "=", actor);
    Ok(Db::table("cms_submissions")?
        .use_write_pdo()
        .r#where("owner_id", "=", actor)
        .or_where_exists(&mut owners)?
        .group_predicates())
}

pub(crate) async fn live(id: i64, lock: bool) -> DatabaseResult<Option<Row>> {
    let mut query = Db::table("cms_forms")?
        .use_write_pdo()
        .r#where("id", "=", id)
        .r#where("visible", "=", true)
        .where_not_null("definition")
        .select([
            "id",
            "revision",
            "title",
            "owner_id",
            "kind",
            "definition",
            "capacity",
            "deadline",
            "product_id",
        ]);
    if lock {
        query = query.lock_for_update();
    }
    query.first_row().await
}
pub(crate) async fn freeze(id: i64, owner: i64, value: String) -> DatabaseResult<()> {
    owned(owner)?
        .r#where("id", "=", id)
        .update(Values::new().set("definition", value))
        .await?;
    Ok(())
}
pub(crate) async fn insert(values: Values) -> DatabaseResult<()> {
    Db::table("cms_submissions")?.insert(values).await?;
    Ok(())
}

pub(crate) async fn count(id: i64) -> DatabaseResult<u64> {
    Db::table("cms_submissions")?
        .use_write_pdo()
        .r#where("form_id", "=", id)
        .count_column("*")
        .await
}

pub(crate) async fn product(id: i64, owner: i64, lock: bool) -> DatabaseResult<Option<Row>> {
    let mut query = super::reviews::current(
        Db::table("cms_entry_revisions")?
            .use_write_pdo()
            .r#where("review_state", "=", "published")
            .r#where("entry_id", "=", id)
            .r#where("editor_id", "=", owner),
    )
    .select(["snapshot"]);
    if lock {
        query = query.lock_for_update()
    }
    query.first_row().await
}
