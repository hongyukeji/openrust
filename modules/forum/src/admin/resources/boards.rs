use openrust::{database::query::Builder, http::HttpError, support::facades::Db};
use openrust_admin::{Action, Block, Field, FieldType, Operation, Resource, Tree};
use serde_json::Value;

pub(super) struct Boards;
const MEMBER: &[Field] = &[Field::new("user_id", "用户编号")
    .kind(FieldType::Integer)
    .writable("required|integer|min:1")];

impl Resource for Boards {
    const PATH: &'static str = "forum-boards";
    const ABILITY: &'static str = "forum.board";
    const LABEL: &'static str = "版块管理";
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("forum::admin.boards");
    const SEARCH: &'static [&'static str] = &["name"];
    const TREE: Option<Tree> =
        Some(Tree::new("forum_boards", "parent_id", "name").sortable("position"));
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("name", "版块")
            .writable("required|string|max:80")
            .sortable(),
        Field::new("parent_id", "上级版块")
            .kind(FieldType::Integer)
            .writable("sometimes|integer|min:0")
            .filterable(),
        Field::new("review_required", "先审后发")
            .kind(FieldType::Boolean)
            .writable("sometimes|boolean")
            .filterable(),
        Field::new("locked", "锁定发帖与回复")
            .kind(FieldType::Boolean)
            .writable("sometimes|boolean")
            .filterable(),
        Field::new("visibility", "访问范围")
            .options(&[("public", "公开"), ("members", "会员"), ("closed", "关闭")])
            .writable("required|string|in:public,members,closed")
            .filterable(),
    ];
    const ACTIONS: &'static [Action] = &[
        Action {
            name: "assign",
            label: "添加版主",
            fields: MEMBER,
            handle: |_, input| Box::pin(crate::services::moderator(input, true)),
        },
        Action {
            name: "remove",
            label: "移除版主",
            fields: MEMBER,
            handle: |_, input| Box::pin(crate::services::moderator(input, false)),
        },
    ];
    fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(Db::table("forum_boards")?)
    }
    async fn before_delete(_: &Value, id: i64) -> Result<(), HttpError> {
        crate::services::ensure_empty(id).await
    }
    async fn record_blocks(_: &Value, record: &Value) -> Result<Vec<Block>, HttpError> {
        let id = record["id"].as_i64().ok_or_else(|| openrust::abort(500))?;
        let members = crate::repositories::moderators(id).await?;
        if members.is_empty() {
            return Ok(Vec::new());
        }
        let title = openrust::support::facades::Lang::get(
            "forum::admin.boards.moderators",
            &Default::default(),
            None,
        )?;
        Ok(vec![Block::Text {
            title,
            body: members.join(" · "),
        }])
    }
}
