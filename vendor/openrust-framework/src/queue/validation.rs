use std::collections::BTreeMap;

use crate::{
    config::queue::{ConnectionConfig, FailedJobs, Queue},
    database::identifier::is_identifier_path,
};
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

fn table<'a>(key: &str, value: Option<&'a str>) -> Result<&'a str, String> {
    value
        .filter(|name| is_identifier_path(name))
        .ok_or_else(|| format!("配置 `{key}` 必须是有效的表名或 schema.table"))
}

pub(super) fn connection_table(name: &str, value: Option<&str>) -> Result<(), String> {
    table(&format!("queue.connections.{name}.table"), value).map(|_| ())
}

/// 检查类型化队列配置与静态注册名称，不连接后端。
pub fn validate(config: &Queue) -> Result<(), String> {
    if !config.connections.contains_key(&config.default) {
        return Err(format!("未定义默认队列连接 `{}`", config.default));
    }
    for (name, connection) in &config.connections {
        if let ConnectionConfig::Database(database) = connection {
            connection_table(name, Some(&database.table))?;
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

pub(super) enum FailedJobSettings<'a> {
    Discard,
    Database {
        connection: Option<&'a str>,
        table: &'a str,
    },
    Other(&'a str),
}

impl<'a> FailedJobSettings<'a> {
    pub(super) fn parse(failed: Option<&'a Value>) -> Result<Self, String> {
        let Some(failed) = failed else {
            return Ok(Self::Discard);
        };
        if !failed.is_object() {
            return Err("queue.failed 必须是配置映射".into());
        }
        let driver = match failed.get("driver") {
            Some(Value::String(driver)) if !driver.trim().is_empty() => driver.as_str(),
            None | Some(Value::Null) => "null",
            _ => return Err("queue.failed.driver 必须是非空驱动名称或 null".into()),
        };
        match driver {
            "null" => Ok(Self::Discard),
            "database-uuids" => {
                let connection = match failed.get("database") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(name)) => Some(name.as_str()),
                    _ => return Err("queue.failed.database 必须是连接名称或 null".into()),
                };
                let name = failed
                    .get("table")
                    .map_or(Some("failed_jobs"), Value::as_str);
                Ok(Self::Database {
                    connection,
                    table: table("queue.failed.table", name)?,
                })
            }
            other => Ok(Self::Other(other)),
        }
    }
}

// 应用仓储允许局部配置和隐式 sync。管理器从同一份快照校验连接驱动及其设置。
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
    if let Some(batches) = section(queue, "batching")? {
        for key in ["table", "jobs_table"] {
            if let Some(value) = batches.get(key) {
                table(&format!("queue.batching.{key}"), value.as_str())?;
            }
        }
    }
    FailedJobSettings::parse(queue.get("failed"))?;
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
