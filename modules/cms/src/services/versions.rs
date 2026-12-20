use crate::repositories::{entries, models};
use openrust::{database::query::Values, http::HttpError, support::facades::Lang};
use openrust_admin::{Block, Change};
use serde_json::{Value, json};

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
        .select([
            "title",
            "content",
            "model_id",
            "revision",
            "section_id",
            "related_id",
        ])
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
    let (fields, attributes) = super::validation::validate(
        models::fields(model_id).await?,
        entries::attributes(change.id).await?,
    )
    .await?;
    let snapshot = json!({
        "section_id":draft.try_get::<Option<i64>>("section_id")?,
        "related_id":draft.try_get::<Option<i64>>("related_id")?,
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
