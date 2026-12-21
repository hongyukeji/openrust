use crate::{repositories::delivery, services::delivery as ads};
use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{
    Change, Field, FieldType, HasMany, MediaKind, Operation, RelationSelect, Resource,
};
use serde_json::Value;

pub(crate) struct Placements;
impl Resource for Placements {
    const PATH: &'static str = "cms-placements";
    const ABILITY: &'static str = "cms.placement";
    const LABEL: &'static str = "广告位";
    const OWNER_COLUMN: Option<&'static str> = Some("owner_id");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("cms::admin.placements");
    const SEARCH: &'static [&'static str] = &["handle", "title"];
    const DELETABLE: bool = false;
    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("handle", "广告位标识").writable("required|string|max:48"),
        Field::new("title", "广告位名称").writable("required|string|max:100"),
        Field::new("visible", "允许投放")
            .kind(FieldType::Boolean)
            .writable("required|boolean"),
    ];
    const SELECTS: &'static [RelationSelect] = &[RelationSelect::media(
        "image_ids",
        "授权公开的图片",
        MediaKind::Image,
        10,
    )];
    const HAS_MANY: &'static [HasMany] = &[HasMany {
        name: "banners",
        label: "横幅",
        table: "cms_banners",
        foreign_key: "placement_id",
        position: "position",
        morph: None,
        max: 10,
        fields: &[
            Field::new("image_id", "已选图片编号")
                .kind(FieldType::Integer)
                .writable("required|integer|min:1"),
            Field::new("alt_text", "替代文字").writable("required|string|max:160"),
            Field::new("destination", "目标地址").writable("required|string|max:500"),
            Field::new("starts_at", "开始时间 UTC").writable("required|string|max:20"),
            Field::new("ends_at", "结束时间 UTC").writable("required|string|max:20"),
        ],
    }];
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(delivery::owned(
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        )?)
    }
    fn insert_error(error: openrust::database::DatabaseError) -> HttpError {
        if error.is_unique_violation() {
            openrust::abort(409).into()
        } else {
            error.into()
        }
    }
    async fn before_save(actor: &Value, id: Option<i64>, input: &Value) -> Result<(), HttpError> {
        ads::validate(
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
            id,
            input,
        )
        .await
    }
    async fn after_write(
        change: &Change,
        _tx: &mut openrust::database::Transaction,
    ) -> Result<(), HttpError> {
        ads::sync(change).await
    }
}
