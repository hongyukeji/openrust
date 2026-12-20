use openrust::{
    database::{DatabaseResult, Row, query::Builder},
    support::facades::Db,
};

pub(crate) fn area(name: &str, owner: i64) -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("cms_navigation")?
        .r#where("area", "=", name)
        .r#where("owner_id", "=", owner))
}

pub(crate) async fn nodes() -> DatabaseResult<Vec<Row>> {
    Db::table("cms_navigation")?
        .use_write_pdo()
        .r#where("visible", "=", true)
        .select(["id", "owner_id", "parent_id", "entry_id", "title", "area"])
        .order_by("position")
        .order_by("id")
        .get_rows()
        .await
}

fn approved() -> DatabaseResult<Builder<'static>> {
    Ok(
        super::reviews::current(Db::table("cms_entry_revisions")?.r#where(
            "review_state",
            "=",
            "published",
        ))
        .select(["entry_id"]),
    )
}

pub(crate) async fn available(owner: i64, id: i64) -> DatabaseResult<bool> {
    super::entries::owned(owner)?
        .use_write_pdo()
        .r#where("id", "=", id)
        .where_in_sub("id", &mut approved()?)?
        .exists()
        .await
}

pub(crate) async fn targets() -> DatabaseResult<Vec<Row>> {
    let mut ids = Db::table("cms_navigation")?
        .r#where("visible", "=", true)
        .where_not_null("entry_id")
        .select(["entry_id"]);
    let mut approved = approved()?.where_in_sub("entry_id", &mut ids)?;
    Db::table("cms_entries")?
        .use_write_pdo()
        .where_in_sub("id", &mut approved)?
        .select(["id", "owner_id", "page_slug"])
        .get_rows()
        .await
}
