use openrust::{
    database::query::{Builder, Values},
    http::HttpError,
    support::facades::Db,
};
use openrust_admin::{Field, FieldType, FormLayout, FormSection, Operation, Resource};
use serde_json::Value;

pub(super) struct Topics;

impl Resource for Topics {
    const OWNER_SCOPES: &'static [openrust_admin::organization::OwnerScope] =
        &[openrust_admin::organization::SHARED_GROUP];
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const OWNER_COLUMN: Option<&'static str> = Some("author_id");
    const BELONGS_TO: &'static [openrust_admin::BelongsTo] = &[openrust_admin::BelongsTo {
        field: "author",
        foreign_key: "author_id",
        display: "name",
        scope: |actor| {
            Ok(Db::table("users")?.r#where(
                "id",
                "=",
                actor.as_i64().ok_or_else(|| openrust::abort(403))?,
            ))
        },
    }];
    const PATH: &'static str = "forum-topics";
    const LABEL: &'static str = "论坛主题";
    const ABILITY: &'static str = "forum.topic";
    const TRANSLATIONS: Option<&'static str> = Some("forum::admin.topics");
    const SEARCH: &'static [&'static str] = &["title"];
    const DASHBOARD_COUNT: bool = true;
    const INLINE_EDIT: &'static [&'static str] = &["kind"];
    const EXPORT: bool = true;
    const DICTIONARIES: &'static [(&'static str, &'static str)] = &[("kind", "forum_kind")];
    const CREATE_LAYOUT: FormLayout = FormLayout::Dividers;
    const FORM_SECTIONS: &'static [FormSection] =
        &[FormSection::new("basics", "主题信息", &["title", "kind"]).columns(2)];
    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("author", "作者"),
        Field::new("title", "标题")
            .writable("required|string|max:160")
            .sortable(),
        Field::new("kind", "类型")
            .writable("required|string")
            .filterable()
            .options(&[("question", "提问"), ("discussion", "讨论")]),
        Field::new("content", "正文")
            .kind(FieldType::Textarea)
            .writable("required|string|max:20000"),
    ];
    fn grid() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|f| f.name != "content")
            .collect()
    }
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(Db::table("forum_topics")?.r#where(
            "author_id",
            "=",
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        ))
    }
    fn creating(actor: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values.set(
            "author_id",
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        ))
    }
}
