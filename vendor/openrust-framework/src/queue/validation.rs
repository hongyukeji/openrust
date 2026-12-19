use std::collections::BTreeMap;

use crate::config::queue::{ConnectionConfig, FailedJobs, Queue};
use serde_json::{Map, Value};

use super::{__CallbackRegistration, __Registration};

pub fn duplicate_names<'a>(
    kind: &str,
    rename: &str,
    types: impl Iterator<Item = (&'a str, &'a str)>,
) -> Result<(), String> {
    let mut names = BTreeMap::<_, Vec<_>>::new();
    for (name, ty) in types {
        names.entry(name).or_default().push(ty);
    }
    if let Some((name, mut types)) = names.into_iter().find(|(_, types)| types.len() > 1) {
        types.sort_unstable();
        return Err(format!(
            "{kind}名称 `{name}` 重复：{}。请用 `{rename}` 分别指定唯一名称",
            types.join("、")
        ));
    }
    Ok(())
}

fn table(key: &str, value: Option<&str>) -> Result<(), String> {
    let valid = value.is_some_and(|name| {
        name.split('.').count() <= 2
            && name.split('.').all(|part| {
                part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            })
    });
    if !valid {
        return Err(format!("配置 `{key}` 必须是有效的表名或 schema.table"));
    }
    Ok(())
}

/// 检查类型化队列配置与静态注册名称，不连接后端。
pub fn validate(config: &Queue) -> Result<(), String> {
    if !config.connections.contains_key(&config.default) {
        return Err(format!("未定义默认队列连接 `{}`", config.default));
    }
    for (name, connection) in &config.connections {
        if let ConnectionConfig::Database(database) = connection {
            table(
                &format!("queue.connections.{name}.table"),
                Some(&database.table),
            )?;
        }
    }
    table("queue.batching.table", Some(&config.batches.table))?;
    table(
        "queue.batching.jobs_table",
        Some(&config.batches.jobs_table),
    )?;
    if let FailedJobs::Database(failed) = &config.failed {
        table("queue.failed.table", Some(&failed.table))?;
    }
    validate_names()
}

fn section<'a>(queue: &'a Value, key: &str) -> Result<Option<&'a Map<String, Value>>, String> {
    queue
        .get(key)
        .map(|value| {
            value
                .as_object()
                .ok_or_else(|| format!("queue.{key} 必须是配置映射"))
        })
        .transpose()
}

// 应用仓储允许局部配置和隐式 sync。用同一份快照检查默认连接、表名和驱动。
pub(super) fn validate_settings(
    queue: Option<&Value>,
) -> Result<Option<&Map<String, Value>>, String> {
    let Some(queue) = queue else {
        return Ok(None);
    };
    if !queue.is_object() {
        return Err("queue 必须是配置映射".into());
    }
    let name = match queue.get("default") {
        None => "sync",
        Some(value) => value
            .as_str()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| "queue.default 必须是非空连接名".to_owned())?,
    };
    let connections = section(queue, "connections")?;
    if name != "sync" && !connections.is_some_and(|entries| entries.contains_key(name)) {
        return Err(format!("未定义默认队列连接 `{name}`"));
    }
    for (name, settings) in connections.into_iter().flatten() {
        if settings.get("driver").and_then(Value::as_str) == Some("database")
            && let Some(value) = settings.get("table")
        {
            table(&format!("queue.connections.{name}.table"), value.as_str())?;
        }
    }
    if let Some(batches) = section(queue, "batching")? {
        for key in ["table", "jobs_table"] {
            if let Some(value) = batches.get(key) {
                table(&format!("queue.batching.{key}"), value.as_str())?;
            }
        }
    }
    if let Some(failed) = section(queue, "failed")?
        && failed.get("driver").and_then(Value::as_str) == Some("database-uuids")
        && let Some(value) = failed.get("table")
    {
        table("queue.failed.table", value.as_str())?;
    }
    Ok(connections)
}

pub(super) fn validate_names() -> Result<(), String> {
    duplicate_names(
        "队列任务",
        r#"#[job(name = "..")]"#,
        inventory::iter::<__Registration>
            .into_iter()
            .map(|job| (job.name, (job.type_name)())),
    )?;
    duplicate_names(
        "队列回调",
        r#"#[callback(name = "..")]"#,
        inventory::iter::<__CallbackRegistration>
            .into_iter()
            .map(|callback| (callback.name, (callback.type_name)())),
    )
}
