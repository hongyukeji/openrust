use std::collections::BTreeSet;

use serde_json::Value;

use crate::{
    console::{ConsoleError, Input},
    contracts::container::Container as _,
    database::DatabaseManager,
    foundation::Application,
};

pub(super) fn arguments(command: clap::Command) -> clap::Command {
    command
        .arg(
            clap::Arg::new("offline")
                .long("offline")
                .action(clap::ArgAction::SetTrue)
                .help("确认所有部署副本、任务生产者、调度器和 Worker 均已停止"),
        )
        .arg(
            clap::Arg::new("queue-connection")
                .long("queue-connection")
                .action(clap::ArgAction::Append)
                .value_name("NAME")
                .help("额外使用过的队列连接，可重复提供"),
        )
}

pub(super) async fn check(app: &Application, input: &Input) -> Result<(), ConsoleError> {
    let configuration = app.configuration_repository().map_err(error)?;
    if !input.matches().get_flag("offline") {
        return Err(error(
            "停用前先停止所有部署副本、任务生产者、调度器和 Worker，核对使用过的队列连接，再用 --offline 确认",
        ));
    }

    let definitions = configuration
        .get("queue.connections")
        .and_then(|value| value.as_object().cloned())
        .ok_or_else(|| error("无法读取队列连接清单"))?;
    let default = configuration
        .get("queue.default")
        .and_then(|value| value.as_str().map(str::to_owned))
        .ok_or_else(|| error("无法确认默认队列连接"))?;
    let mut connections = vec![default];
    // 同一数据库表可能含有通过 on_queue 派发到其他队列名称的任务。
    connections.extend(
        definitions
            .iter()
            .filter(|(_, definition)| definition["driver"].as_str() == Some("database"))
            .map(|(name, _)| name.clone()),
    );
    for key in [
        "mail.queue_connection",
        "broadcasting.queue_connection",
        "ai_gateway.queue_connection",
        "scout.queue.connection",
        "webhook_server.connection",
    ] {
        if let Some(Value::String(name)) = configuration.get(key)
            && !name.is_empty()
        {
            connections.push(name);
        }
    }
    if let Some(extra) = input.matches().get_many::<String>("queue-connection") {
        connections.extend(extra.cloned());
    }
    let databases = app
        .container_handle()
        .make::<DatabaseManager>()
        .map_err(error)?;
    let mut inspected = BTreeSet::new();
    while let Some(name) = connections.pop() {
        if !inspected.insert(name.clone()) {
            continue;
        }
        let definition = definitions
            .get(&name)
            .ok_or_else(|| error(format!("找不到队列连接 {name}")))?;
        match definition["driver"].as_str() {
            Some("sync" | "null" | "deferred" | "background") => {}
            Some("database") => {
                let table = definition["table"].as_str().unwrap_or("jobs");
                ensure_empty(
                    &databases,
                    definition["connection"].as_str(),
                    table,
                    &format!("队列连接 {name}"),
                )
                .await?;
            }
            Some("failover") => {
                let children = definition["connections"]
                    .as_array()
                    .filter(|children| !children.is_empty())
                    .ok_or_else(|| error(format!("无法确认故障切换连接 {name} 的后端")))?;
                for child in children {
                    connections.push(
                        child
                            .as_str()
                            .ok_or_else(|| error(format!("队列连接 {name} 包含无效后端")))?
                            .to_owned(),
                    );
                }
            }
            #[cfg(feature = "redis")]
            Some("redis") => {
                let manager = app
                    .container_handle()
                    .make::<crate::redis::RedisManager>()
                    .map_err(error)?;
                let connection = manager
                    .raw_connection(definition["connection"].as_str())
                    .map_err(error)?;
                if connection.is_cluster() {
                    return Err(error(format!(
                        "队列连接 {name} 使用 Redis 集群，无法核对全部节点的任务"
                    )));
                }
                let pending = tokio::time::timeout(
                    std::time::Duration::from_secs(15),
                    crate::queue::RedisQueue::has_persisted_jobs(&connection),
                )
                .await
                .map_err(error)?
                .map_err(error)?;
                if pending {
                    return Err(error(format!("队列连接 {name} 仍有待消费、延迟或在途任务")));
                }
            }
            driver => {
                return Err(error(format!(
                    "队列连接 {name} 的驱动 {} 无法核对全部待处理、延迟和在途任务",
                    driver.unwrap_or("未知")
                )));
            }
        }
    }

    if let Some(failed) = configuration.get("queue.failed") {
        match failed["driver"].as_str() {
            Some("null") => {}
            Some("database-uuids") => {
                ensure_empty(
                    &databases,
                    failed["database"].as_str(),
                    failed["table"].as_str().unwrap_or("failed_jobs"),
                    "可人工重试的失败任务",
                )
                .await?;
            }
            _ => return Err(error("无法确认可人工重试的失败任务")),
        }
    }
    if let Some(batch) = configuration.get("queue.batching") {
        let table = batch["table"].as_str().unwrap_or("job_batches");
        let connection = databases
            .connection(batch["database"].as_str())
            .map_err(error)?;
        if connection
            .get_schema_builder()
            .has_table(table)
            .await
            .map_err(error)?
            && connection
                .table(table)
                .use_write_pdo()
                .r#where("pending_jobs", ">", 0)
                .exists()
                .await
                .map_err(error)?
        {
            return Err(error("还有未完成的批任务，请先完成核对和处理"));
        }
    }
    if let Some(stores) = configuration
        .get("workflow.stores")
        .and_then(|value| value.as_object().cloned())
    {
        for (name, store) in stores {
            match store["driver"].as_str() {
                Some("memory") => {}
                Some("database") => {
                    let table = store["runs_table"].as_str().unwrap_or("workflow_runs");
                    let connection = databases
                        .connection(store["connection"].as_str())
                        .map_err(error)?;
                    if connection
                        .get_schema_builder()
                        .has_table(table)
                        .await
                        .map_err(error)?
                        && connection
                            .table(table)
                            .use_write_pdo()
                            .where_null("finished_at")
                            .exists()
                            .await
                            .map_err(error)?
                    {
                        return Err(error(format!("持久化工作流存储 {name} 还有未完成的运行")));
                    }
                }
                _ => return Err(error(format!("无法核对工作流存储 {name} 的待处理任务"))),
            }
        }
    }
    Ok(())
}

