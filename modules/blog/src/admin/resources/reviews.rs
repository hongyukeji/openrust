use crate::services::reviews;
use openrust::{database::query::Builder, http::HttpError, support::facades::Db};
use openrust_admin::{Action, ActionState, Field, FieldType, Operation, Resource};
use serde_json::Value;

pub(crate) struct Reviews;

impl Resource for Reviews {
    const PATH: &'static str = "blog-reviews";
    const LABEL: &'static str = "文章审核";
    const ABILITY: &'static str = "blog.review";
    const TRANSLATIONS: Option<&'static str> = Some("blog::admin.reviews");
    const OWNER_COLUMN: Option<&'static str> = Some("editor_id");
    const VERSION_COLUMN: Option<&'static str> = Some("review_version");
    const DELETABLE: bool = false;
    const SEARCH: &'static [&'static str] = &["title"];
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer).sortable(),
        Field::new("article_id", "文章编号")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("revision", "送审版本").kind(FieldType::Integer),
        Field::new("review_version", "审核版本").kind(FieldType::Integer),
        Field::new("editor_id", "送审人")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("title", "标题").sortable(),
        Field::new("summary", "摘要"),
        Field::new("content", "正文").kind(FieldType::Textarea),
        Field::new("saved_at", "送审时间").sortable(),
        Field::new("review_state", "审核状态")
            .filterable()
            .options(&[
                ("pending", "待审核"),
                ("scheduled", "已预约"),
                ("rejected", "已退回"),
                ("published", "已发布"),
                ("withdrawn", "已撤稿"),
                ("archived", "已换版"),
            ]),
        Field::new("review_reason", "退回原因"),
        Field::new("reviewer_id", "审核人")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("reviewed_at", "审核时间"),
        Field::new("publish_at", "预约时间")
            .kind(FieldType::UtcDateTime)
            .sortable(),
    ];
    const ACTIONS: &'static [Action] = &[
        Action {
            name: "schedule",
            label: "预约或改期",
            fields: &[Field::new("publish_at", "预约时间")
                .kind(FieldType::UtcDateTime)
                .writable("required|string")],
            handle: |query, input| Box::pin(reviews::schedule(query, input)),
        },
        Action {
            name: "cancel",
            label: "取消预约",
            fields: &[],
            handle: |query, _| Box::pin(reviews::cancel(query)),
        },
        Action {
            name: "publish",
            label: "发布",
            fields: &[],
            handle: |query, input| Box::pin(reviews::publish(query, input)),
        },
        Action {
            name: "withdraw",
            label: "撤稿",
            fields: &[],
            handle: |query, input| Box::pin(reviews::withdraw(query, input)),
        },
        Action {
            name: "reject",
            label: "退回修改",
            fields: &[Field::new("reason", "退回原因")
                .kind(FieldType::Textarea)
                .writable("required|string|max:500")],
            handle: |query, input| Box::pin(reviews::reject(query, input)),
        },
    ];
    const ACTION_STATES: &'static [ActionState] = &[
        ActionState {
            action: "publish",
            field: "review_state",
            values: &["pending", "scheduled"],
        },
        ActionState {
            action: "schedule",
            field: "review_state",
            values: &["pending", "scheduled"],
        },
        ActionState {
            action: "cancel",
            field: "review_state",
            values: &["scheduled"],
        },
        ActionState {
            action: "withdraw",
            field: "review_state",
            values: &["published"],
        },
        ActionState {
            action: "reject",
            field: "review_state",
            values: &["pending"],
        },
    ];
    const BULK_ACTIONS: &'static [&'static str] = &["reject", "publish", "withdraw"];
    const QUEUED_ACTIONS: &'static [&'static str] = Self::BULK_ACTIONS;
    async fn after_write(
        change: &openrust_admin::Change,
        _tx: &mut openrust::database::Transaction,
    ) -> Result<(), HttpError> {
        crate::services::outcomes::notify_author(change).await
    }
    async fn record_blocks(
        _: &Value,
        record: &Value,
    ) -> Result<Vec<openrust_admin::Block>, HttpError> {
        let (category, tags) = crate::repositories::taxonomy::review(
            record["id"].as_i64().ok_or_else(|| openrust::abort(500))?,
        )
        .await?;
        let mut blocks = Vec::new();
        for (label, body) in [
            ("categories", category.unwrap_or_default()),
            ("tags", tags.join(" · ")),
        ] {
            if !body.is_empty() {
                let title = openrust::support::facades::Lang::get(
                    &format!("blog::admin.{label}.label"),
                    &Default::default(),
                    None,
                )?;
                blocks.push(openrust_admin::Block::Text { title, body });
            }
        }
        Ok(blocks)
    }
    fn grid() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|f| !matches!(f.name, "content" | "summary" | "review_reason"))
            .collect()
    }
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        // 只读送审时的修订。自己的送审记录即使同时拥有编辑权限也不能自审。
        Ok(Db::table("blog_article_revisions")?
            .where_not_null("review_state")
            .r#where(
                "editor_id",
                "<>",
                actor.as_i64().ok_or_else(|| openrust::abort(403))?,
            ))
    }
}
