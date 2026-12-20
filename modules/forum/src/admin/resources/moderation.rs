use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{Action, ActionState, Field, FieldType, Operation, Resource};
use serde_json::Value;
pub(super) struct Moderation;
pub(super) const DESTINATION: &[Field] = &[Field::new("board_id", "目标版块编号")
    .kind(FieldType::Integer)
    .writable("required|integer|min:1")];
const SWITCH: &[Field] = &[Field::new("enabled", "启用")
    .kind(FieldType::Boolean)
    .writable("required|boolean")];
pub(super) const STATE: Field = Field::new("state", "状态").filterable().options(&[
    ("draft", "草稿"),
    ("pending", "待审核"),
    ("rejected", "已拒绝"),
    ("merged", "已合并"),
    ("open", "讨论中"),
    ("locked", "已锁定"),
]);
pub(super) const SCREENING: Field = Field::new("screening", "机审建议").options(&[
    ("allow", "建议通过"),
    ("review", "需复核"),
    ("block", "建议拒绝"),
]);
impl Resource for Moderation {
    const PATH: &'static str = "forum-moderation";
    const ABILITY: &'static str = "forum.moderation";
    const LABEL: &'static str = "版主工作台";
    const DELETABLE: bool = false;
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("forum::admin.moderation");
    const SEARCH: &'static [&'static str] = &["title"];
    const EXPORT: bool = true;
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("board_id", "版块编号")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("title", "标题"),
        STATE,
        SCREENING,
        Field::new("pinned", "置顶")
            .kind(FieldType::Boolean)
            .filterable(),
        Field::new("featured", "精华")
            .kind(FieldType::Boolean)
            .filterable(),
        Field::new("author_id", "作者编号")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("reply_count", "已分配楼层")
            .kind(FieldType::Integer)
            .sortable(),
        Field::new("last_reply_at", "最后回复时间").sortable(),
        Field::new("content", "正文").kind(FieldType::Textarea),
    ];
    fn action_abilities(name: &str) -> &'static [&'static str] {
        if name == "merge" {
            &[
                "forum.moderation.move",
                "forum.moderation.view",
                "forum.reply.view_any",
                "forum.reply.view",
                "forum.report.view_any",
            ]
        } else {
            &[]
        }
    }
    const ACTIONS: &'static [Action] = &[
        Action {
            name: "approve",
            label: "审核通过",
            fields: &[],
            handle: |q, i| Box::pin(crate::services::moderate(q, i, "approve")),
        },
        Action {
            name: "reject",
            label: "拒绝发布",
            fields: &[],
            handle: |q, i| Box::pin(crate::services::moderate(q, i, "reject")),
        },
        Action {
            name: "lock",
            label: "锁帖",
            fields: &[],
            handle: |q, i| Box::pin(crate::services::moderate(q, i, "lock")),
        },
        Action {
            name: "unlock",
            label: "解锁",
            fields: &[],
            handle: |q, i| Box::pin(crate::services::moderate(q, i, "unlock")),
        },
        Action {
            name: "merge",
            label: "合并到其他主题",
            fields: &[
                Field::new("target_id", "目标主题编号")
                    .kind(FieldType::Integer)
                    .writable("required|integer|min:1"),
                Field::new("target_version", "目标主题版本")
                    .kind(FieldType::Integer)
                    .writable("required|integer|min:1"),
            ],
            handle: |q, i| Box::pin(crate::services::merge::combine(q, i)),
        },
        Action {
            name: "recount",
            label: "重建楼层统计",
            fields: &[],
            handle: |q, i| Box::pin(crate::services::merge::recount(q, i)),
        },
        Action {
            name: "pin",
            label: "设置置顶",
            fields: SWITCH,
            handle: |q, i| Box::pin(crate::services::moderate(q, i, "pin")),
        },
        Action {
            name: "feature",
            label: "设置精华",
            fields: SWITCH,
            handle: |q, i| Box::pin(crate::services::moderate(q, i, "feature")),
        },
        Action {
            name: "move",
            label: "移动",
            fields: DESTINATION,
            handle: |q, i| Box::pin(crate::services::moderate(q, i, "move")),
        },
    ];
    const BULK_ACTIONS: &'static [&'static str] = &[
        "lock", "unlock", "move", "pin", "feature", "recount", "approve", "reject",
    ];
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
            action: "move",
            field: "state",
            values: &["open", "locked"],
        },
        ActionState {
            action: "pin",
            field: "state",
            values: &["open", "locked"],
        },
        ActionState {
            action: "feature",
            field: "state",
            values: &["open", "locked"],
        },
        ActionState {
            action: "merge",
            field: "state",
            values: &["open", "locked"],
        },
        ActionState {
            action: "lock",
            field: "state",
            values: &["open"],
        },
        ActionState {
            action: "unlock",
            field: "state",
            values: &["locked"],
        },
    ];
    fn grid() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|f| f.name != "content")
            .collect()
    }
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        crate::policies::moderated(actor)
    }
}
