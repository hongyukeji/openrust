use openrust::{
    database::{DatabaseResult, Row, query::Builder},
    support::facades::Db,
};

pub(crate) fn owned(owner: i64) -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("cms_models")?.r#where("owner_id", "=", owner))
}

pub(crate) async fn fields(model: i64) -> DatabaseResult<Vec<Row>> {
    Db::table("cms_model_fields")?
        .r#where("model_id", "=", model)
        .select([
            "id",
            "handle",
            "kind",
            "extension",
            "label",
            "is_required",
            "max_length",
            "required_with",
        ])
        .order_by("position")
        .lock_for_update()
        .get_rows()
        .await
}
