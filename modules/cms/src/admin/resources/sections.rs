use openrust::{database::query::Builder, http::HttpError, support::facades::Db};
use openrust_admin::{Field, FieldType, Operation, Resource};
use serde_json::Value;

pub(super) struct Sections;
impl Resource for Sections {
    const PATH: &'static str = "cms-sections";
    const ABILITY: &'static str = "cms.section";
    const LABEL: &'static str = "网站栏目";
    const OWNER_COLUMN: Option<&'static str> = Some("owner_id");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("cms::admin.sections");
    const SEARCH: &'static [&'static str] = &["title"];
    const TREE: Option<openrust_admin::Tree> =
        Some(openrust_admin::Tree::new("cms_sections", "parent_id", "title").sortable("position"));
    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("title", "栏目名称")
            .writable("required|string|max:100")
            .sortable(),
        Field::new("layout", "栏目版式")
            .writable("nullable|string|in:list,cards")
            .options(&[("list", "列表"), ("cards", "卡片")]),
        Field::new("description", "简介").writable("nullable|string|max:500"),
        Field::new("parent_id", "上级栏目")
            .kind(FieldType::Integer)
            .writable("sometimes|integer|min:0"),
    ];
    async fn before_delete(actor: &Value, id: i64) -> Result<(), HttpError> {
        crate::services::relations::check_section(actor, id).await
    }
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(Db::table("cms_sections")?.r#where(
            "owner_id",
            "=",
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        ))
    }
}
