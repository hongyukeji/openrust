use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{Action, ActionState, Field, FieldType, Operation, Resource};
use serde_json::Value;

pub(crate) struct Replies;
impl Resource for Replies {
    const PATH: &'static str = "forum-replies";
    const ABILITY: &'static str = "forum.reply";
    const LABEL: &'static str = "回复管理";
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("forum::admin.replies");
    const SEARCH: &'static [&'static str] = &["content"];
    const DELETABLE: bool = false;
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("topic_id", "主题编号")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("floor", "楼层")
            .kind(FieldType::Integer)
            .sortable(),
        Field::new("author_id", "作者编号")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("quoted_floor", "引用楼层").kind(FieldType::Integer),
        Field::new("state", "状态")
            .options(&[
                ("visible", "可见"),
                ("hidden", "隐藏"),
                ("pending", "待审核"),
                ("rejected", "已拒绝"),
            ])
            .filterable(),
        super::moderation::SCREENING,
        Field::new("content", "正文").kind(FieldType::Textarea),
        Field::new("created_at", "回复时间").sortable(),
    ];
    const ACTIONS: &'static [Action] = &[
        Action {
            name: "approve",
            label: "审核通过",
            fields: &[],
            handle: |q, i| Box::pin(crate::services::replies::moderate(q, i, "visible")),
        },
        Action {
            name: "reject",
            label: "拒绝发布",
            fields: &[],
            handle: |q, i| Box::pin(crate::services::replies::moderate(q, i, "rejected")),
        },
        Action {
            name: "hide",
            label: "隐藏",
            fields: &[],
            handle: |q, i| Box::pin(crate::services::replies::moderate(q, i, "hidden")),
        },
        Action {
            name: "show_reply",
            label: "恢复显示",
            fields: &[],
            handle: |q, i| Box::pin(crate::services::replies::moderate(q, i, "visible")),
        },
    ];
    const BULK_ACTIONS: &'static [&'static str] = &["hide", "show_reply", "approve", "reject"];
    const QUEUED_ACTIONS: &'static [&'static str] = &["approve", "reject"];
    const ACTION_STATES: &'static [ActionState] = &[
        ActionState {
            action: "approve",
            field: "state",
            values: &["pending"],
        },
        ActionState {
            action: "reject",
            field: "state",
            values: &["pending"],
        },
        ActionState {
            action: "hide",
            field: "state",
            values: &["visible"],
        },
        ActionState {
            action: "show_reply",
            field: "state",
            values: &["hidden"],
        },
    ];
    async fn record_blocks(
        _: &Value,
        record: &Value,
    ) -> Result<Vec<openrust_admin::Block>, HttpError> {
        let id = record["id"].as_i64().ok_or(HttpError::NotFound)?;
        let history = crate::repositories::replies::history(id)?
            .order_by_desc("revision")
            .limit(10)
            .get_rows()
            .await?;
        if history.is_empty() {
            return Ok(Vec::new());
        }
        let mut items = Vec::new();
        for row in history {
            items.push((
                format!(
                    "v{} · #{} · {}",
                    row.try_get::<i64>("revision")?,
                    row.try_get::<i64>("editor_id")?,
                    row.try_get::<String>("edited_at")?
                ),
                row.try_get::<String>("content")?,
            ));
        }
        let title = openrust::support::facades::Lang::get(
            "forum::admin.replies.history",
            &Default::default(),
            None,
        )?;
        Ok(vec![openrust_admin::Block::Timeline { title, items }])
    }
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        crate::policies::moderated_replies(actor)
    }
}
