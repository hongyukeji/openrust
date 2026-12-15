use std::collections::BTreeMap;

use crate::contracts::config::Repository;
use serde_json::Value;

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

fn table(key: &str, value: Option<&Value>) -> Result<(), String> {
    let Some(value) = value else {
        return Ok(());
    };
    let valid = value.as_str().is_some_and(|name| {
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

/// 在启动时检查配置和静态注册表，不连接队列后端。
pub fn validate(config: &dyn Repository) -> Result<(), String> {
    let default = config.get("queue.default");
    let name = match &default {
        None => "sync",
        Some(value) => value
            .as_str()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| "queue.default 必须是非空连接名".to_owned())?,
    };
    let connections = config.get("queue.connections");
    let connections = connections
        .as_ref()
        .map(|value| {
            value
                .as_object()
                .ok_or_else(|| "queue.connections 必须是连接配置映射".to_owned())
        })
        .transpose()?;
    if name != "sync" && !connections.is_some_and(|entries| entries.contains_key(name)) {
        return Err(format!("未定义默认队列连接 `{name}`"));
    }
    for (name, settings) in connections.into_iter().flatten() {
        if settings.get("driver").and_then(Value::as_str) == Some("database") {
            table(
                &format!("queue.connections.{name}.table"),
                settings.get("table"),
            )?;
        }
    }
    for key in ["queue.batching.table", "queue.batching.jobs_table"] {
        table(key, config.get(key).as_ref())?;
    }
    if config
        .get("queue.failed.driver")
        .as_ref()
        .and_then(Value::as_str)
        == Some("database-uuids")
    {
        table(
            "queue.failed.table",
            config.get("queue.failed.table").as_ref(),
        )?;
    }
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
