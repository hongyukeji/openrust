use openrust::{
    database::{
        DatabaseResult, Row,
        query::{Builder, Conditions},
    },
    support::facades::Db,
};
pub(crate) fn owned(owner: i64) -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("cms_placements")?
        .use_write_pdo()
        .r#where("owner_id", "=", owner))
}
pub(crate) async fn images(id: i64) -> DatabaseResult<Vec<Row>> {
    Db::table("cms_banners")?
        .use_write_pdo()
        .r#where("placement_id", "=", id)
        .select(["image_id"])
        .order_by("position")
        .get_rows()
        .await
}
fn slots() -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("cms_placements")?.use_write_pdo().left_join(
        "cms_banners",
        Conditions::default().where_column("cms_placements.id", "=", "cms_banners.placement_id"),
    ))
}
pub(crate) async fn banners(owner: i64, handles: &[String]) -> DatabaseResult<Vec<Row>> {
    if handles.is_empty() {
        return Ok(Vec::new());
    }
    slots()?
        .r#where("owner_id", "=", owner)
        .where_in("handle", handles.iter().cloned().map(Into::into).collect())
        .select([
            "cms_placements.id",
            "handle",
            "title",
            "revision",
            "visible",
            "image_id",
            "alt_text",
            "destination",
            "starts_at",
            "ends_at",
        ])
        .order_by("cms_placements.id")
        .order_by("position")
        .get_rows()
        .await
}
pub(crate) async fn active(
    id: i64,
    revision: i64,
    image: i64,
    at: &str,
) -> DatabaseResult<Option<Row>> {
    slots()?
        .r#where("cms_placements.id", "=", id)
        .r#where("revision", "=", revision)
        .r#where("image_id", "=", image)
        .r#where("visible", "=", true)
        .r#where("starts_at", "<=", at)
        .r#where("ends_at", ">", at)
        .select(["owner_id"])
        .first_row()
        .await
}
