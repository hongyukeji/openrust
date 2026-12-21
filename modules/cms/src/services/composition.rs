use crate::{extensions::Registry, repositories::composition};
use openrust::{http::HttpError, support::facades::App};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn invalid(index: usize, field: &str) -> HttpError {
    super::invalid("entries", &format!("page_blocks.{index}.{field}"), "block")
}

pub(crate) async fn snapshot(entry: i64, owner: i64, page: bool) -> Result<Vec<Value>, HttpError> {
    let rows = composition::rows(entry).await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    if !page || rows.len() > 100 {
        return Err(super::invalid("entries", "page_blocks", "page_only"));
    }
    let registry = App::make::<Registry>().await?;
    let mut items = Vec::with_capacity(rows.len());
    for (index, row) in rows.into_iter().enumerate() {
        let kind = row.try_get::<String>("block_kind")?;
        let input = row.try_get::<String>("block_input")?;
        let mut item = json!({"block_kind":kind,"block_input":input});
        let value_error = || invalid(index, "block_input");
        match kind.as_str() {
            "heading" | "text" => {
                if input.trim().is_empty() || (kind == "heading" && input.chars().count() > 160) {
                    return Err(value_error());
                }
                item["text"] = json!(input);
            }
            "placement" => {
                item["handle"] = json!(input);
            }
            "feature" => {
                let id = input
                    .parse::<i64>()
                    .ok()
                    .filter(|v| *v > 0 && v.to_string() == input)
                    .ok_or_else(value_error)?;
                item["source"] = json!(id);
            }
            _ => {
                let extension = registry
                    .block(&kind)
                    .ok_or_else(|| invalid(index, "block_kind"))?;
                let text = extension
                    .project(&input)
                    .filter(|text| {
                        !text.trim().is_empty()
                            && text.chars().count() <= 4000
                            && !text.contains(['<', '>'])
                            && !text.chars().any(char::is_control)
                    })
                    .ok_or_else(value_error)?;
                item["text"] = json!(text);
            }
        }
        items.push(item);
    }
    project(&items, owner, true).await?;
    Ok(items)
}

pub(super) fn restore(snapshot: &Value) -> Value {
    Value::Array(
        snapshot["page_blocks"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|item| json!({"block_kind":item["block_kind"],"block_input":item["block_input"]}))
            .collect(),
    )
}

pub(crate) async fn public(
    snapshot: &Value,
    owner: i64,
    strict: bool,
) -> Result<Vec<Value>, HttpError> {
    let Some(items) = snapshot["page_blocks"].as_array() else {
        return Ok(Vec::new());
    };
    project(items, owner, strict).await
}

// 自定义类型只读取已审核摘要。引用卡片按当前可见版本批量取回，来源撤稿后即时隐藏。
async fn project(items: &[Value], owner: i64, strict: bool) -> Result<Vec<Value>, HttpError> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<_> = items
        .iter()
        .filter_map(|item| item["source"].as_i64())
        .collect();
    let handles: Vec<_> = items
        .iter()
        .filter_map(|item| item["handle"].as_str().map(str::to_owned))
        .collect();
    let placements = super::delivery::projection(owner, &handles).await?;
    let mut sources = BTreeMap::new();
    for row in composition::features(owner, &ids).await? {
        let data = super::publication::parse(&row)?;
        let id = row.try_get::<i64>("entry_id")?;
        let revision = row.try_get::<i64>("revision")?;
        let images = super::assets::Asset::Gallery
            .files(&data)?
            .into_keys()
            .take(2)
            .collect::<Vec<_>>();
        let text = data["content"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(320)
            .collect::<String>();
        sources.insert(
            id,
            json!({
                "kind":"feature","title":data["title"],"text":text,
                "entry":id,"revision":revision,"images":images
            }),
        );
    }
    let registry = App::make::<Registry>().await?;
    let mut result = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let kind = item["block_kind"]
            .as_str()
            .ok_or_else(|| openrust::abort(409))?;
        if kind == "placement" {
            let handle = item["handle"]
                .as_str()
                .ok_or_else(|| invalid(index, "block_input"))?;
            if let Some(slot) = placements.get(handle) {
                if !slot["banners"].as_array().is_none_or(Vec::is_empty) {
                    result.push(slot.clone());
                }
            } else if strict {
                return Err(invalid(index, "block_input"));
            }
        } else if kind == "feature" {
            let source = item["source"]
                .as_i64()
                .ok_or_else(|| invalid(index, "block_input"))?;
            if let Some(card) = sources.get(&source) {
                result.push(card.clone());
            } else if strict {
                return Err(invalid(index, "block_input"));
            }
        } else if matches!(kind, "heading" | "text") || registry.block(kind).is_some() {
            result.push(json!({"kind":kind,"text":item["text"]}));
        } else if strict {
            return Err(invalid(index, "block_kind"));
        }
    }
    Ok(result)
}
