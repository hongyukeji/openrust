use crate::{policies, repositories::sanctions, services::sanctions::review};
use openrust::{database::query::Builder, http::HttpError};
use openrust_admin::{Action, ActionState, Field, FieldType, Operation, Resource};
use serde_json::Value;
pub(super) struct Sanctions;
const REASON: &[Field] = &[Field::new("reason", "处理说明")
    .kind(FieldType::Textarea)
    .writable("required|string|max:500")];
impl Resource for Sanctions {
    const PATH: &'static str = "forum-appeals";
    const ABILITY: &'static str = "forum.appeal";
    const LABEL: &'static str = "违规与申诉";
    const TRANSLATIONS: Option<&'static str> = Some("forum::admin.appeals");
    const DELETABLE: bool = false;
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const RANGE_FILTERS: &'static [&'static str] = &["expires_at"];
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("user_id", "成员")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("board_id", "版块")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("report_id", "举报")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("kind", "处分")
            .options(&[("mute", "禁言"), ("ban", "封禁")])
            .filterable(),
        Field::new("state", "处理进度")
            .options(&[
                ("issued", "已作出"),
                ("appealed", "待复核"),
                ("upheld", "维持原决定"),
                ("released", "已解除"),
            ])
            .filterable(),
        Field::new("issuer_id", "作出人").kind(FieldType::Integer),
        Field::new("issued_at", "起始时间").kind(FieldType::Integer),
        Field::new("expires_at", "截止时间（Unix 秒）")
            .kind(FieldType::Integer)
            .sortable(),
        Field::new("reason", "处分理由").kind(FieldType::Textarea),
        Field::new("appeal", "申诉材料").kind(FieldType::Textarea),
        Field::new("appealed_at", "申诉时间").kind(FieldType::Integer),
        Field::new("reviewer_id", "复核人").kind(FieldType::Integer),
        Field::new("reviewed_at", "复核时间").kind(FieldType::Integer),
        Field::new("decision", "复核说明").kind(FieldType::Textarea),
        Field::new("released_by", "解除人").kind(FieldType::Integer),
        Field::new("released_at", "解除时间").kind(FieldType::Integer),
        Field::new("release_reason", "解除说明").kind(FieldType::Textarea),
    ];
    fn grid() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|f| {
                matches!(
                    f.name,
                    "id" | "revision"
                        | "user_id"
                        | "board_id"
                        | "report_id"
                        | "kind"
                        | "state"
                        | "issuer_id"
                        | "expires_at"
                )
            })
            .collect()
    }
    const ACTIONS: &'static [Action] = &[
        Action {
            name: "release",
            label: "解除",
            fields: REASON,
            handle: |q, i| Box::pin(review(q, i, false)),
        },
        Action {
            name: "uphold",
            label: "维持原决定",
            fields: REASON,
            handle: |q, i| Box::pin(review(q, i, true)),
        },
    ];
    const ACTION_STATES: &'static [ActionState] = &[
        ActionState {
            action: "release",
            field: "state",
            values: &["issued", "appealed", "upheld"],
        },
        ActionState {
            action: "uphold",
            field: "state",
            values: &["appealed"],
        },
    ];
    async fn record_blocks(
        _: &Value,
        record: &Value,
    ) -> Result<Vec<openrust_admin::Block>, HttpError> {
        let end = record["expires_at"].as_i64().ok_or(HttpError::NotFound)?;
        let state = if !record["released_at"].is_null() {
            "released"
        } else if end <= openrust::now().timestamp().as_second() {
            "expired"
        } else {
            "until"
        };
        let title = openrust::support::facades::Lang::get(
            &format!("forum::public.{state}"),
            &Default::default(),
            None,
        )?;
        let body = format!("{} UTC", crate::services::sanctions::deadline(end)?);
        Ok(vec![openrust_admin::Block::Text { title, body }])
    }
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(sanctions::managed(policies::user(actor)?)?)
    }
}
