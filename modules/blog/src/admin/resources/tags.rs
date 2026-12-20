use crate::{repositories::tags, services::tags as management};
use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{Action, Block, Field, FieldType, Operation, Resource};
use serde_json::Value;

pub struct Tags;
impl Resource for Tags {
    const PATH: &'static str = "blog-tags";
    const ABILITY: &'static str = "blog.tag";
    const LABEL: &'static str = "博客标签";
    const OWNER_COLUMN: Option<&'static str> = Some("author_id");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("blog::admin.tags");
    const SEARCH: &'static [&'static str] = &["name"];

    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("name", "名称")
            .writable("required|string|max:80")
            .sortable(),
        Field::new("slug", "标识").writable("nullable|string|max:80|regex:/^[a-z0-9_-]+$/"),
        Field::new("description", "说明").writable("nullable|string|max:500"),
        Field::new("status", "状态")
            .options(&[("active", "启用"), ("disabled", "停用")])
            .filterable()
            .writable("sometimes|required|string|in:active,disabled"),
    ];
    const BLOCK_ABILITIES: &'static [&'static str] =
        &["blog.article.view_any", "blog.article.view"];
    const ACTIONS: &'static [Action] = &[Action {
        name: "merge",
        label: "合并标签",
        fields: &[
            Field::new("target_id", "目标标签编号")
                .kind(FieldType::Integer)
                .writable("required|integer|min:1"),
            Field::new("target_revision", "目标标签版本")
                .kind(FieldType::Integer)
                .writable("required|integer|min:1"),
        ],
        handle: |query, input| Box::pin(management::merge(query, input)),
    }];
    const ACTION_STATES: &'static [openrust_admin::ActionState] = &[openrust_admin::ActionState {
        action: "merge",
        field: "status",
        values: &["active"],
    }];
    const EDIT_ACTIONS: &'static [&'static str] = &["merge"];
    fn action_abilities(_: &str) -> &'static [&'static str] {
        &[
            "blog.tag.view",
            "blog.tag.view_any",
            "blog.article.view_any",
            "blog.article.view",
            "blog.article.update",
        ]
    }
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        tags::owned(actor)
    }
    fn selectable(query: Builder<'static>) -> Builder<'static> {
        query.r#where("status", "=", "active")
    }
    async fn before_save(actor: &Value, id: Option<i64>, input: &Value) -> Result<(), HttpError> {
        management::validate(actor, id, input).await
    }
    async fn before_delete(_: &Value, id: i64) -> Result<(), HttpError> {
        management::ensure_unused(id).await
    }
    async fn record_block_page(
        actor: &Value,
        record: &Value,
        cursor: Option<openrust::pagination::Cursor>,
    ) -> Result<(Vec<Block>, Option<String>), HttpError> {
        management::references(actor, record, cursor).await
    }
}
