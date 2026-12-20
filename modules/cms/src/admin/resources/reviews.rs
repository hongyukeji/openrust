use crate::{repositories::reviews, services::publication};
use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{Action, ActionState, Block, Field, FieldType, Operation, Resource};
use serde_json::Value;

pub(crate) struct Reviews;
impl Resource for Reviews {
    const PATH: &'static str = "cms-reviews";
    const LABEL: &'static str = "内容审核";
    const ABILITY: &'static str = "cms.review";
    const TRANSLATIONS: Option<&'static str> = Some("cms::admin.reviews");
    const VERSION_COLUMN: Option<&'static str> = Some("review_version");
    const OWNER_COLUMN: Option<&'static str> = Some("editor_id");
    const DELETABLE: bool = false;
    const SEARCH: &'static [&'static str] = &["review_title"];
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer).sortable(),
        Field::new("entry_id", "内容编号")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("review_title", "送审标题").sortable(),
        Field::new("revision", "送审版本").kind(FieldType::Integer),
        Field::new("editor_id", "送审人")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("saved_at", "送审时间").sortable(),
        Field::new("review_version", "审核版本").kind(FieldType::Integer),
        Field::new("review_state", "审核状态")
            .filterable()
            .options(&[
                ("pending", "待审核"),
                ("rejected", "已退回"),
                ("published", "已发布"),
                ("withdrawn", "已撤回"),
                ("archived", "已换版"),
            ]),
        Field::new("review_reason", "退回原因"),
        Field::new("reviewer_id", "审核人").kind(FieldType::Integer),
        Field::new("reviewed_at", "审核时间"),
        Field::new("withdrawn_by", "撤回人").kind(FieldType::Integer),
        Field::new("withdrawn_at", "撤回时间"),
    ];
    const ACTIONS: &'static [Action] = &[
        Action {
            name: "publish",
            label: "审核发布",
            fields: &[],
            handle: |query, input| Box::pin(publication::decide(query, input, true)),
        },
        Action {
            name: "reject",
            label: "退回修改",
            fields: &[Field::new("reason", "退回原因")
                .kind(FieldType::Textarea)
                .writable("required|string|max:500")],
            handle: |query, input| Box::pin(publication::decide(query, input, false)),
        },
        Action {
            name: "withdraw",
            label: "撤回",
            fields: &[],
            handle: |query, input| Box::pin(publication::withdraw(query, input)),
        },
    ];
    const ACTION_STATES: &'static [ActionState] = &[
        ActionState {
            action: "publish",
            field: "review_state",
            values: &["pending"],
        },
        ActionState {
            action: "reject",
            field: "review_state",
            values: &["pending"],
        },
        ActionState {
            action: "withdraw",
            field: "review_state",
            values: &["published"],
        },
    ];
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(reviews::assigned(
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        )?)
    }
    fn grid() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|f| !matches!(f.name, "review_reason" | "withdrawn_at" | "withdrawn_by"))
            .collect()
    }
    async fn record_blocks(actor: &Value, record: &Value) -> Result<Vec<Block>, HttpError> {
        publication::preview(actor, record).await
    }
}
