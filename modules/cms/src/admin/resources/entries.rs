use crate::{repositories, services::versions};
use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{
    Block, Change, Field, FieldType, HasMany, Link, Operation, RelationSelect, Resource,
};
use serde_json::Value;

pub(super) struct Entries;
impl Resource for Entries {
    const PATH: &'static str = "cms-entries";
    const ABILITY: &'static str = "cms.entry";
    const LABEL: &'static str = "内容草稿";
    const OWNER_COLUMN: Option<&'static str> = Some("owner_id");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("cms::admin.entries");
    const SEARCH: &'static [&'static str] = &["title"];
    const DELETABLE: bool = false;
    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("title", "标题")
            .writable("required|string|max:160")
            .sortable(),
        Field::new("content", "正文")
            .kind(FieldType::Textarea)
            .writable("required|string|max:100000"),
    ];
    const SELECTS: &'static [RelationSelect] = &[
        RelationSelect::new::<Self>("related_id", "关联内容", "title", Link::BelongsTo)
            .filterable(),
        RelationSelect::new::<super::sections::Sections>(
            "section_id",
            "所属栏目",
            "title",
            Link::BelongsTo,
        )
        .filterable(),
        RelationSelect::new::<super::models::Models>(
            "model_id",
            "内容模型",
            "title",
            Link::BelongsTo,
        )
        .filterable(),
    ];
    const HAS_MANY: &'static [HasMany] = &[HasMany {
        name: "attributes",
        label: "字段值",
        table: "cms_entry_values",
        foreign_key: "entry_id",
        position: "position",
        morph: None,
        max: 100,
        fields: &[
            Field::new("handle", "字段标识").writable("required|string|max:48"),
            Field::new("field_value", "值").writable("required|string|max:4000"),
        ],
    }];
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(repositories::entries::owned(
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        )?)
    }
    async fn before_update_lock(actor: &Value, input: &Value) -> Result<(), HttpError> {
        crate::services::relations::reserve(actor, input).await
    }
    async fn before_save(actor: &Value, id: Option<i64>, input: &Value) -> Result<(), HttpError> {
        versions::check_model(actor, id, input).await?;
        crate::services::relations::validate(actor, id, input).await
    }
    async fn after_write(change: &Change) -> Result<(), HttpError> {
        versions::capture(change).await
    }
    async fn record_blocks(_: &Value, record: &Value) -> Result<Vec<Block>, HttpError> {
        versions::timeline(record).await
    }
}
