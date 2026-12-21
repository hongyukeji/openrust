use crate::{repositories, services};
use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{Action, Field, FieldType, Operation, Resource};
use serde_json::Value;

pub(super) struct Themes;

impl Resource for Themes {
    const PATH: &'static str = "cms-themes";
    const LABEL: &'static str = "网站主题";
    const ABILITY: &'static str = "cms.theme";
    const TRANSLATIONS: Option<&'static str> = Some("cms::admin.themes");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const DELETABLE: bool = false;
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("theme", "当前主题").options(&[("journal", "刊物"), ("studio", "工作室")]),
    ];
    const ACTIONS: &'static [Action] = &[Action {
        name: "activate",
        label: "切换主题",
        fields: &[Field::new("theme", "主题")
            .writable("required|string|in:journal,studio")
            .options(&[("journal", "刊物"), ("studio", "工作室")])],
        handle: |query, input| Box::pin(services::themes::activate(query, input)),
    }];
    fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(repositories::themes::site()?)
    }
}
