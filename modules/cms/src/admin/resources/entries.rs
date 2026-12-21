use crate::{repositories, services::versions};
use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{
    Action, ActionDisplay, Block, Change, Field, FieldType, HasMany, Link, MediaKind, Operation,
    RelationSelect, Resource,
};
use serde_json::Value;

pub(crate) struct Entries;
impl Resource for Entries {
    const PATH: &'static str = "cms-entries";
    const ABILITY: &'static str = "cms.entry";
    const LABEL: &'static str = "内容草稿";
    const OWNER_COLUMN: Option<&'static str> = Some("owner_id");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("cms::admin.entries");
    const SEARCH: &'static [&'static str] = &["title"];
    const DELETABLE: bool = false;
    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("title", "标题")
            .writable("required|string|max:160")
            .sortable(),
        Field::new("content_locale", "内容语言")
            .writable("nullable|string|in:zh-Hans,zh-Hant,en")
            .options(&[
                ("zh-Hans", "简体中文"),
                ("zh-Hant", "繁體中文"),
                ("en", "English"),
            ])
            .filterable(),
        Field::new("url_slug", "公开短名").writable("nullable|string|max:80"),
        Field::new("seo_title", "搜索标题").writable("nullable|string|max:160"),
        Field::new("seo_description", "搜索摘要")
            .kind(FieldType::Textarea)
            .writable("nullable|string|max:320"),
        Field::new("page_slug", "单页标识").writable("nullable|string|max:80"),
        Field::new("page_layout", "内容版式")
            .writable("nullable|string|in:standard,contact,job,download,product,case")
            .options(&[
                ("standard", "常规"),
                ("contact", "公开联系方式"),
                ("job", "公开招聘"),
                ("download", "公开下载"),
                ("product", "产品展示"),
                ("case", "案例展示"),
            ]),
        Field::new("content", "正文")
            .kind(FieldType::Textarea)
            .writable("required|string|max:100000"),
    ];
    const ACTIONS: &'static [Action] = &[
        Action {
            name: "restore",
            label: "恢复草稿",
            fields: &[Field::new("source_revision", "来源版本")
                .kind(FieldType::Integer)
                .writable("required|integer|min:1")],
            handle: |_, input| {
                Box::pin(async move {
                    let source = versions::source(&input.values)?;
                    let change = Change {
                        actor: input.actor,
                        id: input.id,
                        operation: Operation::Action("restore"),
                    };
                    versions::capture(&change, Some(source)).await
                })
            },
        },
        Action {
            name: "submit",
            label: "提交审核",
            fields: &[],
            handle: |_, input| Box::pin(crate::services::publication::submit(input)),
        },
    ];
    const EDIT_ACTIONS: &'static [&'static str] = &["restore", "submit"];
    const ACTION_DISPLAY: &'static [ActionDisplay] = &[ActionDisplay {
        action: "restore",
        icon: Some("history"),
        confirmation: Some("用所选版本的正文、字段和关联创建新草稿。"),
        on_edit: true,
    }];

    async fn action_patch(
        actor: &Value,
        id: i64,
        action: &'static str,
        parameters: &Value,
    ) -> Result<Option<Value>, HttpError> {
        if action != "restore" {
            return Ok(None);
        }
        Ok(Some(versions::restore(actor, id, parameters).await?))
    }
    const SELECTS: &'static [RelationSelect] = &[
        RelationSelect::new::<Self>("translation_of", "译自", "title", Link::BelongsTo)
            .filterable(),
        RelationSelect::new::<Self>("related_id", "关联内容", "title", Link::BelongsTo)
            .filterable(),
        RelationSelect::new::<super::sections::Sections>(
            "section_id",
            "所属栏目",
            "title",
            Link::BelongsTo,
        )
        .filterable(),
        RelationSelect::new::<super::models::Models>(
            "model_id",
            "内容模型",
            "title",
            Link::BelongsTo,
        )
        .filterable(),
        RelationSelect::media("attachment_ids", "私有附件", MediaKind::File, 8),
        RelationSelect::media("download_ids", "审核后公开下载", MediaKind::File, 8),
        RelationSelect::media("gallery_ids", "产品图库", MediaKind::Image, 8),
    ];
    const HAS_MANY: &'static [HasMany] = &[
        HasMany {
            name: "attributes",
            label: "字段值",
            table: "cms_entry_values",
            foreign_key: "entry_id",
            position: "position",
            morph: None,
            max: 100,
            fields: &[
                Field::new("handle", "字段标识").writable("required|string|max:48"),
                Field::new("field_value", "值").writable("required|string|max:4000"),
            ],
        },
        HasMany {
            name: "page_blocks",
            label: "页面区块",
            table: "cms_page_blocks",
            foreign_key: "entry_id",
            position: "position",
            morph: None,
            max: 100,
            fields: &[
                Field::new("block_kind", "区块类型").writable("required|string|max:32"),
                Field::new("block_input", "文本、内容编号或扩展参数")
                    .kind(FieldType::Textarea)
                    .writable("required|string|max:4000"),
            ],
        },
    ];
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(repositories::entries::owned(
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        )?)
    }
    fn before_validate(
        actor: &Value,
        _: Operation,
        field: &'static Field,
        value: &mut Value,
    ) -> Result<(), HttpError> {
        use crate::extensions::{DraftField, Registry};
        use openrust::{contracts::container::Container as _, support::facades::App};

        if matches!(
            field.name,
            "content_locale"
                | "page_slug"
                | "page_layout"
                | "url_slug"
                | "seo_title"
                | "seo_description"
        ) && value.as_str() == Some("")
        {
            *value = Value::Null;
        }
        if let Value::String(text) = value {
            let target = match field.name {
                "title" => DraftField::Title,
                "content" => DraftField::Content,
                _ => return Ok(()),
            };
            let editor = actor.as_i64().ok_or_else(|| openrust::abort(403))?;
            for hook in App::get_container()?.make::<Registry>()?.draft_hooks() {
                hook.normalize(editor, target, text)?;
            }
        }
        Ok(())
    }
    // 不同作者可能同时通过单页标识的预检，唯一索引负责裁决并发创建。
    fn insert_error(error: openrust::database::DatabaseError) -> HttpError {
        if error.is_unique_violation() {
            openrust::abort(409).into()
        } else {
            error.into()
        }
    }

    async fn before_update_lock(actor: &Value, input: &Value) -> Result<(), HttpError> {
        crate::services::relations::reserve(actor, input).await
    }
    async fn before_save(actor: &Value, id: Option<i64>, input: &Value) -> Result<(), HttpError> {
        versions::check_model(actor, id, input).await?;
        crate::services::site::check_slug(actor, id, input).await?;
        crate::services::locales::check(actor, id, input).await?;
        crate::services::urls::check(id, input).await?;
        crate::services::relations::validate(actor, id, input).await
    }
    async fn after_write(
        change: &Change,
        _tx: &mut openrust::database::Transaction,
    ) -> Result<(), HttpError> {
        if matches!(change.operation, Operation::Action("restore" | "submit")) {
            return Ok(());
        }
        versions::capture(change, None).await
    }
    async fn record_blocks(_: &Value, record: &Value) -> Result<Vec<Block>, HttpError> {
        versions::timeline(record).await
    }
}
