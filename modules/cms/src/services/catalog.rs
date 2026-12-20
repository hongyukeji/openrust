use crate::repositories::site;
use openrust::{http::HttpError, support::facades::Lang};
use openrust_admin::Block;
use serde_json::{Value, json};

fn invalid() -> HttpError {
    super::invalid("entries", "related_id", "product")
}

// 只有明确使用公开前缀且有值的规格才能进入产品页，显示顺序和标签取送审时的模型定义。
pub(super) fn specs(snapshot: &Value) -> Result<Vec<(String, String)>, HttpError> {
    if snapshot["page_layout"] != "product" {
        return Ok(Vec::new());
    }
    let fields = snapshot["model"]["fields"]
        .as_array()
        .ok_or_else(|| openrust::abort(409))?;
    let values = snapshot["attributes"]
        .as_array()
        .ok_or_else(|| openrust::abort(409))?;
    let mut items = Vec::new();
    for field in fields {
        let Some(key) = field["handle"]
            .as_str()
            .and_then(|s| s.strip_prefix("public_spec_"))
        else {
            continue;
        };
        if key.is_empty() {
            continue;
        }
        if let Some(value) = values
            .iter()
            .find(|item| item["handle"] == field["handle"])
            .and_then(|item| item["field_value"].as_str())
            .filter(|text| !text.trim().is_empty())
        {
            let label = field["label"]
                .as_str()
                .ok_or_else(|| openrust::abort(409))?;
            items.push((label.to_owned(), value.to_owned()));
        }
    }
    if items.is_empty() {
        return Err(super::invalid("entries", "attributes", "specifications"));
    }
    Ok(items)
}

// 案例只关联已公开的产品。前台按当前可见性重新解析，不保存旧标题或永久链接。
pub(super) async fn related(snapshot: &Value) -> Result<Option<Value>, HttpError> {
    if snapshot["page_layout"] != "case" {
        return Ok(None);
    }
    let id = snapshot["related_id"].as_i64().ok_or_else(invalid)?;
    let Some(row) = site::article(id).await? else {
        return Ok(None);
    };
    let product = super::publication::parse(&row)?;
    if product["page_layout"] != "product" {
        return Ok(None);
    }
    Ok(Some(json!({"id":id,"title":product["title"]})))
}

pub(super) async fn validate(snapshot: &Value) -> Result<(), HttpError> {
    specs(snapshot)?;
    if snapshot["page_layout"] == "case" && related(snapshot).await?.is_none() {
        return Err(invalid());
    }
    Ok(())
}

pub(super) fn case_preview(snapshot: &Value) -> Result<Option<Block>, HttpError> {
    let id = snapshot["related_id"].as_i64().ok_or_else(invalid)?;
    let title = Lang::get("cms::admin.entries.catalog.case", &Default::default(), None)?;
    Ok(Some(Block::Details {
        title,
        items: vec![("ID".into(), id.to_string())],
    }))
}
