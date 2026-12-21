use crate::{repositories, services};
use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{Field, FieldType, HasMany, Operation, Resource};
use serde_json::Value;

pub(super) struct Models;
impl Resource for Models {
    const PATH: &'static str = "cms-models";
    const ABILITY: &'static str = "cms.model";
    const LABEL: &'static str = "内容模型";
    const OWNER_COLUMN: Option<&'static str> = Some("owner_id");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("cms::admin.models");
    const SEARCH: &'static [&'static str] = &["handle", "title"];
    const DELETABLE: bool = false;
    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("handle", "模型标识")
            .writable("required|string|max:48")
            .sortable(),
        Field::new("title", "模型名称")
            .writable("required|string|max:100")
            .sortable(),
    ];
    const HAS_MANY: &'static [HasMany] = &[HasMany {
        name: "attributes",
        label: "模型字段",
        table: "cms_model_fields",
        foreign_key: "model_id",
        position: "position",
        morph: None,
        max: 100,
        fields: &[
            Field::new("handle", "字段标识").writable("required|string|max:48"),
            Field::new("label", "显示名称").writable("required|string|max:100"),
            Field::new("kind", "字段类型")
                .radio()
                .writable("required|string")
                .options(&[
                    ("text", "文本"),
                    ("integer", "整数"),
                    ("datetime", "日期时间"),
                    ("custom", "自定义"),
                ])
                .initial_option("text"),
            Field::new("extension", "自定义类型标识")
                .writable("nullable|required_if:kind,custom|string|max:32"),
            Field::new("is_required", "必填")
                .kind(FieldType::Boolean)
                .writable("nullable|boolean"),
            Field::new("max_length", "文本最大字符数")
                .kind(FieldType::Integer)
                .writable("nullable|integer|min:1|max:4000"),
            Field::new("required_with", "联动必填的来源字段标识")
                .writable("nullable|string|max:48"),
        ],
    }];

    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(repositories::models::owned(
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        )?)
    }

    // 同一账号的两个进程可能同时通过标识预检，最终由唯一约束裁决。
    fn insert_error(error: openrust::database::DatabaseError) -> HttpError {
        if error.is_unique_violation() {
            openrust::abort(409).into()
        } else {
            error.into()
        }
    }

    async fn before_save(actor: &Value, id: Option<i64>, input: &Value) -> Result<(), HttpError> {
        services::models::validate(
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
            id,
            input,
        )
        .await
    }
}
