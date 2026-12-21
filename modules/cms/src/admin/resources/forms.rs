use crate::{repositories::forms, services::forms as service};
use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{
    Action, ActionState, Block, Change, Field, FieldType, Link, Operation, RelationSelect, Resource,
};
use serde_json::Value;

pub(super) struct Forms;
impl Resource for Forms {
    const PATH: &'static str = "cms-forms";
    const ABILITY: &'static str = "cms.form";
    const LABEL: &'static str = "访客表单";
    const OWNER_COLUMN: Option<&'static str> = Some("owner_id");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("cms::admin.forms");
    const SEARCH: &'static [&'static str] = &["title"];
    const DELETABLE: bool = false;
    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("title", "表单名称").writable("required|string|max:160"),
        Field::new("kind", "用途")
            .writable("required|string|in:message,custom,signup,inquiry")
            .options(&[
                ("message", "在线留言"),
                ("custom", "自定义"),
                ("signup", "报名"),
                ("inquiry", "产品咨询"),
            ]),
        Field::new("capacity", "报名名额")
            .kind(FieldType::Integer)
            .writable("nullable|integer|min:1|max:1000000"),
        Field::new("deadline", "报名截止")
            .kind(FieldType::UtcDateTime)
            .writable("nullable|string|max:20"),
        Field::new("product_id", "咨询产品编号")
            .kind(FieldType::Integer)
            .writable("nullable|integer|min:1"),
        Field::new("visible", "开放提交")
            .kind(FieldType::Boolean)
            .writable("required|boolean"),
    ];
    const SELECTS: &'static [RelationSelect] = &[RelationSelect::new::<super::models::Models>(
        "model_id",
        "内容模型",
        "title",
        Link::BelongsTo,
    )
    .filterable()];
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(forms::owned(service::actor_id(actor)?)?)
    }
    async fn before_save(actor: &Value, id: Option<i64>, input: &Value) -> Result<(), HttpError> {
        service::check_kind(actor, id, input).await
    }
    async fn after_write(
        change: &Change,
        _tx: &mut openrust::database::Transaction,
    ) -> Result<(), HttpError> {
        service::publish(change).await
    }
}

pub(super) struct Submissions;
impl Resource for Submissions {
    const PATH: &'static str = "cms-submissions";
    const ABILITY: &'static str = "cms.submission";
    const LABEL: &'static str = "表单收件箱";
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const ACTIONS: &'static [Action] = &[Action {
        name: "assign",
        label: "分派咨询",
        fields: &[Field::new("assignee_id", "同部门客服编号")
            .kind(FieldType::Integer)
            .writable("required|integer|min:1")],
        handle: |query, input| Box::pin(service::assign(query, input)),
    }];
    const ACTION_STATES: &'static [ActionState] = &[ActionState {
        action: "assign",
        field: "kind",
        values: &["inquiry"],
    }];
    const TRANSLATIONS: Option<&'static str> = Some("cms::admin.submissions");
    const DELETABLE: bool = false;
    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("assignee_id", "负责人编号").kind(FieldType::Integer),
        Field::new("product_id", "产品编号").kind(FieldType::Integer),
        Field::new("form_id", "表单编号").kind(FieldType::Integer),
        Field::new("form_revision", "提交版本").kind(FieldType::Integer),
        Field::new("title", "表单名称"),
        Field::new("kind", "用途"),
        Field::new("submitted_at", "提交时间")
            .kind(FieldType::UtcDateTime)
            .sortable(),
    ];
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        forms::inbox(service::actor_id(actor)?)
    }
    async fn record_blocks(actor: &Value, record: &Value) -> Result<Vec<Block>, HttpError> {
        service::answers(service::actor_id(actor)?, record).await
    }
}
