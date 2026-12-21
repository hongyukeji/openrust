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
pub(crate) async fn capture(change: &Change, restored_from: Option<i64>) -> Result<(), HttpError> {
    let owner = change.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    let draft = entries::owned(owner)?
        .r#where("id", "=", change.id)
        .select([
            "title",
            "content",
            "model_id",
            "page_slug",
            "content_locale",
            "translation_of",
            "url_slug",
            "seo_title",
            "seo_description",
            "page_layout",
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
    let attachments = openrust_admin::RelationSelect::media_ids::<crate::admin::Entries>(
        change,
        "attachment_ids",
    )
    .await?;
    let layout = draft.try_get::<Option<String>>("page_layout")?;
    if layout.as_deref() == Some("contact")
        && draft.try_get::<Option<String>>("page_slug")?.is_none()
    {
        return Err(invalid("page_layout", "page"));
    }
    if matches!(
        layout.as_deref(),
        Some("job" | "download" | "product" | "case")
    ) && draft.try_get::<Option<String>>("page_slug")?.is_some()
    {
        return Err(invalid("page_layout", "article"));
    }
    let downloads = super::assets::Asset::Download
        .snapshot(change, layout.as_deref(), &attachments)
        .await?;
    let gallery = super::assets::Asset::Gallery
        .snapshot(change, layout.as_deref(), &attachments)
        .await?;
    let revision = draft.try_get::<i64>("revision")?;
    let title = draft.try_get::<String>("title")?;
    let content = draft.try_get::<String>("content")?;
    let blocks = super::composition::snapshot(
        change.id,
        owner,
        draft.try_get::<Option<String>>("page_slug")?.is_some(),
    )
    .await?;
    let snapshot = json!({
        "page_blocks":blocks,
        "downloads":downloads,"gallery":gallery,
        "page_layout":layout,
        "page_slug":draft.try_get::<Option<String>>("page_slug")?,
        "content_locale":draft.try_get::<Option<String>>("content_locale")?,
        "translation_of":draft.try_get::<Option<i64>>("translation_of")?,
        "url_slug":draft.try_get::<Option<String>>("url_slug")?,
        "seo_title":draft.try_get::<Option<String>>("seo_title")?,
        "seo_description":draft.try_get::<Option<String>>("seo_description")?,
        "attachment_ids":attachments,
        "section_id":draft.try_get::<Option<i64>>("section_id")?,
        "related_id":draft.try_get::<Option<i64>>("related_id")?,
         "title":title,
        "content":content,
        "model":{"id":model_id,"handle":model.try_get::<String>("handle")?,"title":model.try_get::<String>("title")?,"fields":fields},
        "attributes":attributes
    });
    super::contact::projection(&snapshot)?;
    super::catalog::validate(&snapshot).await?;
    let job = super::vacancy::Vacancy::read(&snapshot)?;
    let registry = openrust::support::facades::App::make::<crate::extensions::Registry>().await?;
    let candidate = crate::extensions::Draft {
        id: change.id,
        revision,
        editor_id: owner,
        title: &title,
        content: &content,
        restored_from,
    };
    for hook in registry.draft_hooks() {
        hook.validate(&candidate)?;
    }
    entries::append(
        Values::new()
            .set("entry_id", change.id)
            .set("editor_id", owner)
            .set("section_id", draft.try_get::<Option<i64>>("section_id")?)
            .set("revision", revision)
            .set("model_revision", model.try_get::<i64>("revision")?)
            .set("restored_from", restored_from)
            .set("opens_at", job.as_ref().map(|j| j.opens.as_second()))
            .set("closes_at", job.as_ref().map(|j| j.closes.as_second()))
            .set("snapshot", snapshot.to_string())
            .set("saved_at", openrust::now().timestamp().to_string()),
    )
    .await?;
    let event = crate::extensions::RevisionSaved {
        entry_id: change.id,
        revision,
        editor_id: owner,
        restored_from,
    };
    // 提交后的监听器异常不会使已生效的保存返回可重试错误。
    openrust::database::Db::after_commit(move || async move {
        if let Err(error) = openrust::event::dispatch(event).await {
            openrust::report(error);
        }
        Ok(())
    })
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
        let mut label = format!("#{revision} · v{model}");
        if let Some(old) = row.try_get::<Option<i64>>("restored_from")? {
            label.push_str(&format!(" ← #{old}"));
        }
        items.push((label, row.try_get::<String>("saved_at")?));
    }
    let mut blocks = vec![Block::Timeline {
        title: Lang::get("cms::admin.entries.history", &Default::default(), None)?,
        items,
    }];
    if record["page_slug"].is_string()
        && openrust::support::facades::Config::get("cms.web")? == Some(json!(true))
    {
        use openrust::{
            routing::{RouteParameter, SignatureMode},
            support::facades::Url,
            time::Moment,
        };
        let expiry = Moment::from(std::time::Duration::from_secs(300)).time();
        let url = Url::temporary_signed_route(
            "cms.preview",
            expiry,
            &[
                RouteParameter::named("entry", id.to_string()),
                RouteParameter::named("revision", through.to_string()),
            ],
            SignatureMode::Relative,
        )?;
        blocks.push(Block::Text {
            title: Lang::get("cms::admin.entries.preview", &Default::default(), None)?,
            body: url,
        });
    }
    if let Some(status) = super::publication::status(id, through).await? {
        blocks.push(status);
    }
    if matches!(
        record["page_layout"].as_str(),
        Some("contact" | "job" | "download" | "product" | "case")
    ) {
        let snapshot = entries::revision(id, through)
            .await?
            .ok_or_else(|| openrust::abort(409))?;
        if let Some(block) =
            super::publication::layout_preview(&super::publication::parse(&snapshot)?)?
        {
            blocks.push(block);
        }
    }
    Ok(blocks)
}

pub(crate) fn source(values: &Value) -> Result<i64, HttpError> {
    values["source_revision"]
        .as_i64()
        .filter(|v| *v > 0)
        .ok_or_else(|| openrust::abort(422).into())
}

// 仅重建持久化字段，不复制旧主键、权限、版本、审核状态或旧模型规则。
pub(crate) async fn restore(actor: &Value, id: i64, values: &Value) -> Result<Value, HttpError> {
    let owner = actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    let raw = entries::previous(owner, id, source(values)?)
        .await?
        .ok_or_else(|| openrust::abort(404))?;
    let mut saved: Value = serde_json::from_str(&raw).map_err(|_| openrust::abort(409))?;
    let mut update = json!({});
    for name in [
        "title",
        "content",
        "attributes",
        "section_id",
        "related_id",
        "attachment_ids",
    ] {
        update[name] = saved
            .get_mut(name)
            .ok_or_else(|| openrust::abort(409))?
            .take();
    }
    update["page_blocks"] = super::composition::restore(&saved);
    update["download_ids"] = json!(
        super::assets::Asset::Download
            .files(&saved)?
            .keys()
            .copied()
            .collect::<Vec<_>>()
    );
    update["gallery_ids"] = json!(
        super::assets::Asset::Gallery
            .files(&saved)?
            .into_keys()
            .collect::<Vec<_>>()
    );
    for name in ["page_layout", "seo_title", "seo_description", "url_slug"] {
        update[name] = saved[name].take();
    }
    super::urls::check(Some(id), &update).await?;
    let model = saved
        .pointer("/model/id")
        .and_then(Value::as_i64)
        .filter(|id| *id > 0)
        .ok_or_else(|| openrust::abort(409))?;
    if !update["attributes"].is_array() || !update["attachment_ids"].is_array() {
        return Err(openrust::abort(409).into());
    }
    update["model_id"] = json!(model);
    Ok(update)
}
