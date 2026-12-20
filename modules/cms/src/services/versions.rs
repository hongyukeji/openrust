use crate::repositories::{entries, models};
use openrust::{database::query::Values, http::HttpError, support::facades::Lang, time::Timestamp};
use openrust_admin::{Block, Change};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

fn invalid(field: &str, reason: &str) -> HttpError {
    super::invalid("entries", field, reason)
}

pub(crate) async fn check_model(
    actor: &Value,
    id: Option<i64>,
    input: &Value,
) -> Result<(), HttpError> {
    if id.is_some() && input.get("model_id").is_none() {
        return Ok(());
    }
    let model = input["model_id"]
        .as_i64()
        .ok_or_else(|| invalid("model_id", "required"))?;
    if let Some(id) = id
        && !entries::owned(actor.as_i64().ok_or_else(|| openrust::abort(403))?)?
            .r#where("id", "=", id)
            .r#where("model_id", "=", model)
            .exists()
            .await?
    {
        return Err(invalid("model_id", "immutable"));
    }
    Ok(())
}

// 在资源写事务内检查实际保存的子项，局部更新也不能跳过类型检查。
pub(crate) async fn capture(change: &Change) -> Result<(), HttpError> {
    let owner = change.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    let draft = entries::owned(owner)?
        .r#where("id", "=", change.id)
        .select(["title", "content", "model_id", "revision"])
        .first_row()
        .await?
        .ok_or_else(|| openrust::abort(409))?;
    let model_id = draft.try_get::<i64>("model_id")?;
    // 与模型编辑采用相同的父表、字段锁顺序，保存当次定义及次序，不依赖之后的标签。
    let model = models::owned(owner)?
        .r#where("id", "=", model_id)
        .select(["revision", "title", "handle"])
        .lock_for_update()
        .first_row()
        .await?
        .ok_or_else(|| invalid("model_id", "required"))?;
    let mut kinds = BTreeMap::new();
    let mut fields = Vec::new();
    for row in models::fields(model_id).await? {
        let key = row.try_get::<String>("handle")?;
        let kind = row.try_get::<String>("kind")?;
        let label = row.try_get::<String>("label")?;
        fields.push(json!({"handle":key,"label":label,"kind":kind}));
        kinds.insert(key, kind);
    }
    let mut seen = BTreeSet::new();
    let mut attributes = Vec::new();
    for (index, row) in entries::attributes(change.id).await?.iter().enumerate() {
        let handle = row.try_get::<String>("handle")?;
        let value = row.try_get::<String>("field_value")?;
        let error =
            |field: &str, reason: &str| invalid(&format!("attributes.{index}.{field}"), reason);
        let kind = kinds
            .get(&handle)
            .ok_or_else(|| error("handle", "unknown"))?;
        if !seen.insert(handle.clone()) {
            return Err(error("handle", "duplicate"));
        }
        match kind.as_str() {
            "text" => {}
            "integer" if value.parse::<i64>().is_ok() => {}
            "datetime"
                if value.len() == 20
                    && value
                        .parse::<Timestamp>()
                        .is_ok_and(|t| t.to_string() == value) => {}
            "integer" | "datetime" => return Err(error("field_value", kind)),
            _ => return Err(error("handle", "unknown")),
        }
        attributes.push(json!({"handle":handle,"field_value":value}));
    }
    let snapshot = json!({
        "title":draft.try_get::<String>("title")?,
        "content":draft.try_get::<String>("content")?,
        "model":{"id":model_id,"handle":model.try_get::<String>("handle")?,"title":model.try_get::<String>("title")?,"fields":fields},
        "attributes":attributes
    });
    entries::append(
        Values::new()
            .set("entry_id", change.id)
            .set("editor_id", owner)
            .set("revision", draft.try_get::<i64>("revision")?)
            .set("model_revision", model.try_get::<i64>("revision")?)
            .set("snapshot", snapshot.to_string())
            .set("saved_at", openrust::now().timestamp().to_string()),
    )
    .await?;
    Ok(())
}

pub(crate) async fn timeline(record: &Value) -> Result<Vec<Block>, HttpError> {
    let id = record["id"].as_i64().ok_or_else(|| openrust::abort(500))?;
    let through = record["revision"]
        .as_i64()
        .ok_or_else(|| openrust::abort(500))?;
    let mut items = Vec::new();
    for row in entries::recent(id, through).await? {
        let revision = row.try_get::<i64>("revision")?;
        let model = row.try_get::<i64>("model_revision")?;
        items.push((
            format!("#{revision} · v{model}"),
            row.try_get::<String>("saved_at")?,
        ));
    }
    Ok(vec![Block::Timeline {
        title: Lang::get("cms::admin.entries.history", &Default::default(), None)?,
        items,
    }])
}
