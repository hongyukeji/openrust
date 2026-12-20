use crate::services::comments;
use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{Action, ActionState, Field, FieldType, Operation, Resource};
use serde_json::Value;

pub(super) struct Comments;

impl Resource for Comments {
    const PATH: &'static str = "blog-comments";
    const ABILITY: &'static str = "blog.comment";
    const LABEL: &'static str = "评论管理";
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("blog::admin.comments");
    const DELETABLE: bool = false;
    const SEARCH: &'static [&'static str] = &["content"];
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("article_id", "文章编号")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("author_id", "用户编号")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("parent_id", "父评论").kind(FieldType::Integer),
        Field::new("content", "评论").kind(FieldType::Textarea),
        Field::new("state", "状态")
            .options(&[
                ("pending", "待审核"),
                ("visible", "已通过"),
                ("rejected", "已驳回"),
                ("hidden", "已隐藏"),
            ])
            .filterable(),
        Field::new("hidden_parents", "隐藏的上级数").kind(FieldType::Integer),
        Field::new("reason", "驳回理由"),
        Field::new("created_at", "提交时间").sortable(),
    ];
    const ACTIONS: &'static [Action] = &[
        Action {
            name: "approve",
            label: "通过",
            fields: &[],
            handle: |q, i| Box::pin(comments::moderate(q, i, "pending", "visible")),
        },
        Action {
            name: "reject",
            label: "驳回",
            fields: &[Field::new("reason", "驳回理由")
                .kind(FieldType::Textarea)
                .writable("required|string|max:500")],
            handle: |q, i| Box::pin(comments::moderate(q, i, "pending", "rejected")),
        },
        Action {
            name: "reply",
            label: "回复",
            fields: &[Field::new("body", "回复内容")
                .kind(FieldType::Textarea)
                .writable("required|string|max:4000")],
            handle: |q, i| Box::pin(comments::reply(q, i)),
        },
        Action {
            name: "hide",
            label: "隐藏",
            fields: &[],
            handle: |q, i| Box::pin(comments::moderate(q, i, "visible", "hidden")),
        },
        Action {
            name: "show_comment",
            label: "恢复显示",
            fields: &[],
            handle: |q, i| Box::pin(comments::moderate(q, i, "hidden", "visible")),
        },
    ];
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
            action: "reply",
            field: "state",
            values: &["visible"],
        },
        ActionState {
            action: "hide",
            field: "state",
            values: &["visible"],
        },
        ActionState {
            action: "show_comment",
            field: "state",
            values: &["hidden"],
        },
    ];
    fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(crate::repositories::comments::all()?)
    }
}
