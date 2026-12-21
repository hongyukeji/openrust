use crate::repositories::reviews;
use openrust::{
    database::{
        Row,
        query::{Builder, Values},
    },
    http::HttpError,
    support::facades::Lang,
};
use openrust_admin::{ActionInput, Block, Change, Operation};
use serde_json::{Value, json};

pub(crate) async fn submit(input: ActionInput) -> Result<(), HttpError> {
    let owner = input.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    if reviews::pending(input.id).await? {
        return Err(openrust::abort(409).into());
    }
    let change = Change {
        actor: input.actor,
        id: input.id,
        operation: Operation::Action("submit"),
    };
    super::versions::capture(&change, None).await?;
    if !reviews::submit(change.id, owner).await? {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn status(id: i64, through: i64) -> Result<Option<Block>, HttpError> {
    let Some(row) = reviews::last(id, through).await? else {
        return Ok(None);
    };
    let revision = row.try_get::<i64>("revision")?;
    let state = row.try_get::<String>("review_state")?;
    let caption = Lang::get(
        &format!("cms::admin.reviews.options.review_state.{state}"),
        &Default::default(),
        None,
    )?;
    Ok(Some(Block::Text {
        title: format!("#{revision} · {caption}"),
        body: row
            .try_get::<Option<String>>("review_reason")?
            .unwrap_or_default(),
    }))
}

pub(super) fn parse(row: &Row) -> Result<Value, HttpError> {
    serde_json::from_str(&row.try_get::<String>("snapshot")?)
        .map_err(|_| openrust::abort(409).into())
}

pub(super) fn layout_preview(snapshot: &Value) -> Result<Option<Block>, HttpError> {
    match snapshot["page_layout"].as_str() {
        Some("download") => return super::assets::Asset::Download.preview(snapshot, Vec::new()),
        Some("product") => {
            return super::assets::Asset::Gallery
                .preview(snapshot, super::catalog::specs(snapshot)?);
        }
        Some("case") => return super::catalog::case_preview(snapshot),
        _ => {}
    }
    match super::vacancy::Vacancy::read(snapshot)? {
        Some(job) => job.preview().map(Some),
        None => super::contact::preview(snapshot),
    }
}

pub(crate) async fn preview(actor: &Value, record: &Value) -> Result<Vec<Block>, HttpError> {
    let row = reviews::snapshot(
        actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        record["id"].as_i64().ok_or_else(|| openrust::abort(500))?,
    )
    .await?
    .ok_or(HttpError::NotFound)?;
    let data = parse(&row)?;
    let title = Lang::get(
        "cms::admin.entries.fields.content",
        &Default::default(),
        None,
    )?;
    let body = data["content"]
        .as_str()
        .ok_or_else(|| openrust::abort(409))?
        .to_owned();
    let mut blocks = vec![Block::Text { title, body }];
    for field in ["url_slug", "seo_title", "seo_description"] {
        if let Some(text) = data[field].as_str() {
            let title = Lang::get(
                &format!("cms::admin.entries.fields.{field}"),
                &Default::default(),
                None,
            )?;
            blocks.push(Block::Text {
                title,
                body: text.to_owned(),
            });
        }
    }
    for item in super::composition::public(&data, row.try_get::<i64>("editor_id")?, false).await? {
        blocks.push(Block::Text {
            title: item["title"]
                .as_str()
                .or_else(|| item["kind"].as_str())
                .unwrap_or_default()
                .to_owned(),
            body: item["text"].as_str().unwrap_or_default().to_owned(),
        });
    }
    for (handle, value) in public_fields(&data, None) {
        blocks.push(Block::Text {
            title: handle,
            body: value,
        });
    }
    if let Some(block) = layout_preview(&data)? {
        blocks.push(block);
    }
    Ok(blocks)
}

// 动作框架在同一事务内检查版本和状态，审核不读取可变草稿。
pub(crate) async fn decide(
    mut query: Builder<'static>,
    input: ActionInput,
    publish: bool,
) -> Result<(), HttpError> {
    let actor = input.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    let mut data = Values::new()
        .set("reviewer_id", actor)
        .set("reviewed_at", openrust::now().timestamp().to_string());
    let mut expected = "pending";
    if publish {
        let row = query
            .clone_query()
            .select([
                "entry_id",
                "editor_id",
                "snapshot",
                "review_state",
                "publish_at",
                "reviewer_id",
            ])
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        if row.try_get::<String>("review_state")? == "scheduled" {
            let at = row
                .try_get::<String>("publish_at")?
                .parse::<openrust::time::Timestamp>()
                .map_err(|_| openrust::abort(409))?;
            if at > openrust::now().timestamp() || row.try_get::<i64>("reviewer_id")? != actor {
                return Err(openrust::abort(409).into());
            }
            expected = "scheduled";
        }
        let snapshot = parse(&row)?;
        projection(&snapshot)?;
        super::contact::projection(&snapshot)?;
        super::catalog::validate(&snapshot).await?;
        super::composition::public(&snapshot, row.try_get::<i64>("editor_id")?, true).await?;
        super::urls::publish(row.try_get::<i64>("entry_id")?, &snapshot).await?;
        if !reviews::archive(row.try_get::<i64>("entry_id")?).await? {
            return Err(openrust::abort(409).into());
        }
        super::assets::sync(
            row.try_get::<i64>("entry_id")?,
            row.try_get::<i64>("editor_id")?,
            &snapshot,
        )
        .await?;
        data = data
            .set("review_state", "published")
            .set("publication_context", openrust::database::Value::Null);
    } else {
        let reason = input.values["reason"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| openrust::abort(422))?;
        data = data
            .set("review_state", "rejected")
            .set("review_reason", reason);
    }
    if query
        .r#where("review_state", "=", expected)
        .update(data)
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn withdraw(
    mut query: Builder<'static>,
    input: ActionInput,
) -> Result<(), HttpError> {
    let actor = input.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    let row = query
        .clone_query()
        .select(["entry_id", "editor_id"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    if query
        .r#where("review_state", "=", "published")
        .update(
            Values::new()
                .set("review_state", "withdrawn")
                .set("withdrawn_by", actor)
                .set("withdrawn_at", openrust::now().timestamp().to_string()),
        )
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    super::assets::sync(
        row.try_get::<i64>("entry_id")?,
        row.try_get::<i64>("editor_id")?,
        &Value::Null,
    )
    .await
}

// 对访客仅投影已审核的公开字段，严禁将完整修订或后台字段直接序列化。
pub(super) fn projection(data: &Value) -> Result<Value, HttpError> {
    let title = data["title"].as_str().ok_or_else(|| openrust::abort(409))?;
    let content = data["content"]
        .as_str()
        .ok_or_else(|| openrust::abort(409))?;
    let mut item = json!({"title":title,"content":content});
    if let Some(job) = super::vacancy::Vacancy::read(data)? {
        item["job"] = job.public();
    }
    Ok(item)
}
// 审核页展示送审的公开摘要。访客只能读取仍登记的字段类型，不回退到原文。
fn public_fields(
    snapshot: &Value,
    registry: Option<&crate::extensions::Registry>,
) -> std::collections::BTreeMap<String, String> {
    snapshot["model"]["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|field| {
            let name = field["extension"].as_str()?;
            if field["kind"] != "custom" || registry.is_some_and(|r| r.field(name).is_none()) {
                return None;
            }
            Some((
                field["handle"].as_str()?.to_owned(),
                field["public_value"].as_str()?.to_owned(),
            ))
        })
        .collect()
}

pub(crate) async fn detail(entry: i64) -> Result<Value, HttpError> {
    let row = reviews::visible(entry).await?.ok_or(HttpError::NotFound)?;
    let snapshot = parse(&row)?;
    let mut data = projection(&snapshot)?;
    let registry = openrust::support::facades::App::make::<crate::extensions::Registry>().await?;
    let fields = public_fields(&snapshot, Some(&registry));
    if !fields.is_empty() {
        data["fields"] = json!(fields);
    }
    if snapshot["content_locale"].is_string() {
        data["locale"] = snapshot["content_locale"].clone();
        data["translations"] = json!(super::locales::alternatives(&snapshot, entry, false).await?);
    }
    let blocks =
        super::composition::public(&snapshot, row.try_get::<i64>("editor_id")?, false).await?;
    if !blocks.is_empty() {
        data["blocks"] = json!(blocks);
    }
    data["id"] = json!(entry);
    data["revision"] = json!(row.try_get::<i64>("revision")?);
    data["published_at"] = json!(row.try_get::<String>("reviewed_at")?);
    Ok(data)
}

pub(crate) async fn feed(
    filters: &Value,
) -> Result<(Vec<Value>, openrust::http::PageMeta), HttpError> {
    use crate::repositories::site;
    use openrust::http::PageMeta;
    let invalid = || openrust::abort(422);
    let fields = filters.as_object().ok_or_else(invalid)?;
    if fields.iter().any(|(k, v)| {
        !matches!(k.as_str(), "page" | "section" | "content_locale" | "slug") || !v.is_string()
    }) {
        return Err(invalid().into());
    }
    let positive = |key: &str| -> Result<Option<u32>, HttpError> {
        fields
            .get(key)
            .map(|v| {
                let s = v.as_str().ok_or_else(invalid)?;
                s.parse::<u32>()
                    .ok()
                    .filter(|n| *n > 0 && n.to_string() == s)
                    .ok_or_else(|| invalid().into())
            })
            .transpose()
    };
    let page = u64::from(positive("page")?.unwrap_or(1));
    let section = positive("section")?.map(i64::from);
    let locale = filters["content_locale"].as_str();
    let slug = filters["slug"].as_str();
    if locale.is_some_and(|code| super::locales::label(code).is_none())
        || slug.is_some_and(|key| !super::urls::valid(key))
    {
        return Err(invalid().into());
    }
    let mut query = site::feed(section, locale, slug)?;
    let per_page = 20;
    let total = query.clone_query().count().await?;
    let rows = site::summaries(query, (page - 1) * per_page, per_page).await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        items.push(json!({
            "id":row.try_get::<i64>("entry_id")?,
            "title":row.try_get::<String>("review_title")?,
            "revision":row.try_get::<i64>("revision")?,
            "section":row.try_get::<Option<i64>>("section_id")?,
            "locale":row.try_get::<Option<String>>("content_locale")?,
            "slug":row.try_get::<Option<String>>("published_slug")?,
            "page_slug":row.try_get::<Option<String>>("page_slug")?,
            "published_at":row.try_get::<String>("reviewed_at")?,
        }));
    }
    Ok((
        items,
        PageMeta {
            page,
            per_page,
            total,
            total_pages: total.div_ceil(per_page),
        },
    ))
}
