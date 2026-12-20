use crate::services::revisions;
use openrust::{
    database::query::{Builder, Values},
    http::HttpError,
    support::facades::Db,
};
use openrust_admin::{Action, Block, Change, Field, FieldType, FormSection, Operation, Resource};
use serde_json::Value;

pub struct Articles;

impl Resource for Articles {
    const OWNER_SCOPES: &'static [openrust_admin::organization::OwnerScope] =
        &[openrust_admin::organization::SHARED_GROUP];
    const BULK_DELETE: bool = true;
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const OWNER_COLUMN: Option<&'static str> = Some("author_id");
    const BELONGS_TO: &'static [openrust_admin::BelongsTo] = &[openrust_admin::BelongsTo {
        field: "author",
        foreign_key: "author_id",
        display: "name",
        scope: |actor| {
            Ok(Db::table("users")?.r#where(
                "id",
                "=",
                actor.as_i64().ok_or_else(|| openrust::abort(403))?,
            ))
        },
    }];
    const PATH: &'static str = "blog-articles";
    const LABEL: &'static str = "博客草稿";
    const ABILITY: &'static str = "blog.article";
    const TRANSLATIONS: Option<&'static str> = Some("blog::admin.articles");
    const BULK_ACTIONS: &'static [&'static str] = &["move_category"];
    const ACTIONS: &'static [Action] = &[
        Action {
            name: "move_category",
            label: "移动分类",
            fields: &[Field::new("category_id", "目标分类")
                .kind(FieldType::Integer)
                .writable("required|integer|min:1")],
            // 由资源保存管线校验分类范围并写入，修订沿用 after_write。
            handle: |_, _| Box::pin(async { Ok(()) }),
        },
        Action {
            name: "restore",
            label: "恢复草稿",
            fields: &[Field::new("source_revision", "来源版本")
                .kind(FieldType::Integer)
                .writable("required|integer|min:1")],
            handle: |query, input| Box::pin(revisions::restore(query, input)),
        },
        Action {
            name: "submit",
            label: "提交审核",
            fields: &[],
            handle: |query, input| Box::pin(revisions::submit(query, input)),
        },
    ];
    const ACTION_DISPLAY: &'static [openrust_admin::ActionDisplay] =
        &[openrust_admin::ActionDisplay {
            action: "restore",
            icon: Some("history"),
            confirmation: Some(
                "用所选版本的标题、摘要和正文创建新版本。分类、标签和参考资料保持不变。",
            ),
            on_edit: true,
        }];
    fn action_destination(action: &str) -> Option<&'static str> {
        (action == "submit").then_some(super::Reviews::PATH)
    }
    const EDIT_ACTIONS: &'static [&'static str] = &["restore", "submit", "move_category"];
    async fn action_patch(
        _: &Value,
        _: i64,
        action: &'static str,
        parameters: &Value,
    ) -> Result<Option<Value>, HttpError> {
        Ok((action == "move_category")
            .then(|| serde_json::json!({"category_id":parameters["category_id"]})))
    }
    const SELECTS: &'static [openrust_admin::RelationSelect] = &[
        openrust_admin::RelationSelect::new::<super::categories::Categories>(
            "category_id",
            "文章分类",
            "name",
            openrust_admin::Link::BelongsTo,
        )
        .filterable(),
        openrust_admin::RelationSelect::new::<super::tags::Tags>(
            "tag_ids",
            "标签",
            "name",
            openrust_admin::Link::BelongsToMany {
                table: "blog_article_tag",
                parent: "article_id",
                related: "tag_id",
                max: 12,
            },
        )
        .filterable(),
        openrust_admin::RelationSelect::media(
            "cover_id",
            "封面",
            openrust_admin::MediaKind::Image,
            1,
        )
        .thumbnail(),
        openrust_admin::RelationSelect::media(
            "attachment_ids",
            "附件",
            openrust_admin::MediaKind::File,
            8,
        ),
    ];
    const HAS_MANY: &'static [openrust_admin::HasMany] = &[openrust_admin::HasMany {
        name: "references",
        label: "参考资料",
        table: "blog_references",
        foreign_key: "article_id",
        position: "position",
        morph: None,
        max: 20,
        fields: &[
            Field::new("title", "名称").writable("required|string|max:160"),
            Field::new("kind", "来源")
                .radio()
                .writable("required|string")
                .options(&[("web", "网页"), ("book", "书籍")])
                .initial_option("web"),
            Field::new("url", "网址")
                .kind(FieldType::Url)
                .only_when_required()
                .copyable()
                .writable("nullable|required_if:kind,web|max:1024"),
        ],
    }];
    const SEARCH: &'static [&'static str] = &["title", "summary"];
    const DASHBOARD_COUNT: bool = true;
    const AUTOSAVE_FIELDS: &'static [&'static str] = &["title", "summary", "content"];
    const INLINE_EDIT: &'static [&'static str] = &["title"];
    const RANGE_FILTERS: &'static [&'static str] = &["id"];
    const EXPORT: bool = true;
    const IMPORT: bool = true;
    const QUEUED_IMPORT: bool = true;
    const FORM_SECTIONS: &'static [FormSection] = &[
        FormSection::new("basics", "文章信息", &["title", "summary"]).columns(2),
        FormSection::new("organize", "分类与标签", &["category_id", "tag_ids"])
            .columns(2)
            .collapsible(),
        FormSection::new("files", "私有媒体", &["cover_id", "attachment_ids"]).collapsible(),
    ];
    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("author", "作者"),
        Field::new("title", "标题")
            .copyable()
            .writable("required|string|max:160")
            .sortable(),
        Field::new("summary", "摘要").writable("nullable|string|max:500"),
        Field::new("content", "正文")
            .kind(FieldType::Textarea)
            .writable("required|string|max:100000"),
    ];
    async fn record_block_page(
        _: &Value,
        record: &Value,
        cursor: Option<openrust::pagination::Cursor>,
    ) -> Result<(Vec<Block>, Option<String>), HttpError> {
        revisions::timeline(record, cursor).await
    }
    async fn before_save(_: &Value, id: Option<i64>, _: &Value) -> Result<(), HttpError> {
        if let Some(id) = id {
            revisions::ensure_editable(id).await?;
        }
        Ok(())
    }

    async fn before_action(
        _: &Value,
        id: i64,
        _: &'static str,
        _: &Value,
    ) -> Result<(), HttpError> {
        revisions::ensure_editable(id).await
    }

    async fn before_delete(_: &Value, id: i64) -> Result<(), HttpError> {
        if crate::repositories::publications::exists(id).await? {
            return Err(openrust::abort(409).into());
        }
        revisions::ensure_editable(id).await
    }

    async fn after_write(
        change: &Change,
        _tx: &mut openrust::database::Transaction,
    ) -> Result<(), HttpError> {
        revisions::save(change).await
    }
    fn before_validate(
        _: &Value,
        _: Operation,
        field: &'static Field,
        value: &mut Value,
    ) -> Result<(), HttpError> {
        if field.name == "title"
            && let Some(title) = value.as_str()
        {
            *value = Value::String(title.trim().to_owned());
        }
        Ok(())
    }
    fn grid() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|f| f.name != "content")
            .collect()
    }
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(Db::table("blog_articles")?.r#where(
            "author_id",
            "=",
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        ))
    }
    fn creating(actor: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values.set(
            "author_id",
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        ))
    }
}
