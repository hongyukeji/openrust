use crate::{repositories::reports, services::reports as moderation};
use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{Action, ActionState, Field, FieldType, Operation, Resource};
use serde_json::Value;

pub(super) struct Reports;
const DECISION: &[Field] = &[Field::new("decision", "处置说明")
    .kind(FieldType::Textarea)
    .writable("required|string|max:500")];

impl Resource for Reports {
    const PATH: &'static str = "blog-comment-reports";
    const ABILITY: &'static str = "blog.report";
    const LABEL: &'static str = "评论举报";
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("blog::admin.reports");
    const DELETABLE: bool = false;
    const SEARCH: &'static [&'static str] = &["reason"];
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("article_id", "文章编号")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("comment_id", "评论编号")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("reporter_id", "举报人")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("author_id", "评论作者")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("reason", "举报理由").kind(FieldType::Textarea),
        Field::new("state", "状态")
            .options(&[
                ("pending", "待处置"),
                ("upheld", "已采纳"),
                ("dismissed", "已驳回"),
            ])
            .filterable(),
        Field::new("reviewer_id", "处置人").kind(FieldType::Integer),
        Field::new("decision", "处置说明"),
        Field::new("created_at", "举报时间").sortable(),
        Field::new("resolved_at", "结案时间").sortable(),
    ];
    fn grid() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|field| !matches!(field.name, "decision" | "resolved_at" | "reviewer_id"))
            .collect()
    }
    const ACTIONS: &'static [Action] = &[
        Action {
            name: "uphold",
            label: "采纳并隐藏",
            fields: DECISION,
            handle: |q, i| Box::pin(moderation::resolve(q, i, true)),
        },
        Action {
            name: "dismiss",
            label: "驳回举报",
            fields: DECISION,
            handle: |q, i| Box::pin(moderation::resolve(q, i, false)),
        },
    ];
    const ACTION_STATES: &'static [ActionState] = &[
        ActionState {
            action: "uphold",
            field: "state",
            values: &["pending"],
        },
        ActionState {
            action: "dismiss",
            field: "state",
            values: &["pending"],
        },
    ];
    fn action_abilities(action: &str) -> &'static [&'static str] {
        match action {
            "uphold" => &[
                "blog.comment.view_any",
                "blog.comment.view",
                "blog.comment.hide",
            ],
            _ => &["blog.comment.view_any", "blog.comment.view"],
        }
    }
    const BLOCK_ABILITIES: &'static [&'static str] =
        &["blog.comment.view_any", "blog.comment.view"];
    async fn record_blocks(
        _: &Value,
        record: &Value,
    ) -> Result<Vec<openrust_admin::Block>, HttpError> {
        let id = record["comment_id"].as_i64().ok_or(HttpError::NotFound)?;
        let row = crate::repositories::comments::all()?
            .use_write_connection()
            .r#where("id", "=", id)
            .select(["content"])
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        Ok(vec![openrust_admin::Block::Text {
            title: format!("#{id}"),
            body: row.try_get("content")?,
        }])
    }
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        let id = actor.as_i64().ok_or_else(|| openrust::abort(403))?;
        Ok(reports::reports()?
            .r#where("reporter_id", "<>", id)
            .r#where("author_id", "<>", id))
    }
}