pub(super) fn check_selected_driver(app: &Application, feature: &str) -> Result<(), ConsoleError> {
    let configuration = app.configuration_repository().map_err(error)?;
    let defaults = [
        ("cache.default", "cache.stores", "driver", "stores"),
        (
            "queue.default",
            "queue.connections",
            "driver",
            "connections",
        ),
        ("mail.default", "mail.mailers", "transport", "mailers"),
        (
            "broadcasting.default",
            "broadcasting.connections",
            "driver",
            "",
        ),
        ("filesystems.default", "filesystems.disks", "driver", ""),
        ("search.driver", "", "", ""),
        ("session.driver", "", "", ""),
    ];
    let mut used = BTreeSet::new();
    for (key, choices, member, aliases) in defaults {
        let Some(value) = configuration.get(key) else {
            continue;
        };
        let Some(name) = value.as_str() else { continue };
        let mut pending = vec![name.to_owned()];
        while let Some(name) = pending.pop() {
            if !used.insert((key, name.clone())) {
                continue;
            }
            let driver = if choices.is_empty() {
                Some(Value::String(name.clone()))
            } else {
                configuration.get(&format!("{choices}.{name}.{member}"))
            };
            let driver = driver.as_ref().and_then(Value::as_str);
            let active = match feature {
                "sesv2" => "ses-v2",
                _ => feature,
            };
            if driver.is_some_and(|driver| {
                if key == "session.driver" {
                    driver.eq_ignore_ascii_case(active)
                } else {
                    driver == active
                }
            }) {
                return Err(error(format!("配置 {key} 仍使用 {feature}，请先切换驱动")));
            }
            if matches!(driver, Some("failover" | "roundrobin"))
                && !aliases.is_empty()
                && let Some(Value::Array(children)) =
                    configuration.get(&format!("{choices}.{name}.{aliases}"))
            {
                pending.extend(
                    children
                        .into_iter()
                        .filter_map(|child| child.as_str().map(str::to_owned)),
                );
            }
        }
    }
    Ok(())
}

async fn ensure_empty(
    databases: &DatabaseManager,
    database: Option<&str>,
    table: &str,
    label: &str,
) -> Result<(), ConsoleError> {
    let connection = databases.connection(database).map_err(error)?;
    if connection
        .get_schema_builder()
        .has_table(table)
        .await
        .map_err(error)?
        && connection
            .table(table)
            .use_write_pdo()
            .exists()
            .await
            .map_err(error)?
    {
        return Err(error(format!(
            "{label} 的表 {table} 中还有记录。请先核对并处理待消费、延迟、在途或可重试任务"
        )));
    }
    Ok(())
}

fn error(reason: impl std::fmt::Display) -> ConsoleError {
    ConsoleError::new(format!("无法安全停用，清单保持原状。{reason}"))
}
