use crate::{Field, FieldType, Operation, Resource, Tree};
use openrust::{database::query::Builder, http::HttpError, support::facades::Db};
use serde_json::Value;

/// 宿主 categories 表上的共享多级分类，parent_id 为 0 表示顶级。
pub struct Categories;

impl Resource for Categories {
    const PATH: &'static str = "categories";
    const ABILITY: &'static str = "category";
    const LABEL: &'static str = "分类管理";
    const TRANSLATIONS: Option<&'static str> = Some("admin::categories");
    const SEARCH: &'static [&'static str] = &["name"];
    const TREE: Option<Tree> = Some(Tree::new(Self::PATH, "parent_id", "name"));
    const FIELDS: &'static [Field] = &[
        Field::new("name", "分类名称")
            .writable("required|string|max:80")
            .sortable(),
        Field::new("parent_id", "上级分类")
            .kind(FieldType::Integer)
            .writable("sometimes|integer|min:0"),
        Field::new("description", "说明").writable("required|string|max:500"),
        Field::new("status", "状态")
            .writable("required|string")
            .filterable()
            .options(&[("disabled", "停用"), ("enabled", "启用")])
            .initial_option("enabled"),
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
    ];
    fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(Db::table(Self::PATH)?)
    }
}
