use crate::{policies, repositories::reports, services::reports::review};
use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{Action, ActionState, Field, FieldType, Operation, Resource};
use serde_json::Value;
pub(super) struct Reports;
const DECISION: &[Field] = &[Field::new("decision", "处理说明")
    .kind(FieldType::Textarea)
    .writable("required|string|max:500")];
const PENALTY: &[Field] = &[
    Field::new("minutes", "期限（分钟）")
        .kind(FieldType::Integer)
        .writable("required|integer|min:1|max:525600"),
    Field::new("reason", "处分理由")
        .kind(FieldType::Textarea)
        .writable("required|string|max:500"),
];
impl Resource for Reports {
    const PATH: &'static str = "forum-reports";
    const ABILITY: &'static str = "forum.report";
    const LABEL: &'static str = "举报处理";
    const DELETABLE: bool = false;
    const TRANSLATIONS: Option<&'static str> = Some("forum::admin.reports");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const SEARCH: &'static [&'static str] = &["reason"];
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("topic_id", "主题编号")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("floor", "楼层（0 为主题）")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("board_id", "举报时版块")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("reporter_id", "举报人")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("author_id", "原作者")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("reason", "举报理由").kind(FieldType::Textarea),
        Field::new("evidence", "举报时正文").kind(FieldType::Textarea),
        Field::new("state", "进度")
            .options(&[
                ("pending", "待受理"),
                ("accepted", "已受理"),
                ("topic_review", "待处置主题"),
                ("reply_review", "待处置回复"),
                ("topic_locked", "已锁帖"),
                ("reply_hidden", "已隐藏回复"),
                ("sanctioned", "已处分"),
                ("dismissed", "已驳回"),
            ])
            .filterable(),
        Field::new("reviewer_id", "处理人")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("decision", "处理说明").kind(FieldType::Textarea),
        Field::new("created_at", "提交时间").sortable(),
        Field::new("resolved_at", "结案时间").sortable(),
    ];
    fn grid() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|f| !matches!(f.name, "evidence" | "decision" | "resolved_at"))
            .collect()
    }
    const ACTIONS: &'static [Action] = &[
        Action {
            name: "mute",
            label: "禁言",
            fields: PENALTY,
            handle: |q, i| Box::pin(crate::services::sanctions::issue(q, i, "mute")),
        },
        Action {
            name: "ban",
            label: "封禁",
            fields: PENALTY,
            handle: |q, i| Box::pin(crate::services::sanctions::issue(q, i, "ban")),
        },
        Action {
            name: "accept",
            label: "受理",
            fields: DECISION,
            handle: |q, i| Box::pin(review(q, i, "accept")),
        },
        Action {
            name: "refer",
            label: "转处置",
            fields: DECISION,
            handle: |q, i| Box::pin(review(q, i, "refer")),
        },
        Action {
            name: "dismiss",
            label: "驳回",
            fields: DECISION,
            handle: |q, i| Box::pin(review(q, i, "dismiss")),
        },
        Action {
            name: "close_topic",
            label: "锁帖结案",
            fields: DECISION,
            handle: |q, i| Box::pin(review(q, i, "close_topic")),
        },
        Action {
            name: "close_reply",
            label: "隐藏回复并结案",
            fields: DECISION,
            handle: |q, i| Box::pin(review(q, i, "close_reply")),
        },
    ];
    const ACTION_STATES: &'static [ActionState] = &[
        ActionState {
            action: "mute",
            field: "state",
            values: &["topic_locked", "reply_hidden"],
        },
        ActionState {
            action: "ban",
            field: "state",
            values: &["topic_locked", "reply_hidden"],
        },
        ActionState {
            action: "accept",
            field: "state",
            values: &["pending"],
        },
        ActionState {
            action: "refer",
            field: "state",
            values: &["accepted"],
        },
        ActionState {
            action: "dismiss",
            field: "state",
            values: &["pending", "accepted", "topic_review", "reply_review"],
        },
        ActionState {
            action: "close_topic",
            field: "state",
            values: &["topic_review"],
        },
        ActionState {
            action: "close_reply",
            field: "state",
            values: &["reply_review"],
        },
    ];
    fn action_abilities(action: &str) -> &'static [&'static str] {
        match action {
            "mute" | "ban" => &["forum.appeal.view_any", "forum.appeal.view"],
            "close_topic" => &[
                "forum.moderation.view_any",
                "forum.moderation.view",
                "forum.moderation.lock",
            ],
            "close_reply" => &[
                "forum.reply.view_any",
                "forum.reply.view",
                "forum.reply.hide",
            ],
            _ => &[],
        }
    }
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        let mut topics = policies::moderated(actor)?.select(["id"]);
        let user = policies::user(actor)?;
        Ok(reports::reports()?
            .where_in_sub("topic_id", &mut topics)?
            .r#where("reporter_id", "<>", user)
            .r#where("author_id", "<>", user))
    }
}
