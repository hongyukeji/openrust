use openrust::{
    database::query::{Builder, Values},
    http::HttpError,
};
use openrust_admin::{Field, FieldType, Link, Operation, RelationSelect, Resource, Tree};
use serde_json::Value;

// 共用结构和表，分开授权。区域来自资源本身，不接受请求传入。
pub(super) struct Navigation<const HEADER: bool>;
impl<const HEADER: bool> Navigation<HEADER> {
    const AREA: &'static str = if HEADER { "header" } else { "footer" };
}

impl<const HEADER: bool> Resource for Navigation<HEADER> {
    const PATH: &'static str = if HEADER { "cms-header" } else { "cms-footer" };
    const ABILITY: &'static str = if HEADER { "cms.header" } else { "cms.footer" };
    const LABEL: &'static str = if HEADER {
        "页头导航"
    } else {
        "页脚导航"
    };
    const TRANSLATIONS: Option<&'static str> = Some(if HEADER {
        "cms::admin.header"
    } else {
        "cms::admin.footer"
    });
    const OWNER_COLUMN: Option<&'static str> = Some("owner_id");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const SEARCH: &'static [&'static str] = &["title"];
    const TREE: Option<Tree> =
        Some(Tree::new("cms_navigation", "parent_id", "title").sortable("position"));
    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("title", "导航文字").writable("required|string|max:100"),
        Field::new("parent_id", "上级导航")
            .kind(FieldType::Integer)
            .writable("sometimes|integer|min:0"),
        Field::new("visible", "在网站显示")
            .kind(FieldType::Boolean)
            .writable("required|boolean"),
    ];
    const SELECTS: &'static [RelationSelect] = &[RelationSelect::new::<super::Entries>(
        "entry_id",
        "目标内容",
        "title",
        Link::BelongsTo,
    )];
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(crate::repositories::navigation::area(
            Self::AREA,
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        )?)
    }
    async fn before_save(actor: &Value, _: Option<i64>, input: &Value) -> Result<(), HttpError> {
        crate::services::navigation::check_target(actor, input).await
    }
    fn creating(_: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values.set("area", Self::AREA))
    }
}
