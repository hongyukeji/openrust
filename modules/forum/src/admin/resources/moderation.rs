use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{Action, ActionState, Field, FieldType, Operation, Resource};
use serde_json::Value;
pub(super) struct Moderation;
pub(super) const DESTINATION: &[Field] = &[Field::new("board_id", "目标版块编号")
    .kind(FieldType::Integer)
    .writable("required|integer|min:1")];
pub(super) const STATE: Field = Field::new("state", "状态").filterable().options(&[
    ("draft", "草稿"),
    ("open", "讨论中"),
    ("locked", "已锁定"),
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
        Field::new("content", "正文").kind(FieldType::Textarea),
    ];
    const ACTIONS: &'static [Action] = &[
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
            name: "move",
            label: "移动",
            fields: DESTINATION,
            handle: |q, i| Box::pin(crate::services::moderate(q, i, "move")),
        },
    ];
    const BULK_ACTIONS: &'static [&'static str] = &["lock", "unlock", "move"];
    const ACTION_STATES: &'static [ActionState] = &[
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
