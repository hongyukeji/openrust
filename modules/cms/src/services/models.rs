use crate::repositories::models;
use openrust::{
    http::HttpError,
    support::{MessageBag, facades::Lang},
    validation::ValidationException,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

// 标识会成为内容键和验证路径的一部分，禁止保留属性、嵌套路径和动态下标。
fn valid_handle(key: &str) -> bool {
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
    let mut errors = MessageBag::default();
    let key = format!("cms::admin.models.errors.{reason}");
    let message = match Lang::get(&key, &Default::default(), None) {
        Ok(text) => text,
        Err(error) => return error.into(),
    };
    errors.add(field, message);
    HttpError::Validation(Box::new(ValidationException::new(errors)))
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
                ),
            );
        }
    }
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
        if let Some(key) = field["id"].as_i64() {
            let Some((old, kind)) = saved.remove(&key) else {
                return Err(error("handle", "unknown"));
            };
            if handle != old {
                return Err(error("handle", "immutable"));
            }
            if field["kind"] != kind {
                return Err(error("kind", "immutable"));
            }
        }
    }
    if !saved.is_empty() {
        return Err(invalid("attributes", "remove"));
    }
    Ok(())
}
