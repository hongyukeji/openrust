use crate::repositories::models;
use openrust::http::HttpError;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

// 标识会成为内容键和验证路径的一部分，禁止保留属性、嵌套路径和动态下标。
pub(super) fn valid_handle(key: &str) -> bool {
    key.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && key
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        && !matches!(
            key,
            "id" | "ids"
                | "revision"
                | "versions"
                | "owner_id"
                | "model_id"
                | "section_id"
                | "position"
                | "attributes"
                | "created_at"
                | "updated_at"
                | "deleted_at"
                | "constructor"
                | "prototype"
        )
}

fn invalid(field: &str, reason: &str) -> HttpError {
    super::invalid("models", field, reason)
}
pub(crate) async fn validate(owner: i64, id: Option<i64>, input: &Value) -> Result<(), HttpError> {
    if let Some(handle) = input["handle"].as_str() {
        if !valid_handle(handle) {
            return Err(invalid("handle", "handle"));
        }
        if let Some(id) = id {
            if !models::owned(owner)?
                .r#where("id", "=", id)
                .where_exact_text("handle", handle)
                .exists()
                .await?
            {
                return Err(invalid("handle", "immutable"));
            }
        } else if models::owned(owner)?
            .r#where("handle", "=", handle)
            .exists()
            .await?
        {
            return Err(invalid("handle", "duplicate"));
        }
    }
    let Some(fields) = input["attributes"].as_array() else {
        return Ok(());
    };
    // 主记录已经过所有者、版本检查并加锁，整表提交不能重建已有字段来绕过标识保护。
    let mut saved = BTreeMap::new();
    if let Some(id) = id {
        for row in models::fields(id).await? {
            saved.insert(
                row.try_get::<i64>("id")?,
                (
                    row.try_get::<String>("handle")?,
                    row.try_get::<String>("kind")?,
                    row.try_get::<Option<String>>("extension")?
                        .filter(|s| !s.is_empty()),
                ),
            );
        }
    }
    let registry = openrust::support::facades::App::make::<crate::extensions::Registry>().await?;
    let mut seen = BTreeSet::new();
    for (index, field) in fields.iter().enumerate() {
        let error =
            |name: &str, reason: &str| invalid(&format!("attributes.{index}.{name}"), reason);
        let handle = field["handle"]
            .as_str()
            .ok_or_else(|| error("handle", "handle"))?;
        if !valid_handle(handle) {
            return Err(error("handle", "handle"));
        }
        if !seen.insert(handle) {
            return Err(error("handle", "duplicate"));
        }
        let extension = field["extension"].as_str().filter(|s| !s.is_empty());
        if field["kind"] == "custom" {
            // 联系方式、招聘与规格版式显式公开原值，不允许用自定义类型绕过投影。
            if matches!(
                handle,
                "email" | "phone" | "address" | "location" | "opens_at" | "closes_at"
            ) || handle.starts_with("public_spec_")
                || extension.and_then(|key| registry.field(key)).is_none()
            {
                return Err(error("extension", "extension"));
            }
        } else if extension.is_some() {
            return Err(error("extension", "extension"));
        }
        if let Some(key) = field["id"].as_i64() {
            let Some((old, kind, saved_extension)) = saved.remove(&key) else {
                return Err(error("handle", "unknown"));
            };
            if handle != old {
                return Err(error("handle", "immutable"));
            }
            if extension != saved_extension.as_deref() {
                return Err(error("extension", "immutable"));
            }
            if field["kind"] != kind {
                return Err(error("kind", "immutable"));
            }
        }
    }
    // 在所有标识验证后解析，允许引用后面的字段。联动仅读取实际输入，不递归推导字段值。
    for (index, field) in fields.iter().enumerate() {
        if !field["max_length"].is_null() && field["kind"] != "text" {
            return Err(invalid(
                &format!("attributes.{index}.max_length"),
                "text_limit",
            ));
        }
        if let Some(key) = field["required_with"].as_str().filter(|s| !s.is_empty())
            && (field["is_required"] == true || field["handle"] == key || !seen.contains(key))
        {
            return Err(invalid(
                &format!("attributes.{index}.required_with"),
                "link",
            ));
        }
    }
    if !saved.is_empty() {
        return Err(invalid("attributes", "remove"));
    }
    Ok(())
}
